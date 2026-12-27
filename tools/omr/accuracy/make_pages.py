#!/usr/bin/env python3
"""Make pages with known notes for the note-reading measurement.

Takes four-part choir music by Bach and Palestrina (public domain, from the
music21 corpus; the typed-in files have their own terms, so they stay out of
git), at most 24 bars, lays it out as an open score (a staff per voice) or a
closed one (two voices per staff), engraves it with MuseScore, and writes for
every piece in OUT/<tune|test>/:

  <piece>.truth.musicxml           the notes that were engraved
  <piece>.clean-<page>.png         the engraved page
  <piece>.scan-<page>.png          the same page as a poor scan
  <piece>.photo-<page>.png         the same page as a careless phone photo

Pieces go to `tune` or `test` before anything is read. Choose settings on
`tune` only. The files stay out of git.

  python make_pages.py OUT [--pieces 36]
  python make_pages.py OUT2 --unseen OUT --seed 2   new pieces, for a last check
"""
import argparse
import copy
import glob
import os
import random
import re
import subprocess

import cv2
import numpy as np
from music21 import clef, converter, corpus, layout, meter, stream

BARS = 24
MSCORE = os.environ.get("MSCORE", "/Applications/MuseScore 4.app/Contents/MacOS/mscore")


def piece_of(path):
    """The piece's name, from a corpus file or one of our truth files."""
    name = os.path.basename(path)
    if name.endswith(".truth.musicxml"):
        return re.sub(r"-(open|closed)$", "", name[: -len(".truth.musicxml")])
    return re.sub(r"[^A-Za-z0-9]+", "-", os.path.splitext(name)[0])


def four_voices(path):
    """The score, if it is plain four-part music of a useful length."""
    try:
        s = corpus.parse(path)
    except Exception:
        return None
    if len(s.parts) != 4:
        return None
    bars = [len(p.getElementsByClass("Measure")) for p in s.parts]
    if len(set(bars)) != 1 or bars[0] < 8:
        return None
    if any(p.recurse().getElementsByClass("Voice") for p in s.parts):
        return None
    if any(n.duration.quarterLength > 4 for n in s.recurse().notes):
        return None  # breves: not what a choir sheet of today looks like
    if bars[0] > BARS:
        first = s.parts[0].getElementsByClass("Measure")[0].number
        s = s.measures(first, first + BARS - 1)
    if len({k.sharps for p in s.parts for k in p.recurse().getElementsByClass("KeySignature")
            if k.getOffsetInHierarchy(s) == 0}) > 1:
        return None  # typed in with another key in some voices (bwv4.8): never printed so
    return s


def closed(score):
    """S and A on one staff, T and B on another."""
    out = stream.Score()
    for name, pair in (("Soprano Alto", score.parts[:2]), ("Tenor Bass", score.parts[2:])):
        upper, lower = list(pair)
        part = stream.Part()
        part.partName = name
        lows = list(lower.getElementsByClass("Measure"))
        for i, m in enumerate(upper.getElementsByClass("Measure")):
            new = stream.Measure(number=m.number)
            for el in m.getElementsByClass(["KeySignature", "TimeSignature", "Barline"]):
                new.insert(el.offset, copy.deepcopy(el))
            for k, src in enumerate((m, lows[i])):
                v = stream.Voice(id=str(k + 1))
                for el in src.notesAndRests:
                    el = copy.deepcopy(el)
                    if el.isNote:
                        el.stemDirection = "up" if k == 0 else "down"
                        el.beams.beamsList = []
                    if k == 1:
                        el.lyrics = []
                    v.insert(el.offset, el)
                now = m.getContextByClass("TimeSignature") or meter.TimeSignature("4/4")
                sung = v.notesAndRests.stream()
                for el, beams in zip(sung, now.getBeams(sung)):
                    if el.isNote and beams is not None:
                        el.beams = beams
                new.insert(0, v)
            part.append(new)
        first = part.getElementsByClass("Measure")[0]
        first.insert(0, clef.TrebleClef() if name.startswith("S") else clef.BassClef())
        out.insert(0, part)
    return out


def as_scan(img, rng):
    """A page as a poor scan: a little crooked, soft, unevenly lit, noisy,
    resampled and saved as a low-quality JPEG."""
    h, w = img.shape
    angle = rng.uniform(-0.8, 0.8)
    m = cv2.getRotationMatrix2D((w / 2, h / 2), angle, 1.0)
    img = cv2.warpAffine(img, m, (w, h), borderValue=255)
    d = 0.006 * w
    src = np.float32([[0, 0], [w, 0], [w, h], [0, h]])
    dst = src + np.float32([[rng.uniform(-d, d), rng.uniform(-d, d)] for _ in range(4)])
    img = cv2.warpPerspective(img, cv2.getPerspectiveTransform(src, dst), (w, h), borderValue=255)
    f = rng.uniform(0.5, 0.65)  # about 150-195 dpi
    img = cv2.resize(img, None, fx=f, fy=f, interpolation=cv2.INTER_AREA)
    img = cv2.GaussianBlur(img, (0, 0), rng.uniform(0.4, 0.8))
    x = img.astype(np.float32)
    hh, ww = x.shape
    shade = np.linspace(rng.uniform(0.82, 0.95), 1.0, ww)[None, :] * np.linspace(1.0, rng.uniform(0.85, 1.0), hh)[:, None]
    x = 30 + x * 0.86 * shade
    x += np.random.default_rng(rng.randrange(1 << 30)).normal(0, rng.uniform(4, 9), x.shape)
    x = np.clip(x, 0, 255).astype(np.uint8)
    _, jpg = cv2.imencode(".jpg", x, [cv2.IMWRITE_JPEG_QUALITY, 55])
    return cv2.resize(cv2.imdecode(jpg, 0), (w, h), interpolation=cv2.INTER_CUBIC)


def as_photo(img, rng):
    """A page as a careless phone photo: seen at an angle, the paper bent, a
    shadow across it, low resolution and slightly out of focus."""
    h, w = img.shape
    d = 0.03 * w
    src = np.float32([[0, 0], [w, 0], [w, h], [0, h]])
    dst = src + np.float32([[rng.uniform(0, d) * sx, rng.uniform(0, d) * sy]
                            for sx, sy in ((1, 1), (-1, 1), (-1, -1), (1, -1))])
    img = cv2.warpPerspective(img, cv2.getPerspectiveTransform(src, dst), (w, h), borderValue=255)
    x, y = np.meshgrid(np.arange(w, dtype=np.float32), np.arange(h, dtype=np.float32))
    bend, phase = rng.uniform(0.004, 0.009) * h, rng.uniform(0, 3.14)
    y = y + bend * np.sin(np.pi * x / w + phase)
    img = cv2.remap(img, x, y.astype(np.float32), cv2.INTER_LINEAR, borderValue=255)
    f = rng.uniform(0.33, 0.43)  # about 100-130 dpi
    img = cv2.resize(img, None, fx=f, fy=f, interpolation=cv2.INTER_AREA)
    img = cv2.GaussianBlur(img, (0, 0), rng.uniform(0.7, 1.1))
    hh, ww = img.shape
    gx, gy = np.meshgrid(np.linspace(-1, 1, ww), np.linspace(-1, 1, hh))
    a = rng.uniform(0, 6.28)
    edge = 1 / (1 + np.exp(-6 * (gx * np.cos(a) + gy * np.sin(a) - rng.uniform(-0.4, 0.4))))
    out = (25 + img.astype(np.float32) * 0.85) * (1 - rng.uniform(0.3, 0.5) * edge)
    out += np.random.default_rng(rng.randrange(1 << 30)).normal(0, rng.uniform(4, 8), out.shape)
    _, jpg = cv2.imencode(".jpg", np.clip(out, 0, 255).astype(np.uint8), [cv2.IMWRITE_JPEG_QUALITY, 60])
    return cv2.resize(cv2.imdecode(jpg, 0), (w, h), interpolation=cv2.INTER_CUBIC)


def add_photos(folder):
    for p in sorted(glob.glob(os.path.join(folder, "*", "*.clean-*.png"))):
        rng = random.Random("photo " + os.path.basename(p))
        cv2.imwrite(p.replace(".clean-", ".photo-"), as_photo(cv2.imread(p, 0), rng))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out")
    ap.add_argument("--pieces", type=int, default=36)
    ap.add_argument("--seed", type=int, default=20261226)
    ap.add_argument("--unseen", metavar="DIR",
                    help="leave out every piece already in DIR and put all new ones in OUT/final")
    a = ap.parse_args()
    used = {piece_of(t) for t in glob.glob(os.path.join(a.unseen, "*", "*.truth.musicxml"))} if a.unseen else set()
    if a.unseen and not used:
        ap.error("no pieces found in " + a.unseen)
    rng = random.Random(a.seed)
    paths = [str(p) for p in corpus.getCorePaths()]
    bach = sorted(p for p in paths if "/bach/" in p and p.endswith(".mxl"))
    old = sorted(p for p in paths if "/palestrina/" in p)
    rng.shuffle(bach)
    rng.shuffle(old)
    want_old = a.pieces // 4
    picked = []
    for pool, n in ((old, want_old), (bach, a.pieces)):
        for p in pool:
            if len(picked) >= n:
                break
            if piece_of(p) in used:
                continue
            s = four_voices(p)
            if s is not None:
                picked.append((p, s))
    rng.shuffle(picked)
    for i, (path, score) in enumerate(picked):
        kind = "final" if a.unseen else "tune" if i % 2 == 0 else "test"
        lay = "closed" if (i // 2) % 2 == 0 else "open"
        name = piece_of(path) + "-" + lay
        d = os.path.join(a.out, kind)
        os.makedirs(d, exist_ok=True)
        base = os.path.join(d, name)
        if lay == "closed":
            score = closed(score)
        for el in list(score.recurse().getElementsByClass([layout.SystemLayout, layout.PageLayout])):
            el.activeSite.remove(el)
        truth = base + ".truth.musicxml"
        score.write("musicxml", truth)
        subprocess.run([MSCORE, "-r", "300", "-T", "80", "-o", base + ".clean.png", truth],
                       check=True, capture_output=True)
        pages = sorted(glob.glob(base + ".clean-*.png"))
        for p in pages:
            img = cv2.imread(p, cv2.IMREAD_UNCHANGED)
            if img.ndim == 3 and img.shape[2] == 4:  # transparent paper
                alpha = img[:, :, 3:].astype(np.float32) / 255
                img = (img[:, :, :3] * alpha + 255 * (1 - alpha)).astype(np.uint8)
            if img.ndim == 3:
                img = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)
            # -T trims the page: give it back a paper margin, and a last page with
            # little music the size of a sheet (A4 at 300 dpi). Trimmed to its few
            # bars it would be blown up far beyond any real page.
            right, below = max(60, 2380 - 60 - img.shape[1]), max(60, 3300 - 60 - img.shape[0])
            img = cv2.copyMakeBorder(img, 60, below, 60, right, cv2.BORDER_CONSTANT, value=255)
            cv2.imwrite(p, img)
            cv2.imwrite(p.replace(".clean-", ".scan-"), as_scan(img, rng))
        converter.parse(truth)  # the truth file must be readable
        print(kind, name, len(pages), "pages", flush=True)
    add_photos(a.out)


if __name__ == "__main__":
    main()
