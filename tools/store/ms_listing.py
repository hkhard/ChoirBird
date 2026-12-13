#!/usr/bin/env python3
"""Fill a Partner Center listing CSV (Store listings > Export listings) from
docs/store/microsoft-store-listing.md, and lay out the folder that
"Import listings" takes: the CSV plus the screenshots and logos it names.

  python3 tools/store/ms_listing.py choir|conductor <exported.csv> <shots dir> <out dir>

<shots dir> holds win-<edition>-<lang>-<n>.png from `run.sh winstore`.
The texts come only from the markdown, so the doc stays the one source.
"""
import csv
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOC = ROOT / "docs/store/microsoft-store-listing.md"
ICON = {
    "choir": ROOT / "app/src-tauri/gen/apple/Assets.xcassets/ChoirBird.appiconset/AppIcon-1024.png",
    "conductor": ROOT / "app/src-tauri/icons-conductor/icon.png",
}
APP = {"choir": "ChoirBird", "conductor": "ConductorBird"}
LANGS = {"en-us": "English (en-us)", "sv-se": "Swedish (sv-se)"}
COPYRIGHT = "© 2026 Hans Kästel Hård"
DEV = "Hans Kästel Hård"
CAPTIONS = {
    ("choir", "en-us"): ["Every voice on its own line, with the score as printed", "The notes re-engraved, ready to transpose", "Your library and setlists"],
    ("choir", "sv-se"): ["Varje stämma för sig, med noterna som de är tryckta", "Noterna omsatta, redo att transponera", "Ditt bibliotek och dina repertoarlistor"],
    ("conductor", "en-us"): ["The setlist for the next rehearsal, ready to send", "Your choir's member register, by part", "Instructions for each piece, with bar references"],
    ("conductor", "sv-se"): ["Repertoarlistan för nästa repetition, redo att skicka", "Körens medlemsregister, stämma för stämma", "Instruktioner för varje stycke, med takthänvisningar"],
}


def blocks(app: str, lang_heading: str) -> dict:
    """The fenced blocks under '## <App>' > '### <lang>', keyed by their bold label."""
    text = DOC.read_text(encoding="utf-8")
    sec = re.split(r"^## ", text, flags=re.M)
    app_sec = next(s for s in sec if s.startswith(APP[app]))
    lang_sec = re.split(r"^### ", app_sec, flags=re.M)
    part = next(s for s in lang_sec if s.startswith(lang_heading))
    out = {}
    for m in re.finditer(r"\*\*([^*]+)\*\*[^\n]*\n\n```\n(.*?)\n```", part, flags=re.S):
        out[m.group(1).strip().lower()] = m.group(2).strip()
    return out


def license_terms(app: str) -> str:
    if app != "conductor":
        return ""
    return "The conductor plan is sold by Nikiel Hård through Stripe on nikielhard.se, not through the Microsoft Store."


def main() -> None:
    app, src, shots, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4])
    out.mkdir(parents=True, exist_ok=True)
    rows = list(csv.reader(src.open(encoding="utf-8-sig")))
    head = rows[0]
    col = {lang: head.index(lang) for lang in LANGS}
    # Logos, square, from the app icon.
    for size in (300, 1080):
        dst = out / f"logo-{size}.png"
        subprocess.run(["sips", "-z", str(size), str(size), str(ICON[app]), "--out", str(dst)], check=True, capture_output=True)
    # Partner Center wants asset paths that start with the uploaded folder's name.
    root = out.name
    vals = {}
    for lang, heading in LANGS.items():
        b = blocks(app, heading)
        short = lang.split("-")[0] if lang != "sv-se" else "sv"
        v = {
            "Description": b["description"],
            "ReleaseNotes": b.get("what's new in this version") or b.get("what's new", ""),
            "ShortDescription": b["short description"],
            "DevStudio": DEV,
            "CopyrightTrademarkInformation": COPYRIGHT,
            "AdditionalLicenseTerms": license_terms(app),
            "StoreLogo300x300": f"{root}/logo-300.png",
            "StoreLogo1080x1080": f"{root}/logo-1080.png",
        }
        for i, f in enumerate(b["product features"].splitlines(), 1):
            v[f"Feature{i}"] = f.strip()
        for i, t in enumerate(b["search terms"].splitlines(), 1):
            v[f"SearchTerm{i}"] = t.strip()
        for i in range(1, 4):
            name = f"win-{app}-{short}-{i}.png"
            shutil.copy(shots / name, out / name)
            v[f"DesktopScreenshot{i}"] = f"{root}/{name}"
            v[f"DesktopScreenshotCaption{i}"] = CAPTIONS[(app, lang)][i - 1]
        vals[lang] = v
    for r in rows[1:]:
        for lang, v in vals.items():
            if r[0] in v:
                r[col[lang]] = v[r[0]]
    dst = out / src.name
    # Plain UTF-8: the import rejects the BOM its own export writes.
    with dst.open("w", encoding="utf-8", newline="") as f:
        csv.writer(f).writerows(rows)
    print(dst)


if __name__ == "__main__":
    main()
