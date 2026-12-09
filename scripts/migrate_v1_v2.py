"""Migra las cartas v1 (`mazos/bloomburrow_jsonld/`) a v2 (`cards/`).

`migrate(v1) -> dict` convierte con la tabla «Migración desde v1» del esquema v2.
Las cartas con construcciones que la conversión general no resuelve de forma
fiel llevan sus habilidades escritas a mano en `OVERRIDES` (v2 ya canónico).
Uso:  python scripts/migrate_v1_v2.py          escribe cards/ y cards/SIZES.md
      python scripts/migrate_v1_v2.py --check  sale con 1 si algo no coincide o no valida
"""

import json
import sys
from pathlib import Path

import magic_engine

RAIZ = Path(__file__).resolve().parent.parent
V1 = RAIZ / "mazos" / "bloomburrow_jsonld"
CARDS = RAIZ / "cards"

COLORES = {
    "WHITE": "W",
    "BLUE": "U",
    "BLACK": "B",
    "RED": "R",
    "GREEN": "G",
    "COLORLESS": "C",
}
DURACIONES = {
    "UNTIL_END_OF_TURN": "EndOfTurn",
    "UNTIL_END_OF_YOUR_NEXT_TURN": "EndOfYourNextTurn",
    "PERMANENT": "Permanent",
}
CONTROLADOR = {
    "CONTROLLER": "You",
    "NOT_CONTROLLER": "Opponent",
    "OPPONENT": "Opponent",
}
ATRIBUTOS = {
    "Power": "Power",
    "Toughness": "Toughness",
    "ConvertedManaCost": "ManaValue",
}
OPERADORES = {
    "EQUALS": "Eq",
    "NOT_EQUAL": "Ne",
    "GREATER_THAN": "Gt",
    "GREATER_OR_EQUAL": "Ge",
    "LESS_THAN": "Lt",
    "LESS_OR_EQUAL": "Le",
}
# Efectos que producen un objeto al que el siguiente efecto llama «el objetivo previo».
PRODUCEN_OBJETO = {"RevealUntil", "Look"}


def ref(s):
    """Referencia v1 → v2."""
    if s.startswith("TARGET_"):
        return f"target.{int(s[7:]) - 1}"
    return {
        "SOURCE": "self",
        "EVENT_OBJECT": "event.object",
        "ATTACHED": "attached",
        "CONTROLLER": "you",
        "OPPONENT": "opponent",
    }[s]


def filtro(restr, owner=None, zona=None):
    """`restrictions` + propietario v1 → Filter v2."""
    f = {}
    tipos = [t for t in restr.get("types", []) if t != "Player"]
    if tipos:
        f["types"] = tipos
    if "Player" in restr.get("types", []) and tipos:
        f["player"] = True
    if restr.get("subtypes"):
        f["subtypes"] = restr["subtypes"]
    mods = restr.get("modifiers", [])
    if "Other" in mods:
        f["other"] = True
    if "Token" in mods:
        f["token"] = True
    if "Noncreature" in mods:
        f["not_types"] = ["Creature"]
    if "Nonland" in mods:
        f["not_types"] = ["Land"]
    if "EnteredThisTurn" in mods:
        f["entered_this_turn"] = True
    if owner in CONTROLADOR:
        f["controller"] = CONTROLADOR[owner]
    if zona and zona != "Battlefield":
        f["zone"] = zona
    return f


def cantidad(a):
    """`amount` v1 (número, «X» o cálculo) → Amount v2."""
    if a == "X":
        return {"from": "X"}
    if not isinstance(a, dict):
        return a
    if a["dynamic_calculation"] == "COUNT":
        q = a["query"]
        return {
            "from": "Count",
            "filter": filtro(
                q["restrictions"], q.get("target_owner"), q.get("target_zone")
            ),
        }
    if a["dynamic_calculation"] == "ATTRIBUTE_REFERENCE":
        return {
            "from": "Attribute",
            "attribute": ATRIBUTOS[a["attribute"]],
            "of": ref(a["source_ref"]),
        }
    raise ValueError(f"cálculo no soportado: {a['dynamic_calculation']}")


def condicion(c):
    """Condición v1 de efecto → Condition v2 (solo las comparaciones con recuento)."""
    if c["left_operand"] == "COUNT":
        q = c["query"]
        izq = {
            "from": "Count",
            "filter": filtro(
                q["restrictions"], q.get("target_owner"), q.get("target_zone")
            ),
        }
    else:
        raise ValueError(f"condición no soportada: {c['left_operand']}")
    return {
        "type": "Compare",
        "left": izq,
        "op": OPERADORES[c["operator"]],
        "right": c["right_operand"],
    }


class Contexto:
    """Objetivos declarados por la habilidad y referencia del «objetivo previo»."""

    def __init__(self):
        self.targets = []
        self.previo = None

    def nuevo_objetivo(self, ti):
        r = ti.get("restrictions", {})
        t = {"filter": filtro(r, ti.get("target_owner"), ti.get("target_zone"))}
        n = ti.get("target_count") or {}
        if n.get("min", 1) != 1:
            t["min"] = n["min"]
        if n.get("max", 1) != 1:
            t["max"] = n["max"]
        self.targets.append(t)
        return f"target.{len(self.targets) - 1}"

    def objetivo(self, ti):
        """Referencia al objetivo de un efecto: declara uno nuevo o resuelve la propiedad."""
        if ti["requires_target"]:
            r = self.nuevo_objetivo(ti)
            for extra in ti.get("additional_targets") or []:
                self.nuevo_objetivo({**extra, "requires_target": True})
            return r
        o = ti["target_owner"]
        if o == "PREVIOUS_TARGET":
            return self.previo
        if (
            o in ("CONTROLLER", "NOT_CONTROLLER", "OPPONENT")
            and ti.get("target_zone") != "Library"
        ):
            return ref(o if o != "NOT_CONTROLLER" else "OPPONENT")
        return ref(o)


def _fusiona_pt(efectos):
    """ModifyPower + ModifyToughness consecutivos sobre lo mismo → un solo ModifyPT."""
    out, i = [], 0
    while i < len(efectos):
        e = efectos[i]
        sig = efectos[i + 1] if i + 1 < len(efectos) else None
        if (
            e["effect_type"] == "ModifyPower"
            and sig
            and sig["effect_type"] == "ModifyToughness"
            and sig["target_info"] == e["target_info"]
            and sig["parameters"].get("duration") == e["parameters"].get("duration")
        ):
            out.append({"par_pt": (e, sig)})
            i += 2
        else:
            out.append(e)
            i += 1
    return out


def convertir_efectos(efectos, ctx):
    out = []
    for e in _fusiona_pt(efectos):
        out.extend(_efecto(e, ctx))
    return out


def _base(e):
    b = {}
    if e.get("is_optional"):
        b["optional"] = True
    if e.get("effect_conditions"):
        b["condition"] = condicion(e["effect_conditions"][0])
    return b


def _efecto(e, ctx):
    if "par_pt" in e:
        p, t = e["par_pt"]
        d = {"do": "ModifyPT"}
        if p["target_info"]["requires_target"]:
            d["target"] = ctx.objetivo(p["target_info"])
        elif p["target_info"]["target_owner"] == "SOURCE":
            d["target"] = "self"
        else:
            d["affected"] = filtro(
                p["target_info"]["restrictions"], p["target_info"]["target_owner"]
            )
        d["power"] = cantidad(p["parameters"]["amount"])
        d["toughness"] = cantidad(t["parameters"]["amount"])
        d["duration"] = (
            DURACIONES[p["parameters"]["duration"]]
            if p["parameters"].get("duration") in DURACIONES
            else None
        )
        if d["duration"] is None:
            del d["duration"]
        ctx.previo = d.get("target")
        return [{**d, **_base(p)}]
    t, ti, par = e["effect_type"], e["target_info"], e["parameters"]
    base = _base(e)
    if t == "ModifyPower" or t == "ModifyToughness":
        d = {"do": "ModifyPT"}
        d["target"] = ctx.objetivo(ti)
        d["power"] = cantidad(par["amount"]) if t == "ModifyPower" else 0
        d["toughness"] = cantidad(par["amount"]) if t == "ModifyToughness" else 0
        if par.get("duration") in DURACIONES:
            d["duration"] = DURACIONES[par["duration"]]
        ctx.previo = d["target"]
        return [{**d, **base}]
    if t == "DealDamage":
        d = {"do": "DealDamage"}
        if par.get("damage_source"):
            d["source"] = _resuelve(par["damage_source"], ctx)
        d["target"] = ctx.objetivo(ti)
        d["amount"] = _cant_ref(par["amount"], ctx)
        return [{**d, **base}]
    if t == "DrawCard":
        return [
            {
                "do": "DrawCards",
                "player": _jugador(ti),
                "count": cantidad(par["amount"]),
                **base,
            }
        ]
    if t == "Discard":
        return [
            {
                "do": "Discard",
                "player": _jugador(ti),
                "count": cantidad(par["amount"]),
                **base,
            }
        ]
    if t == "GainLife":
        return [
            {
                "do": "GainLife",
                "player": _jugador(ti),
                "amount": cantidad(par["amount"]),
                **base,
            }
        ]
    if t == "Scry":
        return [
            {
                "do": "Scry",
                "player": _jugador(ti),
                "count": cantidad(par["amount"]),
                **base,
            }
        ]
    if t == "Look":
        ctx.previo = "it"
        return [
            {
                "do": "LookAtTop",
                "player": _jugador(ti),
                "count": cantidad(par["amount"]),
                **base,
            }
        ]
    if t == "Destroy":
        return [{"do": "Destroy", "target": ctx.objetivo(ti), **base}]
    if t == "Tap":
        return [{"do": "Tap", "target": ctx.objetivo(ti), **base}]
    if t == "CantBeBlocked":
        d = {"do": "CantBeBlocked", "target": ctx.objetivo(ti)}
        if par.get("duration") in DURACIONES:
            d["duration"] = DURACIONES[par["duration"]]
        return [{**d, **base}]
    if t == "AddKeyword":
        d = {"do": "AddKeyword"}
        if ti["requires_target"]:
            d["target"] = ctx.objetivo(ti)
        elif ti["target_owner"] == "SOURCE":
            d["target"] = "self"
        else:
            d["affected"] = filtro(ti["restrictions"], ti["target_owner"])
        d["keyword"] = par["string_value"]
        if par.get("duration") in DURACIONES:
            d["duration"] = DURACIONES[par["duration"]]
        return [{**d, **base}]
    if t == "MoveZone":
        dest = par["destination_zone"]
        if (
            ti["target_owner"] == "CONTROLLER"
            and ti.get("target_zone") == "Library"
            and not ti["requires_target"]
        ):
            r = "you.library.top"
            ctx.previo = "it"
        else:
            r = ctx.objetivo(ti)
        return [{"do": "MoveZone", "target": r, "to": dest, **base}]
    if t == "GrantPlay":
        return [
            {
                "do": "GrantPlay",
                "player": "you",
                "target": ctx.objetivo(ti),
                "duration": DURACIONES[par["duration"]],
                **base,
            }
        ]
    if t == "CreateToken":
        td = par["token_definition"]
        tok = {
            "power": td["power"],
            "toughness": td["toughness"],
            "colors": [COLORES[c] for c in td["colors"]],
            "types": sorted(td["card_types"]),
            "subtypes": sorted(td["subtypes"]),
        }
        d = {"do": "CreateToken", "player": _jugador(ti), "token": tok}
        if par["amount"] != 1:
            d["count"] = par["amount"]
        return [{**d, **base}]
    if t == "ReduceManaCost":
        d = {"do": "ReduceCost", "amount": cantidad(par["amount"])}
        if ti["target_owner"] == "SOURCE":
            d["target"] = "self"
        else:
            d["affected"] = filtro(ti["restrictions"], ti["target_owner"])
        return [{**d, **base}]
    if t == "CopySpell":
        return [{"do": "CopySpell", "target": ctx.objetivo(ti), **base}]
    if t == "AddMana":
        return [
            {
                "do": "AddMana",
                "player": _jugador(ti),
                "colors": [COLORES[par["string_value"]]],
                **base,
            }
        ]
    if t == "AddCounter":
        d = {
            "do": "AddCounter",
            "counter": "+1/+1"
            if par["string_value"] == "PlusOnePlusOne"
            else par["string_value"],
            "count": _cant_ref(par["amount"], ctx),
        }
        if ti["requires_target"]:
            d["target"] = ctx.objetivo(ti)
        elif ti["target_owner"] in ("EVENT_OBJECT", "SOURCE"):
            d["target"] = ref(ti["target_owner"])
        else:
            d["affected"] = filtro(ti["restrictions"], ti["target_owner"])
        return [{**d, **base}]
    raise ValueError(f"efecto no soportado: {t}")


def _jugador(ti):
    return (
        ref(ti["target_owner"])
        if ti["target_owner"] in ("CONTROLLER", "OPPONENT")
        else "you"
    )


def _resuelve(s, ctx):
    """Referencia v1 de un parámetro; `PREVIOUS_TARGET` → objetivo del efecto previo o `it`."""
    if s == "PREVIOUS_TARGET":
        return ctx.previo
    return ref(s)


def _cant_ref(a, ctx):
    if isinstance(a, dict) and a.get("dynamic_calculation") == "ATTRIBUTE_REFERENCE":
        return {
            "from": "Attribute",
            "attribute": ATRIBUTOS[a["attribute"]],
            "of": _resuelve(a["source_ref"], ctx),
        }
    return cantidad(a)


def _coste(c):
    t = c["cost_type"]
    if t == "PayMana":
        return {"type": "Mana", "mana": c["amount"]}
    if t == "TapCost":
        return {"type": "Tap"}
    if t == "SacrificeCost":
        return {"type": "Sacrifice", "target": "self"}
    raise ValueError(f"coste no soportado: {t}")


TIPO_HABILIDAD = {
    "SpellAbility": "spell",
    "ActivatedAbility": "activated",
    "TriggeredAbility": "triggered",
    "StaticAbility": "static",
}
EVENTOS = {
    "EnterTheBattlefield": "Enters",
    "Sacrifice": "Sacrificed",
    "Cast": "Cast",
    "Attacks": "Attacks",
    "DealsDamage": "DealsDamage",
}


def convertir_habilidad(a, v1):
    tipo = TIPO_HABILIDAD[a["ability_type"]]
    ctx = Contexto()
    out = {"kind": tipo}
    if tipo == "static" and [e["effect_type"] for e in a["effects"]] == ["EnterTapped"]:
        return {"kind": "static", "replace": {"event": "Enters", "modify": "EnterTapped"}}
    if tipo == "activated":
        out["cost"] = [_coste(c) for c in a["costs"]]
    if tipo == "triggered":
        ev = a["trigger"]
        out["triggers"] = [{"event": EVENTOS[ev["event_type"]], "source": "self"}]
    modal = a.get("modal_choices")
    efectos = a["effects"]
    if (
        modal
        and all(e.get("mode_id") for e in efectos)
        and all(e["effect_type"] == "AddMana" for e in efectos)
    ):
        # Un solo AddMana con varios colores: el jugador elige uno.
        colores = sorted(COLORES[e["parameters"]["string_value"]] for e in efectos)
        efs = [{"do": "AddMana", "player": "you", "colors": colores}]
    else:
        efs = convertir_efectos(efectos, ctx)
    if ctx.targets:
        out["targets"] = ctx.targets
    out["effects"] = efs
    return out


def migrate(v1):
    """Carta v1 → carta v2 (dict, sin canonicalizar salvo que el override ya lo esté)."""
    nombre = v1["name"]
    if nombre in OVERRIDES:
        habilidades = OVERRIDES[nombre]
    else:
        habilidades = _habilidades(v1)
    attrs = v1["base_attributes"]
    cara = {"name": nombre}
    if v1.get("mana_cost"):
        cara["mana_cost"] = v1["mana_cost"]
    sup = [s for s in v1["supertypes"] if s != "NONE"]
    if sup:
        cara["supertypes"] = sorted(sup)
    cara["types"] = sorted(v1["card_types"])
    if v1["subtypes"]:
        cara["subtypes"] = sorted(v1["subtypes"])
    for campo in ("power", "toughness"):
        if isinstance(attrs[campo], int):
            cara[campo] = attrs[campo]
    cara["oracle_text"] = v1["oracle_text"]
    if habilidades:
        cara["abilities"] = habilidades
    return {"name": nombre, "faces": [cara]}


def _habilidades(v1):
    out = [{"kind": "keyword", "keyword": k} for k in v1["keywords"] if k != "NONE"]
    for a in v1["abilities"]:
        h = convertir_habilidad(a, v1)
        ant = out[-1] if out else None
        if h["kind"] == "triggered" and ant and ant["kind"] == "triggered" \
                and ant["effects"] == h["effects"] and ant.get("targets") == h.get("targets"):
            ant["triggers"].extend(h["triggers"])  # mismos efectos: un solo disparador con varios eventos
        else:
            out.append(h)
    return out



# ---------------------------------------------------------------------------
# Habilidades escritas a mano (v2 ya canónico) para las cartas que la conversión
# general no cubre de forma fiel. Se leen como JSON para que sean fáciles de revisar.
# ---------------------------------------------------------------------------

def _j(texto):
    return json.loads(texto)


_CREATURE_YOU = '{"types":["Creature"],"controller":"You"}'
_PLUS = '"+1/+1"'

OVERRIDES = {
    "Fecund Greenshell": _j('''[{"kind":"keyword","keyword":"Reach"},{"kind":"static","effects":[{"do":"ModifyPT","affected":{"types":["Creature"],"controller":"You"},"power":2,"toughness":2,"condition":{"type":"Compare","left":{"from":"Count","filter":{"types":["Land"],"controller":"You"}},"op":"Ge","right":10}}]},{"kind":"triggered","triggers":[{"event":"Enters","filter":{"types":["Creature"],"controller":"You"},"condition":{"type":"Compare","left":{"from":"Attribute","attribute":"Toughness","of":"event.object"},"op":"Gt","right":{"from":"Attribute","attribute":"Power","of":"event.object"}}}],"effects":[{"do":"LookAtTop","player":"you","count":1},{"do":"If","if":{"type":"Matches","target":"it","filter":{"types":["Land"]}},"then":[{"do":"MoveZone","target":"it","to":"Battlefield","tapped":true,"optional":true}],"otherwise":[{"do":"MoveZone","target":"it","to":"Hand"}]}]}]'''),
    "Alania, Divergent Storm": _j("""[
      {"kind":"triggered","triggers":[{"event":"Cast","filter":{"controller":"You"},"condition":
        {"type":"Any","conditions":[
          {"type":"All","conditions":[
            {"type":"Matches","target":"event.object","filter":{"types":["Instant"]}},
            {"type":"Compare","left":{"from":"CastThisTurn","filter":{"types":["Instant"],"controller":"You"}},"op":"Eq","right":1}]},
          {"type":"All","conditions":[
            {"type":"Matches","target":"event.object","filter":{"types":["Sorcery"]}},
            {"type":"Compare","left":{"from":"CastThisTurn","filter":{"types":["Sorcery"],"controller":"You"}},"op":"Eq","right":1}]},
          {"type":"All","conditions":[
            {"type":"Matches","target":"event.object","filter":{"subtypes":["Otter"],"other":true}},
            {"type":"Compare","left":{"from":"CastThisTurn","filter":{"subtypes":["Otter"],"controller":"You","other":true}},"op":"Eq","right":1}]}
        ]}}],
       "targets":[{"filter":{"player":true,"controller":"Opponent"}}],
       "effects":[
         {"do":"DrawCards","player":"target.0","count":1,"optional":true},
         {"do":"CopySpell","target":"event.object","condition":{"type":"Done"}}]}
    ]"""),
    "Bria, Riptide Rogue": _j("""[
      {"kind":"keyword","keyword":"Prowess"},
      {"kind":"static","effects":[{"do":"AddKeyword","affected":{"types":["Creature"],"controller":"You","other":true},"keyword":"Prowess"}]},
      {"kind":"triggered","triggers":[{"event":"Cast","filter":{"not_types":["Creature"],"controller":"You"}}],
       "targets":[{"filter":%s}],
       "effects":[{"do":"CantBeBlocked","target":"target.0","duration":"EndOfTurn"}]}
    ]""" % _CREATURE_YOU),
    "Burrowguard Mentor": _j("""[
      {"kind":"keyword","keyword":"Trample"},
      {"kind":"static","effects":[{"do":"SetPT","target":"self",
        "power":{"from":"Count","filter":%s},"toughness":{"from":"Count","filter":%s}}]}
    ]""" % (_CREATURE_YOU, _CREATURE_YOU)),
    "Byrke, Long Ear of the Law": _j("""[
      {"kind":"keyword","keyword":"Vigilance"},
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],
       "targets":[{"filter":{"types":["Creature"]},"min":0,"max":2}],
       "effects":[{"do":"AddCounter","target":"target.0","counter":%s,"count":1}]},
      {"kind":"triggered","triggers":[{"event":"Attacks","filter":{"types":["Creature"],"controller":"You","counter":%s}}],
       "effects":[{"do":"AddCounter","target":"event.object","counter":%s,
         "count":{"from":"Counters","counter":%s,"of":"event.object"}}]}
    ]""" % (_PLUS, _PLUS, _PLUS, _PLUS)),
    "Charmed Sleep": _j("""[
      {"kind":"keyword","keyword":"Enchant","value":"creature"},
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],"effects":[{"do":"Tap","target":"attached"}]},
      {"kind":"static","effects":[{"do":"PreventUntap","target":"attached"}]}
    ]"""),
    "Colossification": _j("""[
      {"kind":"keyword","keyword":"Enchant","value":"creature"},
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],"effects":[{"do":"Tap","target":"attached"}]},
      {"kind":"static","effects":[{"do":"ModifyPT","target":"attached","power":20,"toughness":20}]}
    ]"""),
    "Sword of Vengeance": _j("""[
      {"kind":"keyword","keyword":"Equip","value":"{3}"},
      {"kind":"static","effects":[
        {"do":"ModifyPT","target":"attached","power":2,"toughness":0},
        {"do":"AddKeyword","target":"attached","keyword":"FirstStrike"},
        {"do":"AddKeyword","target":"attached","keyword":"Vigilance"},
        {"do":"AddKeyword","target":"attached","keyword":"Trample"},
        {"do":"AddKeyword","target":"attached","keyword":"Haste"}]}
    ]"""),
    "Clifftop Lookout": _j("""[
      {"kind":"keyword","keyword":"Reach"},
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],"effects":[
        {"do":"RevealUntil","player":"you","until":{"types":["Land"]}},
        {"do":"MoveZone","target":"it","to":"Battlefield","tapped":true},
        {"do":"MoveZone","target":"it.rest","to":"Library","position":"BottomRandom"}]}
    ]"""),
    "Coruscation Mage": _j("""[
      {"kind":"keyword","keyword":"Offspring","value":"{2}"},
      {"kind":"triggered","triggers":[{"event":"Cast","filter":{"not_types":["Creature"],"controller":"You"}}],
       "effects":[{"do":"DealDamage","target":"opponent","amount":1}]}
    ]"""),
    "Druid of the Spade": _j("""[
      {"kind":"static","effects":[
        {"do":"ModifyPT","target":"self","power":2,"toughness":0,"condition":
          {"type":"Compare","left":{"from":"Count","filter":{"token":true,"controller":"You"}},"op":"Ge","right":1}},
        {"do":"AddKeyword","target":"self","keyword":"Trample","condition":
          {"type":"Compare","left":{"from":"Count","filter":{"token":true,"controller":"You"}},"op":"Ge","right":1}}]}
    ]"""),
    "Finneas, Ace Archer": _j("""[
      {"kind":"keyword","keyword":"Reach"},
      {"kind":"keyword","keyword":"Vigilance"},
      {"kind":"triggered","triggers":[{"event":"Attacks","source":"self"}],"effects":[
        {"do":"AddCounter","affected":{"types":["Creature"],"controller":"You","other":true,
           "any_of":[{"subtypes":["Rabbit"]},{"token":true}]},"counter":%s,"count":1},
        {"do":"DrawCards","player":"you","count":1,"condition":
          {"type":"Compare","left":{"from":"Sum","attribute":"Power","filter":%s},"op":"Ge","right":10}}]}
    ]""" % (_PLUS, _CREATURE_YOU)),
    "Mockingbird": _j("""[
      {"kind":"keyword","keyword":"Flying"},
      {"kind":"static","replace":{"event":"Enters","modify":"EnterAsCopy","optional":true,
        "filter":{"types":["Creature"]},"max_mana_value":{"from":"ManaSpent","of":"self"},
        "add_subtypes":["Bird"],"add_keywords":["Flying"]}}
    ]"""),
    "Pileated Provisioner": _j("""[
      {"kind":"keyword","keyword":"Flying"},
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],
       "targets":[{"filter":{"types":["Creature"],"controller":"You","without_keywords":["Flying"]}}],
       "effects":[{"do":"AddCounter","target":"target.0","counter":%s,"count":1}]}
    ]""" % _PLUS),
    "Pearl of Wisdom": _j("""[
      {"kind":"static","effects":[{"do":"ReduceCost","target":"self","amount":1,"condition":
        {"type":"Compare","left":{"from":"Count","filter":{"types":["Creature"],"subtypes":["Otter"],"controller":"You"}},"op":"Ge","right":1}}]},
      {"kind":"spell","effects":[{"do":"DrawCards","player":"you","count":2}]}
    ]"""),
    "Rabid Bite": _j("""[
      {"kind":"spell","targets":[{"filter":%s},{"filter":{"types":["Creature"],"controller":"Opponent"}}],
       "effects":[{"do":"DealDamage","source":"target.0","target":"target.1",
         "amount":{"from":"Attribute","attribute":"Power","of":"target.0"}}]}
    ]""" % _CREATURE_YOU),
    "Repel Calamity": _j("""[
      {"kind":"spell","targets":[{"filter":{"types":["Creature"]}}],"effects":[
        {"do":"Destroy","target":"target.0","condition":{"type":"Any","conditions":[
          {"type":"Compare","left":{"from":"Attribute","attribute":"Power","of":"target.0"},"op":"Ge","right":4},
          {"type":"Compare","left":{"from":"Attribute","attribute":"Toughness","of":"target.0"},"op":"Ge","right":4}]}}]}
    ]"""),
    "Serra Redeemer": _j("""[
      {"kind":"keyword","keyword":"Flying"},
      {"kind":"triggered","triggers":[{"event":"Enters","filter":{"types":["Creature"],"controller":"You","other":true},
         "condition":{"type":"Compare","left":{"from":"Attribute","attribute":"Power","of":"event.object"},"op":"Le","right":2}}],
       "effects":[{"do":"AddCounter","target":"event.object","counter":%s,"count":2}]}
    ]""" % _PLUS),
    "Thieving Otter": _j("""[
      {"kind":"triggered","triggers":[{"event":"DealsDamage","source":"self","condition":
        {"type":"Matches","target":"event.object","filter":{"player":true,"controller":"Opponent"}}}],
       "effects":[{"do":"DrawCards","player":"you","count":1}]}
    ]"""),
    "Treeguard Duo": _j("""[
      {"kind":"triggered","triggers":[{"event":"Enters","source":"self"}],"targets":[{"filter":%s}],
       "effects":[
         {"do":"AddKeyword","target":"target.0","keyword":"Vigilance","duration":"EndOfTurn"},
         {"do":"ModifyPT","target":"target.0","power":{"from":"Count","filter":%s},
          "toughness":{"from":"Count","filter":%s},"duration":"EndOfTurn"}]}
    ]""" % (_CREATURE_YOU, _CREATURE_YOU, _CREATURE_YOU)),
    "Waterspout Warden": _j("""[
      {"kind":"triggered","triggers":[{"event":"Attacks","source":"self","condition":
        {"type":"Compare","left":{"from":"Count","filter":{"types":["Creature"],"controller":"You","other":true,"entered_this_turn":true}},"op":"Ge","right":1}}],
       "effects":[{"do":"AddKeyword","target":"self","keyword":"Flying","duration":"EndOfTurn"}]}
    ]"""),
}


# ---------------------------------------------------------------------------
# Escritura, tabla de tamaños y comprobación
# ---------------------------------------------------------------------------

def nombres():
    return sorted(p.stem for p in V1.glob("*.json") if p.name != "_indice.json")


def _leer(nombre):
    return json.loads((V1 / f"{nombre}.json").read_text(encoding="utf-8"))


def canonica(carta):
    return magic_engine.canonicalize(json.dumps(carta))


def texto(carta):
    return json.dumps(carta, indent=2, ensure_ascii=False) + "\n"


def sizes_table():
    filas, t1, t2 = [], 0, 0
    for n in nombres():
        a = (V1 / f"{n}.json").stat().st_size
        b = len(texto(canonica(migrate(_leer(n)))).encode("utf-8"))
        t1, t2 = t1 + a, t2 + b
        filas.append(f"| {n} | {a} | {b} | {100 * (b - a) / a:+.1f}% |")
    cab = ["| Carta | Bytes v1 | Bytes v2 | Diferencia |", "| --- | ---: | ---: | ---: |"]
    pie = f"| **Total** | **{t1}** | **{t2}** | **{100 * (t2 - t1) / t1:+.1f}%** |"
    return "# Tamaño de las cartas: v1 frente a v2\n\nGenerado por `scripts/migrate_v1_v2.py`.\n\n" \
        + "\n".join(cab + filas + [pie]) + "\n"


def main(argv):
    check = "--check" in argv
    problemas = []
    CARDS.mkdir(exist_ok=True)
    for n in nombres():
        carta = migrate(_leer(n))
        errores = magic_engine.validate(json.dumps(carta))
        if errores:
            problemas.append(f"{n}: no valida: {errores}")
        if canonica(carta) != carta:
            problemas.append(f"{n}: la migración no es canónica")
        destino = CARDS / f"{n}.json"
        if check:
            if not destino.exists() or destino.read_text(encoding="utf-8") != texto(canonica(carta)):
                problemas.append(f"{n}: cards/{n}.json no coincide con la migración")
        else:
            destino.write_text(texto(canonica(carta)), encoding="utf-8")
    tabla = CARDS / "SIZES.md"
    if check:
        if not tabla.exists() or tabla.read_text(encoding="utf-8") != sizes_table():
            problemas.append("cards/SIZES.md no coincide")
    else:
        tabla.write_text(sizes_table(), encoding="utf-8")
    for p in problemas:
        print(p, file=sys.stderr)
    return 1 if problemas else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
