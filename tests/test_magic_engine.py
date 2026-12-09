import importlib.metadata

import pytest

pytestmark = pytest.mark.fast


def test_version():
    import magic_engine

    v = magic_engine.version()
    assert isinstance(v, str) and v
    assert v == importlib.metadata.version("magic")
