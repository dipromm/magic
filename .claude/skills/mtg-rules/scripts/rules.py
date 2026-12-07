"""Look up a Comprehensive Rules entry by number and print it verbatim."""

import argparse
import os
import re
import sys
import urllib.request
from pathlib import Path

PAGE = "https://magic.wizards.com/en/rules"
CACHE = Path.home() / ".cache" / "mtg-rules" / "cr.txt"


def _get(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "mtg-rules-skill"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def _download() -> bytes:
    html = _get(PAGE).decode("utf-8", "replace")
    links = re.findall(r'https?://[^"\']+\.txt', html)
    if not links:
        raise RuntimeError("rules .txt link not found on the page")
    return _get(links[0].replace(" ", "%20"))


def _write_cache(data: bytes) -> None:
    CACHE.parent.mkdir(parents=True, exist_ok=True)
    tmp = CACHE.with_name(f"{CACHE.name}.{os.getpid()}.tmp")
    try:
        tmp.write_bytes(data)
        os.replace(tmp, CACHE)
    finally:
        tmp.unlink(missing_ok=True)


def load(path: str | None, refresh: bool = False) -> str:
    if path:
        raw = Path(path).read_bytes()
    else:
        if refresh or not CACHE.exists():
            _write_cache(_download())
        raw = CACHE.read_bytes()
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = raw.decode("cp1252")
    return text.replace("\ufeff", "").replace("\r\n", "\n").replace("\r", "\n")


def find(text: str, number: str) -> str | None:
    pat = re.compile(r"^" + re.escape(number) + r"\.?(\s|$)")
    lines = text.split("\n")
    # Skip the table of contents: the body starts at the last "100. General" heading.
    start = max((i for i, l in enumerate(lines) if re.match(r"^100\.\s+General", l)), default=0)
    for i in range(start, len(lines)):
        line = lines[i]
        if pat.match(line):
            out = [line]
            for nxt in lines[i + 1 :]:
                if not nxt.strip():
                    break
                out.append(nxt)
            return "\n".join(out)
    return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("number")
    ap.add_argument("--file")
    ap.add_argument("--refresh", action="store_true", help="re-download the rules")
    a = ap.parse_args()
    try:
        text = load(a.file, a.refresh)
    except Exception as e:
        print(f"error loading the rules: {e}", file=sys.stderr)
        return 2
    res = find(text, a.number.strip().rstrip("."))
    if res is None:
        print(f"rule {a.number} not found", file=sys.stderr)
        return 1
    sys.stdout.buffer.write((res + "\n").encode("utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
