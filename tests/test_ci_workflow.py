"""Estructura del workflow de CI: matriz de dos sistemas y pasos de Rust."""

from pathlib import Path

import pytest
import yaml

RAIZ = Path(__file__).resolve().parent.parent
CI = RAIZ / ".github" / "workflows" / "ci.yml"


@pytest.fixture(scope="module")
def job():
    datos = yaml.safe_load(CI.read_text(encoding="utf-8"))
    return datos["jobs"]["test"]


def _runs(job):
    return "\n".join(p.get("run", "") for p in job["steps"])


@pytest.mark.fast
def test_ci_matriz_dos_sistemas(job):
    assert set(job["strategy"]["matrix"]["os"]) == {"ubuntu-latest", "windows-latest"}
    assert job["strategy"]["fail-fast"] is False


@pytest.mark.fast
def test_ci_pasos_rust(job):
    texto = _runs(job)
    assert "cargo fmt --all -- --check" in texto
    assert "cargo clippy" in texto and "-D warnings" in texto
    assert "cargo test --workspace" in texto
    assert "maturin build" in texto
    assert "pytest -m fast" in texto


@pytest.mark.fast
def test_ci_cache_cargo(job):
    usos = [p.get("uses", "") for p in job["steps"]]
    assert any(u.startswith("Swatinem/rust-cache") for u in usos)
    toolchain = [
        p
        for p in job["steps"]
        if p.get("uses", "").startswith("dtolnay/rust-toolchain")
    ]
    assert toolchain
    comps = toolchain[0]["with"]["components"]
    assert "rustfmt" in comps and "clippy" in comps


@pytest.mark.fast
def test_ci_marcadores_en_bash(job):
    pasos = [p for p in job["steps"] if "not fast and not slow" in p.get("run", "")]
    assert pasos
    assert all(p.get("shell") == "bash" for p in pasos)
