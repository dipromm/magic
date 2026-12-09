//! Estado de la partida para N jugadores. Solo cambia emitiendo eventos.
//! Solo `BTreeMap`/`Vec`: la iteración es determinista.

mod digest;
mod rng;

use crate::events::{Event, ObjectId, PlayerId};
use rng::Rng;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
}

impl Zone {
    /// Library, Hand y Graveyard son de cada jugador (400.2); el resto, compartidas.
    fn per_player(self) -> bool {
        matches!(self, Zone::Library | Zone::Hand | Zone::Graveyard)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Object {
    pub card: String,
    pub owner: PlayerId,
    pub zone: Zone,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StateError {
    UnknownObject(ObjectId),
}

type ZoneKey = (Zone, Option<PlayerId>);

/// JSON no admite claves compuestas: las zonas se serializan como lista ordenada.
fn zonas_como_lista<S: serde::Serializer>(
    zonas: &BTreeMap<ZoneKey, Vec<ObjectId>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    s.collect_seq(zonas.iter())
}

#[derive(Clone, Debug, Serialize)]
pub struct GameState {
    players: usize,
    objects: BTreeMap<ObjectId, Object>,
    #[serde(serialize_with = "zonas_como_lista")]
    zones: BTreeMap<ZoneKey, Vec<ObjectId>>,
    rng: Rng,
    log: Vec<Event>,
    next_id: ObjectId,
}

impl GameState {
    /// Monta la partida; las bibliotecas (una por jugador, tope primero) no emiten eventos.
    pub fn new(seed: u64, libraries: Vec<Vec<String>>) -> Self {
        let mut g = GameState {
            players: libraries.len(),
            objects: BTreeMap::new(),
            zones: BTreeMap::new(),
            rng: Rng::new(seed),
            log: Vec::new(),
            next_id: 1,
        };
        for p in 0..g.players {
            for z in [Zone::Library, Zone::Hand, Zone::Graveyard] {
                g.zones.insert((z, Some(p)), Vec::new());
            }
        }
        for z in [Zone::Battlefield, Zone::Stack, Zone::Exile] {
            g.zones.insert((z, None), Vec::new());
        }
        for (p, cards) in libraries.into_iter().enumerate() {
            for card in cards {
                let id = g.fresh_id();
                g.objects.insert(
                    id,
                    Object {
                        card,
                        owner: p,
                        zone: Zone::Library,
                    },
                );
                g.zones.get_mut(&(Zone::Library, Some(p))).unwrap().push(id);
            }
        }
        g
    }

    fn fresh_id(&mut self) -> ObjectId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn key(zone: Zone, owner: PlayerId) -> ZoneKey {
        (zone, zone.per_player().then_some(owner))
    }

    /// Mueve un objeto a otra zona de su propietario. Devuelve el id nuevo (400.7).
    pub fn move_object(&mut self, id: ObjectId, to: Zone) -> Result<ObjectId, StateError> {
        let old = self
            .objects
            .remove(&id)
            .ok_or(StateError::UnknownObject(id))?;
        let from_zone = self.zones.get_mut(&Self::key(old.zone, old.owner)).unwrap();
        from_zone.retain(|x| *x != id);
        let new_id = self.fresh_id();
        self.objects.insert(
            new_id,
            Object {
                card: old.card,
                owner: old.owner,
                zone: to,
            },
        );
        self.zones
            .get_mut(&Self::key(to, old.owner))
            .unwrap()
            .push(new_id);
        self.log.push(Event::ZoneChange {
            object: id,
            new_object: new_id,
            owner: old.owner,
            from: Some(old.zone),
            to,
        });
        Ok(new_id)
    }

    /// Baraja una biblioteca (Fisher–Yates con el RNG de la partida).
    pub fn shuffle_library(&mut self, player: PlayerId) {
        let n = self.zones[&(Zone::Library, Some(player))].len();
        for i in (1..n).rev() {
            let j = self.rng.below(i as u64 + 1) as usize;
            self.zones
                .get_mut(&(Zone::Library, Some(player)))
                .unwrap()
                .swap(i, j);
        }
        self.log.push(Event::LibraryReordered {
            player,
            reason: "shuffle".to_string(),
        });
    }

    pub fn log(&self) -> &[Event] {
        &self.log
    }

    pub fn players(&self) -> usize {
        self.players
    }

    pub fn exists(&self, id: ObjectId) -> bool {
        self.objects.contains_key(&id)
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(&id)
    }

    /// Contenido de una zona (`player` se ignora en las compartidas).
    pub fn zone(&self, zone: Zone, player: Option<PlayerId>) -> &[ObjectId] {
        let key = (zone, if zone.per_player() { player } else { None });
        self.zones.get(&key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Biblioteca de un jugador; el tope es el primer elemento.
    pub fn library(&self, player: PlayerId) -> &[ObjectId] {
        self.zone(Zone::Library, Some(player))
    }

    /// Resumen FNV-1a 64 del estado completo (incluye RNG y registro).
    pub fn digest(&self) -> u64 {
        digest::fnv1a64(&serde_json::to_vec(self).expect("el estado es serializable"))
    }
}
