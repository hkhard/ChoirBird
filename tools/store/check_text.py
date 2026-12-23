#!/usr/bin/env python3
"""Check the store texts against each console's limits.

App Store (docs/store/app-store.md): subtitle 30, promotional text 170,
keywords 100 (and no word repeated from the name or subtitle), description
and What's New 4000. Google Play (docs/store/google-play.md, --play): app
name 30, short description 80, full description 4000, release notes 500.
Microsoft Store (docs/store/microsoft-store-listing.md, --ms): description
10000, short description 1000, and ConductorBird's public texts must not name
another platform, app store or our website, and name ChoirBird only as a
Microsoft Store app (Store policy 10.1.5).
Exits 1 on any breach.

  python3 tools/store/check_text.py [--play | --ms]
"""

import re
import sys
from pathlib import Path

DOC = Path(__file__).resolve().parents[2] / "docs/store/app-store.md"
LIMITS = {
    "subtitle": 30,
    "promotional text": 170,
    "keywords": 100,
    "description": 4000,
    "what's new in this version": 4000,
    "nyheter i den här versionen": 4000,
}


# Certification 2026-12-22 failed for promoting software outside the Store.
MS_BANNED = re.compile(r"iphone|ipad|android|app store|google play|testflight|nikielhard\.se|github", re.I)


def ms_outside(body):
    """What in a ConductorBird text points outside the Microsoft Store."""
    hits = set(MS_BANNED.findall(body))
    if any("ChoirBird" in line and "Microsoft Store" not in line for line in body.splitlines()):
        hits.add("ChoirBird without the Microsoft Store")
    return sorted(hits)


def check_ms():
    text = DOC.with_name("microsoft-store-listing.md").read_text(encoding="utf-8")
    limits = {"description": 10000, "short description": 1000}
    bad = 0
    for app in ("ChoirBird", "ConductorBird"):
        sec = next(s for s in re.split(r"^## ", text, flags=re.M) if s.startswith(f"{app} (Store ID"))
        langs = [b for b in re.split(r"^### ", sec, flags=re.M) if b.startswith(("English", "Swedish"))]
        if len(langs) != 2:
            sys.exit(f"BAD {app}: expected English and Swedish texts")
        for block in langs:
            lang = block.splitlines()[0].strip()
            for name, body in re.findall(r"\*\*([^*]+)\*\*[^`]*?\n\n```\n(.*?)\n```", block, flags=re.S):
                n, limit = len(body), limits.get(name.lower())
                hits = ms_outside(body) if app == "ConductorBird" else []
                ok = not hits and (limit is None or n <= limit)
                bad += not ok
                print(f"{'ok ' if ok else 'BAD'} {app:13} {lang:16} {name:28} {n:5} / {limit or '-'}{'  names ' + ', '.join(hits) if hits else ''}")
    sys.exit(1 if bad else 0)


def main():
    global DOC, LIMITS
    if "--ms" in sys.argv:
        check_ms()
    if "--play" in sys.argv:
        DOC = DOC.with_name("google-play.md")
        LIMITS = {"app name": 30, "short description": 80, "full description": 4000, "release notes": 500}
    text = DOC.read_text(encoding="utf-8")
    bad = 0
    for lang_block in re.split(r"^### ", text, flags=re.M)[1:]:
        lang = lang_block.splitlines()[0].strip()
        if lang.startswith("English") or lang.startswith("Swedish"):
            fields = re.findall(r"\*\*([^*]+)\*\*[^`]*?\n\n```\n(.*?)\n```", lang_block, flags=re.S)
            got = {}
            for name, body in fields:
                key = name.strip().lower()
                if key not in LIMITS:
                    continue
                got[key] = body
                n = len(body)
                ok = n <= LIMITS[key]
                bad += not ok
                print(f"{'ok ' if ok else 'BAD'} {lang:16} {key:28} {n:5} / {LIMITS[key]}")
            if "keywords" in got:
                kws = got["keywords"].split(",")
                if any(k != k.strip() or not k for k in kws):
                    bad += 1
                    print(f"BAD {lang}: keywords need no spaces around commas")
                taken = set(re.findall(r"\w+", ("choirbird " + got.get("subtitle", "")).lower()))
                dup = [k for k in kws if set(re.findall(r"\w+", k.lower())) & taken]
                if dup:
                    print(f"note {lang}: keywords repeat name/subtitle words: {dup}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
