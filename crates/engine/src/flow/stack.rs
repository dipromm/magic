//! Lanzar hechizos y resolver el tope de la pila (117, 405, 601, 608).
//! Los costes se pagan con `costs`; los efectos llegan en F3-7/F3-8.

use super::{illegal, Game, Illegal, Wait};
use crate::block_api::{Block, BlockCtx, Continuous};
use crate::blocks::{
    add_keyword::AddKeyword,
    deal_damage::{self, DealDamage},
    destroy::{self, Destroy},
    grant_play::GrantPlay,
    look_at_top::{self, LookAtTop},
    modify_pt::ModifyPT,
    move_zone::{self, MoveZone},
};
use crate::compile::{Chooser, Eff, Op, OpKind, Program};
use crate::costs::{Cost, Payment};
use crate::events::{DamageTarget, Event, ObjectId, PlayerId, Step};
use crate::mana::Color;
use crate::refs::{Ctx, Val};
use crate::schema::{self, Duration};
use crate::state::Zone;
use crate::triggers::{AbilityItem, ContEffect, ContKind};

/// Elemento de la pila: un hechizo (con sus objetivos) o una habilidad disparada.
#[derive(Clone, Debug)]
pub(crate) enum Item {
    Spell {
        object: ObjectId,
        targets: Vec<ObjectId>,
        /// Se pagó el coste adicional de Offspring.
        offspring: bool,
    },
    Ability(Box<AbilityItem>),
    /// Habilidad de equipar (702.6a) en la pila.
    Equip {
        source: ObjectId,
        target: ObjectId,
        controller: PlayerId,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    ops: Program,
    idx: usize,
    each: Option<ObjectId>,
}

/// Resolución en curso de un programa; se detiene si hay que preguntar un «puedes».
#[derive(Clone, Debug)]
pub(crate) struct Resolution {
    frames: Vec<Frame>,
    controller: PlayerId,
    source: ObjectId,
    targets: Vec<ObjectId>,
    event_object: Option<ObjectId>,
    results: Vec<Vec<ObjectId>>,
    done: bool,
    answer: Option<bool>,
    /// Hechizo que va al cementerio al terminar.
    finish: Option<ObjectId>,
}

impl Resolution {
    pub(crate) fn new(
        program: Program,
        controller: PlayerId,
        source: ObjectId,
        targets: Vec<ObjectId>,
        event_object: Option<ObjectId>,
    ) -> Self {
        Resolution {
            frames: vec![Frame {
                ops: program,
                idx: 0,
                each: None,
            }],
            controller,
            source,
            targets,
            event_object,
            results: Vec::new(),
            done: false,
            answer: None,
            finish: None,
        }
    }

    fn ctx(&self, each: Option<ObjectId>) -> Ctx<'_> {
        Ctx {
            controller: self.controller,
            source: self.source,
            targets: &self.targets,
            results: &self.results,
            event_object: self.event_object,
            each,
            done: self.done,
        }
    }
}

pub(crate) fn zona(z: schema::Zone) -> Zone {
    use schema::Zone as S;
    match z {
        S::Battlefield | S::Command => Zone::Battlefield,
        S::Exile => Zone::Exile,
        S::Graveyard => Zone::Graveyard,
        S::Hand => Zone::Hand,
        S::Library => Zone::Library,
        S::Stack => Zone::Stack,
    }
}

impl Game {
    /// ¿Puede `player` lanzar `spell` con este X ahora mismo? Misma comprobación que `cast`.
    pub fn can_cast(&self, player: PlayerId, spell: ObjectId, x: u32) -> bool {
        self.check_cast(player, spell, None, x, false).is_ok()
    }

    /// Todas las comprobaciones de 601.2, incluido el pago, sin cambiar nada.
    fn check_cast(
        &self,
        player: PlayerId,
        spell: ObjectId,
        targets: Option<&[ObjectId]>,
        x: u32,
        offspring: bool,
    ) -> Result<Payment, Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let Some(obj) = self.state.object(spell) else {
            return illegal("el hechizo no existe");
        };
        let concedido = obj.zone == Zone::Exile && self.has_grant(player, spell);
        if obj.owner != player || (obj.zone != Zone::Hand && !concedido) {
            return illegal("el hechizo no está en tu mano");
        }
        let Some(info) = self.info(spell) else {
            return illegal(format!("carta desconocida: {}", obj.card));
        };
        if info.is_land() {
            return illegal("las tierras no se lanzan");
        }
        if !info.is_instant() {
            let principal = matches!(self.step, Step::PrecombatMain | Step::PostcombatMain);
            if player != self.active || !principal || !self.stack.is_empty() {
                return illegal("solo a velocidad de instantáneo");
            }
        }
        match targets {
            Some(targets) => {
                if let Some(t) = targets.iter().find(|t| !self.state.exists(**t)) {
                    return illegal(format!("el objetivo {t} no existe"));
                }
                // 601.2c: un hechizo que pide objetivos no se lanza sin elegirlos.
                self.check_targets(player, spell, targets)?;
            }
            None => {
                // `can_cast`: solo se ofrece si existen objetivos legales para cada requisito.
                if let Some(prog) = self.prog(spell) {
                    let falta = prog.spell_targets.iter().any(|s| {
                        s.min > 0 && self.filter_objects(&s.filter, player, spell).is_empty()
                    });
                    if falta {
                        return illegal("no hay objetivos legales");
                    }
                }
            }
        }
        let extra = match (
            offspring,
            self.prog(spell).and_then(|p| p.offspring_cost.clone()),
        ) {
            (false, _) => String::new(),
            (true, Some(c)) => c,
            (true, None) => return illegal("la carta no tiene Offspring"),
        };
        let total = format!("{}{extra}", info.mana_cost.as_deref().unwrap_or(""));
        let coste = Cost::spell((!total.is_empty()).then_some(total.as_str())).map_err(Illegal)?;
        coste.check(self, player, None, x)
    }

    pub(super) fn cast(
        &mut self,
        player: PlayerId,
        spell: ObjectId,
        targets: Vec<ObjectId>,
        x: u32,
        offspring: bool,
    ) -> Result<(), Illegal> {
        let pago = self.check_cast(player, spell, Some(&targets), x, offspring)?;
        pago.apply(self);
        let en_pila = self.state.move_object(spell, Zone::Stack).expect("existe");
        self.state.emit(Event::SpellCast {
            player,
            spell: en_pila,
            targets: targets.clone(),
        });
        self.stack.push(Item::Spell {
            object: en_pila,
            targets,
            offspring,
        });
        self.put_triggers();
        // 117.3c: el lanzador recibe prioridad de nuevo, con la ronda de pases a cero.
        self.passes = 0;
        Ok(())
    }

    /// 701.3: une un Aura o Equipo a un objeto.
    pub(crate) fn attach(&mut self, attachment: ObjectId, to: ObjectId) {
        self.attachments.insert(attachment, to);
        self.state.emit(Event::Attached { attachment, to });
    }

    /// Lo que pasa al entrar un hechizo permanente: Aura unida a su objetivo (303.4f) y
    /// ficha de Offspring (702.175a; se crea al entrar, sin pasar por la pila).
    fn entered_permanent(
        &mut self,
        id: ObjectId,
        controller: PlayerId,
        target: Option<ObjectId>,
        offspring: bool,
    ) {
        let Some(prog) = self.prog(id) else { return };
        if prog.enchant.is_some() {
            if let Some(t) = target {
                self.attach(id, t);
            }
        }
        if offspring {
            let card = self
                .state
                .object(id)
                .map(|o| o.card.clone())
                .unwrap_or_default();
            let ficha = self.state.place(controller, &card, Zone::Battlefield);
            self.entered.insert(ficha, self.turn);
            self.state.emit(Event::TokenCreated {
                object: ficha,
                controller,
                copy_of: Some(id),
            });
            // La copia es 1/1: efecto permanente que ajusta la fuerza y la resistencia base.
            let base = (
                prog.info.power.unwrap_or(0),
                prog.info.toughness.unwrap_or(0),
            );
            self.next_effect += 1;
            self.effects.push(ContEffect {
                id: self.next_effect,
                affected: vec![ficha],
                kind: ContKind::PT(1 - base.0, 1 - base.1),
                expires_turn: None,
                timestamp: ficha,
            });
        }
    }

    /// 602: activa una habilidad con la pila. Hoy solo `equip` (702.6a, a velocidad de conjuro).
    pub(super) fn activate_ability(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        ability: &str,
        targets: Vec<ObjectId>,
    ) -> Result<(), Illegal> {
        if ability != "equip" {
            return illegal(format!("habilidad desconocida: {ability}"));
        }
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let principal = matches!(self.step, Step::PrecombatMain | Step::PostcombatMain);
        if player != self.active || !principal || !self.stack.is_empty() {
            return illegal("equipar solo a velocidad de conjuro");
        }
        let Some(coste) = self.prog(source).and_then(|p| p.equip_cost.clone()) else {
            return illegal("la fuente no tiene Equip");
        };
        if !self
            .state
            .object(source)
            .is_some_and(|o| o.owner == player && o.zone == Zone::Battlefield)
        {
            return illegal("el Equipo no está en tu campo");
        }
        let [target] = targets.as_slice() else {
            return illegal("equipar pide un objetivo");
        };
        let legal = self
            .state
            .object(*target)
            .is_some_and(|o| o.owner == player && o.zone == Zone::Battlefield)
            && self.info(*target).is_some_and(|i| i.is_creature());
        if !legal {
            return illegal("el objetivo debe ser una criatura que controlas");
        }
        let pago =
            Cost::spell(Some(&coste))
                .map_err(Illegal)?
                .check(self, player, Some(source), 0)?;
        pago.apply(self);
        self.state.emit(Event::AbilityActivated {
            player,
            source,
            ability: ability.to_string(),
            targets: targets.clone(),
        });
        self.stack.push(Item::Equip {
            source,
            target: *target,
            controller: player,
        });
        self.passes = 0;
        Ok(())
    }

    /// 605: gira un permanente para añadir maná; no usa la pila ni cambia la ronda de pases.
    pub(super) fn activate_mana(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        color: Option<Color>,
    ) -> Result<(), Illegal> {
        if self.wait != Wait::Priority(player) {
            return illegal("no tienes prioridad");
        }
        let Some(obj) = self.state.object(source) else {
            return illegal("la fuente no existe");
        };
        if obj.owner != player || obj.zone != Zone::Battlefield {
            return illegal("la fuente no es tuya o no está en el campo");
        }
        if self.state.is_tapped(source) {
            return illegal("la fuente ya está girada");
        }
        let colores = self
            .info(source)
            .map(|i| i.mana_ability)
            .unwrap_or_default();
        let Some(primero) = colores.first().copied() else {
            return illegal("la fuente no tiene habilidad de maná");
        };
        let color = color.unwrap_or(primero);
        if !colores.contains(&color) {
            return illegal("la fuente no produce ese color");
        }
        self.state.set_tapped(source, true);
        self.state.emit(Event::Tapped { object: source });
        self.state.add_mana(player, color, Some(source));
        Ok(())
    }

    /// 115.1 y 601.2c: los objetivos elegidos cumplen lo que pide el hechizo.
    fn check_targets(
        &self,
        player: PlayerId,
        spell: ObjectId,
        targets: &[ObjectId],
    ) -> Result<(), Illegal> {
        let Some(prog) = self.prog(spell) else {
            return Ok(());
        };
        let specs = &prog.spell_targets;
        if specs.is_empty() {
            return Ok(());
        }
        if targets.is_empty() && specs.iter().any(|s| s.min > 0) {
            return illegal("faltan objetivos");
        }
        if specs.iter().all(|s| s.max == 1) && targets.len() != specs.len() {
            return illegal("número de objetivos incorrecto");
        }
        for (spec, t) in specs.iter().zip(targets) {
            if !self.matches_filter(*t, &spec.filter, player, spell) {
                return illegal(format!("el objetivo {t} no es legal"));
            }
        }
        Ok(())
    }

    /// 608.2: resuelve el tope de la pila.
    pub(super) fn resolve_top(&mut self) {
        let Some(item) = self.stack.pop() else {
            return;
        };
        match item {
            Item::Spell {
                object,
                targets,
                offspring,
            } => {
                let prog = self.prog(object);
                let specs = prog.as_ref().map_or(0, |p| p.spell_targets.len());
                // 608.2b: sin ningún objetivo legal el hechizo no hace nada.
                // (608.2b) Se vuelve a comprobar que existan y cumplan su filtro.
                let controller = self.state.object(object).map_or(0, |o| o.owner);
                let anulado = specs > 0
                    && !prog.as_ref().is_some_and(|p| {
                        p.spell_targets.iter().zip(&targets).any(|(spec, t)| {
                            self.state.exists(*t)
                                && self.matches_filter(*t, &spec.filter, controller, object)
                        })
                    });
                self.state.emit(Event::Resolved {
                    object,
                    countered: anulado,
                });
                let permanente = self.info(object).is_some_and(|i| i.is_permanent());
                if permanente && !anulado {
                    let nuevo = self.move_with_replacements(object, Zone::Battlefield);
                    if let Some(nuevo) = nuevo {
                        self.entered_permanent(
                            nuevo,
                            controller,
                            targets.first().copied(),
                            offspring,
                        );
                    }
                } else if let (Some(p), false) = (prog.and_then(|p| p.spell.clone()), anulado) {
                    let controller = self.state.object(object).map_or(0, |o| o.owner);
                    let mut res = Resolution::new(p, controller, object, targets, None);
                    res.finish = Some(object);
                    self.drive(res);
                } else {
                    self.state
                        .move_object(object, Zone::Graveyard)
                        .expect("existe");
                }
            }
            Item::Equip {
                source,
                target,
                controller,
            } => {
                let en_campo = |g: &Game, id| {
                    g.state
                        .object(id)
                        .is_some_and(|o| o.zone == Zone::Battlefield && o.owner == controller)
                };
                // 702.6a: si el objetivo ya no es legal, no hace nada.
                if en_campo(self, source) && en_campo(self, target) {
                    self.attach(source, target);
                }
            }
            Item::Ability(a) => {
                let res = Resolution::new(
                    a.program.clone(),
                    a.controller,
                    a.source,
                    a.targets.clone(),
                    a.event_object,
                );
                // 603.4: el `if` también se comprueba al resolver.
                let ok = a.cond.as_ref().is_none_or(|k| self.cond(k, &res.ctx(None)));
                if ok {
                    self.drive(res);
                }
            }
        }
    }

    /// Respuesta a un «puedes»; sigue resolviendo.
    pub(super) fn choose(&mut self, player: PlayerId, yes: bool) -> Result<(), Illegal> {
        if self.wait != Wait::Choose(player) {
            return illegal("no tienes que decidir nada");
        }
        let mut res = self.resolving.take().expect("hay una resolución en curso");
        res.answer = Some(yes);
        self.wait = Wait::Priority(self.active);
        self.drive(res);
        if self.resolving.is_none() {
            self.give_priority();
        }
        Ok(())
    }

    /// Ejecuta los frames hasta terminar o hasta que haya que preguntar.
    pub(crate) fn drive(&mut self, mut res: Resolution) {
        while let Some(fr) = res.frames.last() {
            if fr.idx >= fr.ops.len() {
                res.frames.pop();
                continue;
            }
            let (ops, i, each) = (fr.ops.clone(), fr.idx, fr.each);
            let top = res.frames.len() == 1;
            let op: &Op = &ops[i];
            if op
                .cond
                .as_ref()
                .is_some_and(|k| !self.cond(k, &res.ctx(each)))
            {
                res.frames.last_mut().expect("frame").idx += 1;
                continue;
            }
            if op.optional {
                match res.answer.take() {
                    None => {
                        let who = match op.chooser {
                            Chooser::Controller => res.controller,
                            Chooser::Opponent => self
                                .opponents(res.controller)
                                .first()
                                .copied()
                                .unwrap_or(res.controller),
                        };
                        self.wait = Wait::Choose(who);
                        self.resolving = Some(res);
                        return;
                    }
                    Some(false) => {
                        res.frames.last_mut().expect("frame").idx += 1;
                        res.done = false;
                        continue;
                    }
                    Some(true) => {}
                }
            }
            res.frames.last_mut().expect("frame").idx += 1;
            match &op.kind {
                OpKind::If {
                    cond,
                    then,
                    otherwise,
                } => {
                    let cuerpo = if self.cond(cond, &res.ctx(each)) {
                        then
                    } else {
                        otherwise
                    };
                    res.frames.push(Frame {
                        ops: cuerpo.clone(),
                        idx: 0,
                        each,
                    });
                }
                OpKind::ForEach { filter, body } => {
                    let ids = self.filter_objects(filter, res.controller, res.source);
                    for id in ids.into_iter().rev() {
                        res.frames.push(Frame {
                            ops: body.clone(),
                            idx: 0,
                            each: Some(id),
                        });
                    }
                }
                OpKind::Eff(e) => {
                    let c = res.ctx(each);
                    let out = self.exec_eff(e, &c);
                    res.done = true;
                    if top {
                        if res.results.len() <= i {
                            res.results.resize(i + 1, Vec::new());
                        }
                        res.results[i] = out;
                    }
                }
            }
        }
        if let Some(o) = res.finish {
            if self.state.exists(o) {
                self.state.move_object(o, Zone::Graveyard).expect("existe");
            }
        }
        self.resolving = None;
    }

    fn expiry(&self, d: Option<Duration>, player: PlayerId) -> Option<u32> {
        match d {
            Some(Duration::EndOfTurn) => Some(self.turn),
            Some(Duration::EndOfYourNextTurn) => Some(self.end_of_next_turn(player)),
            Some(Duration::Permanent) | None => None,
        }
    }

    fn new_effect_id(&mut self) -> u64 {
        self.next_effect += 1;
        self.next_effect
    }

    /// Ejecuta un bloque con parámetros resueltos y aplica sus eventos. Devuelve los objetos producidos.
    fn exec_eff(&mut self, e: &Eff, c: &Ctx) -> Vec<ObjectId> {
        match e {
            Eff::ModifyPT {
                target,
                affected,
                power,
                toughness,
                duration,
            } => {
                let afectados: Vec<ObjectId> = match (target, affected) {
                    (Some(t), _) => self.ref_obj(t, c).into_iter().collect(),
                    (None, Some(f)) => self.filter_objects(f, c.controller, c.source),
                    _ => vec![],
                };
                let p = self.amount(power, c).unwrap_or(0) as i32;
                let t = self.amount(toughness, c).unwrap_or(0) as i32;
                let id = self.new_effect_id();
                let cont = Continuous {
                    effect: id,
                    affected: afectados.clone(),
                    duration: duration.map(|d| format!("{d:?}")),
                };
                self.run_block::<ModifyPT>(&cont, c.source);
                let expires_turn = self.expiry(*duration, c.controller);
                self.effects.push(ContEffect {
                    id,
                    affected: afectados,
                    kind: ContKind::PT(p, t),
                    expires_turn,
                    timestamp: self.state.next_object_id(),
                });
                vec![]
            }
            Eff::DealDamage {
                source,
                target,
                amount,
            } => {
                let (Some(src), Some(v)) = (
                    self.ref_obj(source, c),
                    self.resolve_ref(target, c).first().copied(),
                ) else {
                    return vec![];
                };
                let target = match v {
                    Val::Obj(o) => DamageTarget::Object(o),
                    Val::Player(p) => DamageTarget::Player(p),
                };
                let amount = self.amount(amount, c).unwrap_or(0) as i32;
                self.run_block::<DealDamage>(
                    &deal_damage::Params {
                        source: src,
                        target,
                        amount,
                    },
                    c.source,
                )
            }
            Eff::LookAtTop { player, count } => {
                let Some(p) = self.ref_player(player, c) else {
                    return vec![];
                };
                let n = self.amount(count, c).unwrap_or(0) as i32;
                self.run_block::<LookAtTop>(
                    &look_at_top::Params {
                        player: p,
                        count: n,
                    },
                    c.source,
                )
            }
            Eff::MoveZone {
                target, to, tapped, ..
            } => {
                let Some(t) = self.ref_obj(target, c) else {
                    return vec![];
                };
                let out = self.run_block::<MoveZone>(
                    &move_zone::Params {
                        target: t,
                        to: zona(*to),
                    },
                    c.source,
                );
                if *tapped {
                    for o in &out {
                        self.state.set_tapped(*o, true);
                        self.state.emit(Event::Tapped { object: *o });
                    }
                }
                out
            }
            Eff::GrantPlay {
                player,
                target,
                duration,
            } => {
                let (Some(p), Some(t)) = (self.ref_player(player, c), self.ref_obj(target, c))
                else {
                    return vec![];
                };
                let id = self.new_effect_id();
                let cont = Continuous {
                    effect: id,
                    affected: vec![t],
                    duration: Some(format!("{duration:?}")),
                };
                self.run_block::<GrantPlay>(&cont, c.source);
                let expires_turn = self.expiry(Some(*duration), p);
                self.effects.push(ContEffect {
                    id,
                    affected: vec![t],
                    kind: ContKind::GrantPlay(p),
                    expires_turn,
                    timestamp: self.state.next_object_id(),
                });
                vec![]
            }
            Eff::Destroy { target } => {
                let Some(t) = self.ref_obj(target, c) else {
                    return vec![];
                };
                self.run_block::<Destroy>(&destroy::Params { target: t }, c.source)
            }
            Eff::AddKeyword {
                target,
                affected,
                keyword,
                duration,
            } => {
                let afectados: Vec<ObjectId> = match (target, affected) {
                    (Some(t), _) => self.ref_obj(t, c).into_iter().collect(),
                    (None, Some(f)) => self.filter_objects(f, c.controller, c.source),
                    _ => vec![],
                };
                let id = self.new_effect_id();
                let cont = Continuous {
                    effect: id,
                    affected: afectados.clone(),
                    duration: duration.map(|d| format!("{d:?}")),
                };
                self.run_block::<AddKeyword>(&cont, c.source);
                let expires_turn = self.expiry(*duration, c.controller);
                self.effects.push(ContEffect {
                    id,
                    affected: afectados,
                    kind: ContKind::Keyword(*keyword),
                    expires_turn,
                    timestamp: self.state.next_object_id(),
                });
                vec![]
            }
            Eff::Unsupported(_) => vec![],
        }
    }

    /// Corre un bloque contra el estado y aplica los eventos que propone (única vía de escritura).
    fn run_block<B: Block>(&mut self, p: &B::Params, source: ObjectId) -> Vec<ObjectId> {
        let mut ctx = BlockCtx::new(&self.state, Some(source));
        B::run(p, &mut ctx);
        let eventos = ctx.into_events();
        let mut out = Vec::new();
        for ev in eventos {
            match ev {
                Event::ZoneChange { object, to, .. } => {
                    out.extend(self.move_with_replacements(object, to));
                }
                Event::DamageDealt {
                    source,
                    target,
                    amount,
                    combat,
                } => self.deal_damage_with_replacements(source, target, amount, combat),
                Event::LifeChanged { player, delta, .. } => self.state.change_life(player, delta),
                Event::Revealed { ref cards, .. } => {
                    out.extend(cards.iter().copied());
                    self.state.emit(ev);
                }
                otro => self.state.emit(otro),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests_dano {
    use super::*;
    use crate::compile::CardLib;
    use crate::events::Step;
    use crate::flow::CardDb;
    use crate::state::Zone;
    use std::sync::Arc;

    const PACIFISTA: &str = include_str!("../../../../scenarios/fixtures/cards/test_pacifist.json");

    fn juego() -> Game {
        let mut lib = CardLib::new();
        lib.add_text(PACIFISTA).unwrap();
        let mut g = Game::at_step(
            1,
            vec![vec![]; 2],
            CardDb::from(Arc::new(lib)),
            0,
            Step::PrecombatMain,
        );
        g.begin();
        g
    }

    fn dano(g: &mut Game, src: ObjectId, n: i32) {
        g.run_block::<DealDamage>(
            &deal_damage::Params {
                source: src,
                target: DamageTarget::Player(1),
                amount: n,
            },
            src,
        );
    }

    #[test]
    fn dano_no_de_combate_a_jugador_se_cuenta_una_vez() {
        let mut g = juego();
        let c = g.state.place(0, "test_creature 2/2", Zone::Battlefield);
        dano(&mut g, c, 3);
        assert_eq!(g.state.life(1), 17);
    }

    #[test]
    fn prevencion_evita_dano_y_perdida_de_vida() {
        let mut g = juego();
        let c = g.state.place(0, "Test Pacifist", Zone::Battlefield);
        let antes = g.state.log().len();
        dano(&mut g, c, 3);
        assert_eq!(g.state.life(1), 20);
        assert_eq!(g.state.log().len(), antes, "sin DamageDealt ni LifeChanged");
    }
}
