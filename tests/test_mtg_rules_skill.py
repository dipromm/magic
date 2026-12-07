import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / ".claude" / "skills" / "mtg-rules" / "scripts" / "rules.py"
FIXTURE = ROOT / "tests" / "fixtures" / "cr_sample.txt"


def run(*args):
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args], capture_output=True, check=False
    )


@pytest.mark.fast
def test_busca_por_numero():
    r = run("103.8a", "--file", str(FIXTURE))
    assert r.returncode == 0
    out = r.stdout.decode("utf-8")
    assert out.startswith("103.8a In a two-player game")
    assert "103.8b" not in out
    r = run("103.8", "--file", str(FIXTURE))
    assert "103.8a" not in r.stdout.decode("utf-8")


@pytest.mark.fast
def test_regla_inexistente():
    r = run("999.9z", "--file", str(FIXTURE))
    assert r.returncode != 0
    assert r.stderr.strip()


@pytest.mark.fast
def test_crlf_bom_utf8():
    out = run("103.8a", "--file", str(FIXTURE)).stdout
    text = out.decode("utf-8")
    assert "\r" not in text and "﻿" not in text
    assert "“Synthetic”" in text


@pytest.mark.slow
def test_103_8a_real():
    r = run("103.8a")
    assert r.returncode == 0, r.stderr
    assert r.stdout.decode("utf-8").startswith(
        "103.8a In a two-player game, the player who plays first skips the draw step"
    )
