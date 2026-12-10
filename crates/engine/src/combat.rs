//! Combate (506-510) para N jugadores: atacantes con defensor elegido, varios bloqueadores
//! por atacante con orden, pasos de daño (primer golpe y normal). Todo pregunta a `rule_points`.

use crate::events::{DamageTarget, Event, ObjectId, PlayerId, Step};
use crate::flow::{illegal, Game, Illegal, Wait};
use crate::state::Zone;

/// Qué hace un atacante en un paso de daño.
enum Plan {
    /// Sin decisión: `(destino, cantidad)`.
    Auto(Vec<(DamageTarget, i32)>),
    /// El jugador activo debe repartir (510.1c).
    Choice,
}

impl Game {
    fn en_campo_de(&self, id: ObjectId, p: PlayerId) -> bool {
        self.state
            .object(id)
            .is_some_and(|o| o.owner == p && o.zone == Zone::Battlefield)
    }

    /// ¿Hay alguna criatura que pueda atacar?
    pub(crate) fn any_can_attack(&self) -> bool {
        self.state
            .zone(Zone::Battlefield, None)
            .iter()
            .any(|id| self.can_attack_with(*id))
    }

    /// Jugadores atacados que tienen alguna criatura sin girar para bloquear.
    pub(crate) fn defenders_able(&self) -> Vec<PlayerId> {
        let mut v: Vec<PlayerId> = self
            .attackers
            .iter()
            .map(|(_, d)| *d)
            .filter(|d| {
                self.state.zone(Zone::Battlefield, None).iter().any(|id| {
                    self.en_campo_de(*id, *d)
                        && self
                            .characteristics(*id)
                            .is_some_and(|c| c.types.contains(&crate::schema::CardType::Creature))
                        && !self.state.is_tapped(*id)
                })
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub(crate) fn declare_attackers(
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
            if vistos.contains(id) || !self.can_attack_with(*id) {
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
            if self.taps_to_attack(id) {
                self.state.set_tapped(id, true);
                self.state.emit(Event::Tapped { object: id });
            }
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

    pub(crate) fn declare_blockers(
        &mut self,
        player: PlayerId,
        blockers: Vec<(ObjectId, ObjectId)>,
    ) -> Result<(), Illegal> {
        // Declarar «sin bloqueadores» cuando no había nadie que pudiera bloquear (el paso se
        // saltó, 508.8/509) es vacío y legal: no cambia nada.
        if blockers.is_empty()
            && self.step == Step::CombatDamage
            && self.attackers.iter().any(|(_, d)| *d == player)
            && !self.defenders_able().contains(&player)
        {
            return Ok(());
        }
        let Wait::Blockers(pendientes) = &self.wait else {
            return illegal("no hay que declarar bloqueadores");
        };
        if !pendientes.contains(&player) {
            return illegal("no te toca declarar bloqueadores");
        }
        let mut usados = Vec::new();
        for (b, a) in &blockers {
            let ataca_a_player = self.attackers.iter().any(|(x, d)| x == a && *d == player);
            if usados.contains(b)
                || !self.en_campo_de(*b, player)
                || !ataca_a_player
                || !self.can_block(*b, *a)
            {
                return illegal(format!("{b} no puede bloquear a {a}"));
            }
            usados.push(*b);
        }
        // 509.1: varios bloqueadores por atacante; el orden es el de declaración (509.2).
        for (b, a) in blockers {
            self.state.emit(Event::BlockerDeclared {
                blocker: b,
                attacker: a,
                controller: player,
            });
            self.blocks.push((b, a));
            if !self.blocked.contains(&a) {
                self.blocked.push(a);
            }
        }
        if let Wait::Blockers(p) = &mut self.wait {
            p.retain(|x| *x != player);
        }
        if self.wait == Wait::Blockers(vec![]) {
            self.give_priority();
        }
        Ok(())
    }

    /// Bloqueadores vivos de `a`, en orden.
    fn live_blockers(&self, a: ObjectId) -> Vec<ObjectId> {
        self.blocks
            .iter()
            .filter(|(b, x)| {
                *x == a
                    && self
                        .state
                        .object(*b)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
            })
            .map(|(b, _)| *b)
            .collect()
    }

    fn in_combat(&self, id: ObjectId) -> bool {
        self.state
            .object(id)
            .is_some_and(|o| o.zone == Zone::Battlefield)
    }

    /// ¿Reparte daño en el paso actual? (510.4: primer golpe antes; quien ya golpeó no repite.)
    fn strikes_now(&self, id: ObjectId) -> bool {
        self.in_combat(id)
            && if self.dmg_first {
                self.deals_first_strike(id)
            } else {
                !self.struck_first.contains(&id)
            }
    }

    fn plan_for(&self, a: ObjectId, defensor: PlayerId) -> Plan {
        let power = self.power(a).unwrap_or(0).max(0);
        if power == 0 {
            return Plan::Auto(vec![]);
        }
        let vivos = self.live_blockers(a);
        let tramplar = self.may_trample(a);
        if !self.blocked.contains(&a) {
            return Plan::Auto(vec![(DamageTarget::Player(defensor), power)]);
        }
        match vivos.as_slice() {
            // 509.1h y 510.1c: sigue bloqueado; sin arrollar no hace daño.
            [] if tramplar => Plan::Auto(vec![(DamageTarget::Player(defensor), power)]),
            [] => Plan::Auto(vec![]),
            [b] if !tramplar || power <= self.lethal_to_spill(a, *b) => {
                Plan::Auto(vec![(DamageTarget::Object(*b), power)])
            }
            _ => Plan::Choice,
        }
    }

    /// Atacantes que reparten en este paso y necesitan decisión.
    fn needing_choice(&self) -> Vec<ObjectId> {
        self.attackers
            .iter()
            .filter(|(a, d)| self.strikes_now(*a) && matches!(self.plan_for(*a, *d), Plan::Choice))
            .map(|(a, _)| *a)
            .collect()
    }

    /// Entra en un paso de daño de combate (510): primero el de primer golpe si hace falta.
    pub(crate) fn start_damage_step(&mut self) {
        let alguien = self
            .attackers
            .iter()
            .map(|(a, _)| *a)
            .chain(self.blocks.iter().map(|(b, _)| *b))
            .any(|id| self.in_combat(id) && self.deals_first_strike(id));
        self.dmg_first = !self.fs_done && alguien;
        let pendientes = self.needing_choice();
        if pendientes.is_empty() {
            self.deal_step(&[]);
            self.give_priority();
        } else {
            self.wait = Wait::AssignDamage(pendientes);
        }
    }

    /// 510.1c: comprueba el reparto de un atacante con varios bloqueadores o arrollar.
    fn check_assignment(
        &self,
        a: ObjectId,
        defensor: PlayerId,
        parte: &[(DamageTarget, i32)],
    ) -> Result<(), Illegal> {
        let power = self.power(a).unwrap_or(0).max(0);
        let vivos = self.live_blockers(a);
        let tramplar = self.may_trample(a);
        let mut a_bloq = vec![0; vivos.len()];
        let mut a_jugador = 0;
        for (t, n) in parte {
            if *n < 0 {
                return illegal("cantidad negativa");
            }
            match t {
                DamageTarget::Object(o) => match vivos.iter().position(|b| b == o) {
                    Some(i) => a_bloq[i] += n,
                    None => return illegal(format!("{o} no es un bloqueador de {a}")),
                },
                DamageTarget::Player(p) if *p == defensor && tramplar => a_jugador += n,
                DamageTarget::Player(p) => {
                    return illegal(format!("no se puede asignar daño a {p}"))
                }
            }
        }
        if a_bloq.iter().sum::<i32>() + a_jugador != power {
            return illegal(format!("hay que asignar exactamente {power} de daño"));
        }
        // 510.1c: no se asigna al siguiente hasta que los anteriores tengan daño letal.
        let mut previos_letales = true;
        for (i, b) in vivos.iter().enumerate() {
            if a_bloq[i] > 0 && !previos_letales {
                return illegal("hay que asignar daño letal a los bloqueadores anteriores");
            }
            previos_letales &= a_bloq[i] >= self.lethal_damage(*b);
        }
        if a_jugador > 0 && !previos_letales {
            return illegal(
                "hay que asignar daño letal a todos los bloqueadores antes que al jugador",
            );
        }
        Ok(())
    }

    pub(crate) fn assign_combat_damage(
        &mut self,
        player: PlayerId,
        assignments: Vec<(ObjectId, DamageTarget, i32)>,
    ) -> Result<(), Illegal> {
        let Wait::AssignDamage(pendientes) = self.wait.clone() else {
            return illegal("no hay que repartir daño de combate");
        };
        if player != self.active {
            return illegal("reparte el daño el jugador activo");
        }
        if let Some((s, _, _)) = assignments.iter().find(|(s, _, _)| !pendientes.contains(s)) {
            return illegal(format!("{s} no reparte daño ahora"));
        }
        let mut elegidos = Vec::new();
        for a in &pendientes {
            let parte: Vec<(DamageTarget, i32)> = assignments
                .iter()
                .filter(|(s, _, _)| s == a)
                .map(|(_, t, n)| (*t, *n))
                .collect();
            let defensor = self
                .attackers
                .iter()
                .find(|(x, _)| x == a)
                .map(|(_, d)| *d)
                .unwrap_or(0);
            self.check_assignment(*a, defensor, &parte)?;
            elegidos.push((*a, parte));
        }
        self.deal_step(&elegidos);
        self.give_priority();
        Ok(())
    }

    /// 510.2: todo el daño del paso se hace a la vez. `elegidos`: repartos del jugador activo.
    fn deal_step(&mut self, elegidos: &[(ObjectId, Vec<(DamageTarget, i32)>)]) {
        let mut danos: Vec<(ObjectId, DamageTarget, i32)> = Vec::new();
        for (a, defensor) in self.attackers.clone() {
            if !self.strikes_now(a) {
                continue;
            }
            let parte = match elegidos.iter().find(|(x, _)| *x == a) {
                Some((_, p)) => p.clone(),
                None => match self.plan_for(a, defensor) {
                    Plan::Auto(p) => p,
                    Plan::Choice => vec![],
                },
            };
            danos.extend(parte.into_iter().map(|(t, n)| (a, t, n)));
        }
        for (b, a) in self.blocks.clone() {
            if self.strikes_now(b)
                && self.in_combat(a)
                && self.attackers.iter().any(|(x, _)| *x == a)
            {
                danos.push((b, DamageTarget::Object(a), self.power(b).unwrap_or(0)));
            }
        }
        if self.dmg_first {
            let todos: Vec<ObjectId> = self
                .attackers
                .iter()
                .map(|(a, _)| *a)
                .chain(self.blocks.iter().map(|(b, _)| *b))
                .filter(|id| self.strikes_now(*id))
                .collect();
            self.struck_first.extend(todos);
        }
        for (source, target, amount) in danos {
            if amount > 0 {
                self.deal_damage_with_replacements(source, target, amount, true);
            }
        }
    }
}
