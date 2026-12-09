//! Estado de la partida para N jugadores. Solo cambia emitiendo eventos.
//! Solo `BTreeMap`/`Vec`: la iteración es determinista.

mod digest;
mod rng;

use crate::events::{Event, ObjectId, PlayerId};
use crate::mana::{mostrar_mana, Color};
pub(crate) use rng::Rng;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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
    life: Vec<i32>,
    lost: Vec<bool>,
    /// Robó de una biblioteca vacía desde la última comprobación (704.5b).
    drew_empty: Vec<bool>,
    damage: BTreeMap<ObjectId, i32>,
    tapped: BTreeSet<ObjectId>,
    /// Reserva de maná de cada jugador (106.4).
    pool: Vec<Vec<Color>>,
    /// Contadores de cada objeto: nombre del contador -> cantidad (122).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    counters: BTreeMap<ObjectId, BTreeMap<String, i32>>,
    /// Índice de fuentes de estáticas: permanentes cuya carta tiene habilidades estáticas
    /// de efecto continuo. Se deriva de la zona y de `static_cards`; no forma parte del estado.
    #[serde(skip)]
    static_index: BTreeSet<ObjectId>,
    #[serde(skip)]
    static_cards: Arc<BTreeSet<String>>,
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
            life: vec![20; libraries.len()],
            lost: vec![false; libraries.len()],
            drew_empty: vec![false; libraries.len()],
            damage: BTreeMap::new(),
            tapped: BTreeSet::new(),
            pool: vec![Vec::new(); libraries.len()],
            counters: BTreeMap::new(),
            static_index: BTreeSet::new(),
            static_cards: Arc::new(BTreeSet::new()),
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
        self.move_object_tapped(id, to, false)
    }

    /// Como `move_object`; `tapped` es el reemplazo «entra girado» (614.1c).
    pub(crate) fn move_object_tapped(
        &mut self,
        id: ObjectId,
        to: Zone,
        tapped: bool,
    ) -> Result<ObjectId, StateError> {
        let old = self
            .objects
            .remove(&id)
            .ok_or(StateError::UnknownObject(id))?;
        self.damage.remove(&id);
        self.tapped.remove(&id);
        self.counters.remove(&id);
        self.static_index.remove(&id);
        let from_zone = self.zones.get_mut(&Self::key(old.zone, old.owner)).unwrap();
        from_zone.retain(|x| *x != id);
        let new_id = self.fresh_id();
        let card = old.card.clone();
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
            tapped,
        });
        if tapped {
            self.tapped.insert(new_id);
        }
        if to == Zone::Battlefield && self.has_statics(&card) {
            self.static_index.insert(new_id);
        }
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

    /// Coloca una carta en una zona al montar la partida, sin evento. Devuelve su id.
    pub(crate) fn place(&mut self, player: PlayerId, card: &str, zone: Zone) -> ObjectId {
        let id = self.fresh_id();
        self.objects.insert(
            id,
            Object {
                card: card.to_string(),
                owner: player,
                zone,
            },
        );
        self.zones
            .get_mut(&Self::key(zone, player))
            .unwrap()
            .push(id);
        if zone == Zone::Battlefield && self.has_statics(card) {
            self.static_index.insert(id);
        }
        id
    }

    /// Cartas con estáticas de efecto continuo: sus permanentes entran en el índice.
    pub(crate) fn set_static_cards(&mut self, cards: Arc<BTreeSet<String>>) {
        self.static_cards = cards;
    }

    fn has_statics(&self, card: &str) -> bool {
        self.static_cards.contains(card)
    }

    /// Permanentes con estáticas, por id (el id crece con la entrada: es su marca de tiempo).
    pub(crate) fn static_sources(&self) -> &BTreeSet<ObjectId> {
        &self.static_index
    }

    /// Contadores de un objeto, por nombre.
    pub fn counters(&self, id: ObjectId) -> Option<&BTreeMap<String, i32>> {
        self.counters.get(&id)
    }

    /// Cuántos contadores de ese nombre tiene un objeto.
    pub fn counter_count(&self, id: ObjectId, name: &str) -> i32 {
        self.counters
            .get(&id)
            .and_then(|m| m.get(name))
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn add_counter(&mut self, id: ObjectId, name: &str, amount: i32) {
        *self
            .counters
            .entry(id)
            .or_default()
            .entry(name.to_string())
            .or_insert(0) += amount;
    }

    /// Fija la vida al montar la partida, sin evento.
    pub(crate) fn set_life(&mut self, player: PlayerId, life: i32) {
        self.life[player] = life;
    }

    pub fn life(&self, player: PlayerId) -> i32 {
        self.life[player]
    }

    pub fn has_lost(&self, player: PlayerId) -> bool {
        self.lost[player]
    }

    /// Daño marcado en un objeto.
    pub fn damage(&self, id: ObjectId) -> i32 {
        self.damage.get(&id).copied().unwrap_or(0)
    }

    pub fn is_tapped(&self, id: ObjectId) -> bool {
        self.tapped.contains(&id)
    }

    /// Reserva de maná de un jugador.
    pub fn pool(&self, player: PlayerId) -> &[Color] {
        &self.pool[player]
    }

    /// Añade un maná a la reserva y emite `ManaAdded`.
    pub(crate) fn add_mana(&mut self, player: PlayerId, color: Color, source: Option<ObjectId>) {
        self.pool[player].push(color);
        self.emit(Event::ManaAdded {
            player,
            mana: mostrar_mana(&[color]),
            source,
        });
    }

    /// Quita de la reserva los manás de esos índices (sin evento: lo emite quien paga).
    pub(crate) fn take_pool(&mut self, player: PlayerId, idx: &[usize]) {
        let mut i = 0;
        self.pool[player].retain(|_| {
            i += 1;
            !idx.contains(&(i - 1))
        });
    }

    /// Vacía la reserva de todos; emite `ManaEmptied` por quien tuviera maná (106.4).
    pub(crate) fn empty_pools(&mut self) {
        for player in 0..self.players {
            if self.pool[player].is_empty() {
                continue;
            }
            let mana = mostrar_mana(&std::mem::take(&mut self.pool[player]));
            self.emit(Event::ManaEmptied { player, mana });
        }
    }

    pub(crate) fn emit(&mut self, e: Event) {
        self.log.push(e);
    }

    pub(crate) fn add_damage(&mut self, id: ObjectId, amount: i32) {
        *self.damage.entry(id).or_insert(0) += amount;
    }

    /// Quita todo el daño marcado; devuelve los objetos que lo tenían, en orden de id.
    pub(crate) fn clear_damage(&mut self) -> Vec<ObjectId> {
        let ids: Vec<ObjectId> = self.damage.keys().copied().collect();
        self.damage.clear();
        ids
    }

    pub(crate) fn set_tapped(&mut self, id: ObjectId, tapped: bool) {
        if tapped {
            self.tapped.insert(id);
        } else {
            self.tapped.remove(&id);
        }
    }

    /// Cambia la vida y emite `LifeChanged`.
    pub(crate) fn change_life(&mut self, player: PlayerId, delta: i32) {
        self.life[player] += delta;
        let new_total = self.life[player];
        self.emit(Event::LifeChanged {
            player,
            delta,
            new_total,
        });
    }

    /// Roba la carta del tope; con la biblioteca vacía lo recuerda (704.5b).
    pub(crate) fn draw_card(&mut self, player: PlayerId) {
        match self.library(player).first().copied() {
            Some(top) => {
                let card = self.move_object(top, Zone::Hand).expect("existe");
                self.emit(Event::CardDrawn {
                    player,
                    card: Some(card),
                });
            }
            None => self.drew_empty[player] = true,
        }
    }

    pub(crate) fn take_drew_empty(&mut self, player: PlayerId) -> bool {
        std::mem::take(&mut self.drew_empty[player])
    }

    /// El jugador pierde y todos sus objetos salen de la partida (800.4a).
    pub(crate) fn remove_player(&mut self, player: PlayerId) {
        self.lost[player] = true;
        let ids: Vec<ObjectId> = self
            .objects
            .iter()
            .filter(|(_, o)| o.owner == player)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let o = self.objects.remove(&id).expect("existe");
            self.zones
                .get_mut(&Self::key(o.zone, o.owner))
                .unwrap()
                .retain(|x| *x != id);
            self.damage.remove(&id);
            self.tapped.remove(&id);
            self.counters.remove(&id);
            self.static_index.remove(&id);
        }
    }

    /// Resumen del estado más texto extra (el estado del flujo de la partida).
    pub(crate) fn digest_with(&self, extra: &str) -> u64 {
        let mut bytes = serde_json::to_vec(self).expect("el estado es serializable");
        bytes.extend_from_slice(extra.as_bytes());
        digest::fnv1a64(&bytes)
    }

    pub fn log(&self) -> &[Event] {
        &self.log
    }

    pub fn players(&self) -> usize {
        self.players
    }

    /// Id que recibirá el próximo objeto (solo lectura; los bloques lo usan para proponer).
    pub fn next_object_id(&self) -> ObjectId {
        self.next_id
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
