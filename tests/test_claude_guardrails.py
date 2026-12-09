"""Static checks of the permission rules in .claude/settings.json."""

import fnmatch
import json
from pathlib import Path

import pytest

SETTINGS = Path(__file__).resolve().parent.parent / ".claude" / "settings.json"


def _perms():
    return json.loads(SETTINGS.read_text(encoding="utf-8"))["permissions"]


def _match(rule: str, tool: str, arg: str) -> bool:
    if not (rule.startswith(tool + "(") and rule.endswith(")")):
        return False
    pat = rule[len(tool) + 1 : -1]
    if pat.endswith(":*"):
        pre = pat[:-2]
        return arg == pre or arg.startswith(pre + " ")
    return fnmatch.fnmatchcase(arg, pat)


def _any(kind: str, tool: str, arg: str) -> bool:
    return any(_match(r, tool, arg) for r in _perms().get(kind, []))


@pytest.mark.fast
@pytest.mark.parametrize(
    "cmd", ["git push origin main", "git merge x", "git rebase main", "git tag v1"]
)
def test_push_merge_rebase_tag_ask(cmd):
    assert _any("ask", "Bash", cmd)
    assert not _any("allow", "Bash", cmd)


@pytest.mark.fast
@pytest.mark.parametrize(
    "cmd",
    [
        "git reset --hard HEAD",
        "git clean -fd",
        "git branch -D x",
        "git push --force",
        "git push -f",
        "git push origin main --force",
        "git push origin --force main",
        "git push --force-with-lease origin main",
        "git push origin main --force-with-lease",
    ],
)
def test_destructive_denied(cmd):
    assert _any("deny", "Bash", cmd)


@pytest.mark.fast
@pytest.mark.parametrize(
    "path", ["./.env", "./.env.local", "sub/.env", "a/b/.env.prod"]
)
def test_env_not_readable(path):
    assert _any("deny", "Read", path)


@pytest.mark.fast
@pytest.mark.parametrize(
    "cmd",
    [
        "cat .env",
        "type .env",
        "head -n 5 .env",
        "tail sub/.env",
        "grep KEY .env",
        "less ./.env",
        "more .env",
    ],
)
def test_env_not_readable_by_bash(cmd):
    assert _any("deny", "Bash", cmd)


@pytest.mark.fast
@pytest.mark.parametrize(
    "cmd", ["cat .env.example", "grep X .env.example", "head .env.example"]
)
def test_env_example_readable_by_bash(cmd):
    assert not _any("deny", "Bash", cmd)
