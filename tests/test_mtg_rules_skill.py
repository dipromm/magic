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
def test_lookup_by_number():
    r = run("103.8a", "--file", str(FIXTURE))
    assert r.returncode == 0
    out = r.stdout.decode("utf-8")
    assert out.startswith("103.8a In a two-player game")
    assert "103.8b" not in out
    r = run("103.8", "--file", str(FIXTURE))
    assert r.returncode == 0, r.stderr
    assert r.stdout.decode("utf-8").startswith("103.8")
    assert "103.8a" not in r.stdout.decode("utf-8")


@pytest.mark.fast
def test_missing_rule():
    r = run("999.9z", "--file", str(FIXTURE))
    assert r.returncode != 0
    assert r.stderr.strip()


@pytest.mark.fast
def test_crlf_bom_utf8(tmp_path):
    raw = FIXTURE.read_bytes().replace(b"\r\n", b"\n")
    assert raw.startswith(b"\xef\xbb\xbf")
    crlf = tmp_path / "cr_crlf.txt"
    crlf.write_bytes(raw.replace(b"\n", b"\r\n"))
    assert b"\r\n" in crlf.read_bytes()
    out = run("103.8a", "--file", str(crlf)).stdout
    text = out.decode("utf-8")
    assert "\r" not in text and "\ufeff" not in text
    assert "“Synthetic”" in text


@pytest.mark.slow
def test_103_8a_real():
    r = run("103.8a")
    assert r.returncode == 0, r.stderr
    assert r.stdout.decode("utf-8").startswith(
        "103.8a In a two-player game, the player who plays first skips the draw step"
    )


@pytest.mark.fast
def test_refresh_redownloads_and_cache_is_atomic(tmp_path, monkeypatch):
    monkeypatch.syspath_prepend(str(SCRIPT.parent))
    import rules

    cache = tmp_path / "c" / "cr.txt"
    monkeypatch.setattr(rules, "CACHE", cache)
    calls = []
    monkeypatch.setattr(rules, "_download", lambda: calls.append(1) or b"103.8a x\n")
    rules.load(None)
    rules.load(None)
    assert len(calls) == 1
    rules.load(None, refresh=True)
    assert len(calls) == 2
    assert cache.read_bytes() == b"103.8a x\n"
    assert [p.name for p in cache.parent.iterdir()] == ["cr.txt"]


@pytest.mark.fast
def test_section_number_skips_table_of_contents(tmp_path):
    f = tmp_path / "cr_toc.txt"
    f.write_text(
        "Contents\n\n100. General\n101. The Magic Golden Rules\n\n"
        "100. General\n\n100.1. Body text.\n",
        encoding="utf-8",
    )
    out = run("100", "--file", str(f)).stdout.decode("utf-8")
    assert "101. The Magic" not in out
