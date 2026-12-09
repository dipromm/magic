import importlib.metadata

import pytest

pytestmark = pytest.mark.fast


def test_version():
    import magic_engine

    v = magic_engine.version()
    assert isinstance(v, str) and v
    assert v == importlib.metadata.version("magic")


def _example(name="rabid_gnaw"):
    import pathlib

    p = pathlib.Path(__file__).parent.parent / "crates/engine/tests/examples" / f"{name}.json"
    return p.read_text(encoding="utf-8")


def test_parse_card_ok():
    import magic_engine

    card = magic_engine.parse_card(_example())
    assert isinstance(card, dict)
    assert card["name"] == "Rabid Gnaw"


def test_parse_card_unknown_field():
    import json

    import magic_engine

    d = json.loads(_example())
    d["faces"][0]["abilities"][0]["effects"][1]["foo"] = 1
    with pytest.raises(ValueError, match=r"faces\[0\]\.abilities\[0\]\.effects\[1\]"):
        magic_engine.parse_card(json.dumps(d))


def _variant(name="rabid_gnaw"):
    import pathlib

    p = pathlib.Path(__file__).parent.parent / "crates/engine/tests/variants" / f"{name}.json"
    return p.read_text(encoding="utf-8")


def test_canonicalize_example_is_identity():
    import json

    import magic_engine

    assert magic_engine.canonicalize(_example()) == json.loads(_example())


def test_canonicalize_variant_equals_example():
    import json

    import magic_engine

    for n in ("rabid_gnaw", "fecund_greenshell", "blossoming_sands"):
        assert magic_engine.canonicalize(_variant(n)) == json.loads(_example(n))


def test_validate_ok_and_error():
    import json

    import magic_engine

    assert magic_engine.validate(_example()) == []
    d = json.loads(_example())
    d["faces"][0]["abilities"][0]["effects"][0]["target"] = "foo"
    out = magic_engine.validate(json.dumps(d))
    ruta = "faces[0].abilities[0].effects[0].target"
    errores = [o for o in out if o["level"] == "error" and o["path"] == ruta]
    assert errores
    assert errores[0]["level"] == "error"
    assert errores[0]["path"] == ruta
    assert errores[0]["message"]


def test_diff_empty_and_not():
    import magic_engine

    assert magic_engine.diff(_example(), _example()) == []
    out = magic_engine.diff(_example(), _variant())
    assert out and {"path", "left", "right"} <= out[0].keys()
