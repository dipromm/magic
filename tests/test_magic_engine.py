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
