//! Combate mínimo (506-510): atacantes, un bloqueador por atacante y daño simultáneo.
//! Sin habilidades ni primer golpe; F3-10 lo amplía.

use super::{illegal, Game, Illegal, Wait};
use crate::events::{DamageTarget, Event, ObjectId, PlayerId, Step};
use crate::state::Zone;

impl Game {
    fn en_campo_de(&self, id: ObjectId, p: PlayerId) -> bool {
        self.state
            .object(id)
            .is_some_and(|o| o.owner == p && o.zone == Zone::Battlefield)
    }

    fn es_criatura(&self, id: ObjectId) -> bool {
        self.info(id).is_some_and(|i| i.is_creature())
    }

    fn puede_atacar(&self, id: ObjectId) -> bool {
        self.en_campo_de(id, self.active)
            && self.es_criatura(id)
            && !self.state.is_tapped(id)
            && self.entered.get(&id) != Some(&self.turn) // 302.6
    }

    pub(super) fn can_attack(&self) -> bool {
        self.state
            .zone(Zone::Battlefield, None)
            .iter()
            .any(|id| self.puede_atacar(*id))
    }

    /// Jugadores atacados que tienen alguna criatura sin girar para bloquear.
    pub(super) fn defenders_able(&self) -> Vec<PlayerId> {
        let mut v: Vec<PlayerId> = self
            .attackers
            .iter()
            .map(|(_, d)| *d)
            .filter(|d| {
                self.state.zone(Zone::Battlefield, None).iter().any(|id| {
                    self.en_campo_de(*id, *d) && self.es_criatura(*id) && !self.state.is_tapped(*id)
                })
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub(super) fn declare_attackers(
        &mut self,
        player: PlayerId,
        attackers: Vec<(ObjectId, Option<PlayerId>)>,
    ) -> Result<(), Illegal> {
        if self.wait != Wait::Attackers || player != self.active {
            return illegal("no te toca declarar atacantes");
        }
        let rivales: Vec<PlayerId> = (0..self.state.players())
            .filter(|p| *p != player && !self.state.has_lost(*p))
            .collect();
        let mut vistos = Vec::new();
        let mut decididos = Vec::new();
        for (id, atacado) in &attackers {
            if vistos.contains(id) || !self.puede_atacar(*id) {
                return illegal(format!("{id} no puede atacar"));
            }
            vistos.push(*id);
            let atacado = match atacado {
                Some(q) if rivales.contains(q) => *q,
                Some(q) => return illegal(format!("no se puede atacar a {q}")),
                // Una sola opción: el motor la elige sin preguntar.
                None if rivales.len() == 1 => rivales[0],
                None => return illegal("hay que elegir a quién se ataca"),
            };
            decididos.push((*id, atacado));
        }
        for (id, atacado) in decididos {
            self.state.emit(Event::AttackerDeclared {
                attacker: id,
                controller: player,
                attacked: atacado,
            });
            self.state.set_tapped(id, true);
            self.state.emit(Event::Tapped { object: id });
            self.attackers.push((id, atacado));
        }
        if self.attackers.is_empty() {
            // 508.8: sin atacantes se saltan bloqueadores y daño.
            self.enter(Step::EndCombat, true);
        } else {
            self.give_priority();
        }
        Ok(())
    }

    pub(super) fn declare_blockers(
        &mut self,
        player: PlayerId,
        blockers: Vec<(ObjectId, ObjectId)>,
    ) -> Result<(), Illegal> {
        let Wait::Blockers(pendientes) = &self.wait else {
            return illegal("no hay que declarar bloqueadores");
        };
        if !pendientes.contains(&player) {
            return illegal("no te toca declarar bloqueadores");
        }
        let mut usados = Vec::new();
        let mut bloqueados = Vec::new();
        for (b, a) in &blockers {
            let ataca_a_player = self.attackers.iter().any(|(x, d)| x == a && *d == player);
            if usados.contains(b)
                || !self.en_campo_de(*b, player)
                || !self.es_criatura(*b)
                || self.state.is_tapped(*b)
                || !ataca_a_player
                || bloqueados.contains(a)
                || self.blocks.iter().any(|(_, x)| x == a)
            {
                return illegal(format!("{b} no puede bloquear a {a}"));
            }
            usados.push(*b);
            bloqueados.push(*a);
        }
        for (b, a) in blockers {
            self.state.emit(Event::BlockerDeclared {
                blocker: b,
                attacker: a,
                controller: player,
            });
            self.blocks.push((b, a));
        }
        if let Wait::Blockers(p) = &mut self.wait {
            p.retain(|x| *x != player);
        }
        if self.wait == Wait::Blockers(vec![]) {
            self.give_priority();
        }
        Ok(())
    }

    /// 510.2: todo el daño de combate se hace a la vez.
    pub(super) fn combat_damage(&mut self) {
        let fuerza = |g: &Game, id| g.info(id).and_then(|i| i.power).unwrap_or(0);
        let mut danos = Vec::new();
        for (a, defensor) in self.attackers.clone() {
            if !self.state.exists(a) {
                continue;
            }
            match self.blocks.iter().find(|(_, x)| *x == a) {
                Some((b, _)) if self.state.exists(*b) => {
                    danos.push((a, DamageTarget::Object(*b), fuerza(self, a)));
                    danos.push((*b, DamageTarget::Object(a), fuerza(self, *b)));
                }
                Some(_) => {} // 509.1h: sigue bloqueada
                None => danos.push((a, DamageTarget::Player(defensor), fuerza(self, a))),
            }
        }
        for (source, target, amount) in danos {
            if amount <= 0 {
                continue;
            }
            self.state.emit(Event::DamageDealt {
                source,
                target,
                amount,
                combat: true,
            });
            match target {
                DamageTarget::Object(id) => self.state.add_damage(id, amount),
                DamageTarget::Player(p) => self.state.change_life(p, -amount),
            }
        }
    }
}
