#!/usr/bin/env python3
"""Compare read pages with the notes that were engraved, bar by bar.

A bar of a staff is right when every note has the engraved sounding pitch,
start and length. Not judged: ties, slurs, lyrics, dynamics, and which voice
a note belongs to. A whole staff read an octave off counts as right, because
the app asks about that afterwards (LIB-13).

Bars are lined up by content, so one missed bar line costs the bars around it
and not the rest of the page. A bar that was engraved but never read counts as
wrong, and as marked if a bar beside the gap is marked.

  python compare.py DIR            error rate and how well each doubt sign works
"""
import glob
import json
import os
import re
import sys
import xml.etree.ElementTree as ET
from collections import defaultdict
from fractions import Fraction as F

LOOKS = ("clean", "scan", "photo")
STEP = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def staves(xml):
    """MusicXML text to a list of staves. A staff is a list of bars, and a
    bar is {"notes": {(start, length, midi)}, "short": bool, "lengths": set}.
    `short` means a voice does not fill the bar (what the app's bar check looks
    for); `lengths` is how long each voice in the bar is."""
    root = ET.fromstring(re.sub(r"<!DOCTYPE[^>]*>", "", xml))
    out = []
    for part in root.findall("part"):
        n_staves = max([int(x.text) for x in part.iter("staves")] + [1])
        cols = [[] for _ in range(n_staves)]
        div, beats = F(1), None
        measures = part.findall("measure")
        for mi, m in enumerate(measures):
            now = F(0)
            last = F(0)
            notes = [set() for _ in range(n_staves)]
            sums = defaultdict(F)
            for el in m:
                if el.tag == "attributes":
                    if el.find("divisions") is not None:
                        div = F(el.find("divisions").text)
                    t = el.find("time")
                    if t is not None and t.find("beats") is not None:
                        beats = F(int(t.find("beats").text) * 4, int(t.find("beat-type").text))
                elif el.tag in ("backup", "forward"):
                    d = F(el.find("duration").text) / div
                    now += d if el.tag == "forward" else -d
                    if el.tag == "forward":
                        sums[(el.findtext("staff", "1"), el.findtext("voice", "1"))] += d
                elif el.tag == "note" and el.find("grace") is None:
                    d = F(el.findtext("duration", "0")) / div
                    chord = el.find("chord") is not None
                    start = last if chord else now
                    st = int(el.findtext("staff", "1")) - 1
                    p = el.find("pitch")
                    if p is not None:
                        midi = 12 * (int(p.findtext("octave")) + 1) + STEP[p.findtext("step")]
                        midi += int(float(p.findtext("alter", "0")))
                        notes[st].add((start, d, midi))
                    if not chord:
                        last = now
                        now += d
                        sums[(el.findtext("staff", "1"), el.findtext("voice", "1"))] += d
            for s in range(n_staves):
                mine = [v for (st, _), v in sums.items() if int(st) - 1 == s]
                edge = mi == 0 or mi == len(measures) - 1  # pickup and its last bar
                off = beats is not None and any(v > beats or (v != beats and not edge) for v in mine)
                cols[s].append({"notes": frozenset(notes[s]), "short": off, "lengths": frozenset(mine)})
        out.extend(cols)
    return out


def shifted(notes, k):
    return frozenset((a, b, c + k) for a, b, c in notes) if k else notes


def likeness(a, b):
    if a == b:
        return 1.0
    return len(a & b) / max(1, len(a | b))


def align(read, truth):
    """Pairs (read index or None, truth index or None), best by content."""
    n, m, gap = len(read), len(truth), 0.7
    cost = [[0.0] * (m + 1) for _ in range(n + 1)]
    for i in range(n + 1):
        for j in range(m + 1):
            if i == 0 or j == 0:
                cost[i][j] = gap * (i + j)
                continue
            swap = cost[i - 1][j - 1] + 1.0 - likeness(read[i - 1], truth[j - 1])
            cost[i][j] = min(swap, cost[i - 1][j] + gap, cost[i][j - 1] + gap)
    pairs, i, j = [], n, m
    while i or j:
        if i and j and abs(cost[i][j] - (cost[i - 1][j - 1] + 1.0 - likeness(read[i - 1], truth[j - 1]))) < 1e-9:
            i, j = i - 1, j - 1
            pairs.append((i, j))
        elif i and abs(cost[i][j] - (cost[i - 1][j] + gap)) < 1e-9:
            i -= 1
            pairs.append((i, None))
        else:
            j -= 1
            pairs.append((None, j))
    return pairs[::-1]


def judge(read, truth):
    """One staff: (right?, for every read bar) and, for every engraved bar
    that was not read, the index of the read bar just after the gap."""
    best = None
    for k in (0, 12, -12):
        pairs = align([shifted(b, k) for b in read], truth)
        ok = {i: j is not None and shifted(read[i], k) == truth[j] for i, j in pairs if i is not None}
        lost, at = [], 0
        for i, j in pairs:
            if i is None:
                lost.append(at)
            else:
                at = i + 1
        score = sum(ok.values())
        if best is None or score > best[0]:
            best = (score, [ok[i] for i in range(len(read))], lost)
    return best[1], best[2]


def ends_bar(rhythm, seen):
    """As the MusicXML writer: a repeat start before any note opens the bar."""
    return "barline" in rhythm or ("repeat" in rhythm and (seen or rhythm != "repeatStart"))


def token_bars(strips, n_staves_of):
    """Lowest decoder probability per bar for every staff, following the order
    the strips are joined in. Doubt about a clef, key or time counts for the
    rest of the strip. A sure decoder says about 0.90, not 1."""
    out = defaultdict(list)
    rows = defaultdict(list)
    for s in strips:
        rows[s["staff"]].append(s)
    base = 0
    for staff in sorted(rows):
        halves = ("upper", "lower") if n_staves_of(staff, rows) == 2 else ("",)
        for s in rows[staff]:
            head = 1.0
            low = [1.0] * len(halves)
            seen = False
            for text, p in zip(s["tokens"], s["sure"]):
                f = text.split(" ")
                rhythm, pos = f[0], f[-1]
                worst = min(p[0], p[3]) if rhythm in ("chord",) or "barline" in rhythm else min(p)
                if rhythm.startswith(("clef", "keySig", "timeSig")):
                    head = min(head, worst)
                    continue
                hit = [k for k, h in enumerate(halves) if pos.startswith(h)] or range(len(halves))
                for k in hit:
                    low[k] = min(low[k], worst)
                if rhythm.startswith(("note", "rest")):
                    seen = True
                if ends_bar(rhythm, seen):
                    for k in range(len(halves)):
                        out[base + k].append(min(low[k], head))
                    low, seen = [1.0] * len(halves), False
            if seen:
                for k in range(len(halves)):
                    out[base + k].append(min(low[k], head))
        base += len(halves)
    return out


def match_staves(read, truth):
    """For each engraved staff the read staff to compare with, or None. The
    order is kept; when the counts differ, by likeness."""
    if len(read) == len(truth):
        return list(range(len(truth)))
    out, start = [], 0
    for t in truth:
        want = set().union(*t) if t else set()
        opts = [(likeness(frozenset(set().union(*r) if r else set()), frozenset(want)), -i)
                for i, r in enumerate(read) if i >= start]
        s, i = max(opts, default=(0, 0))
        out.append(-i if s > 0 else None)
        if s > 0:
            start = -i + 1
    return out


def bars_per_strip(strips):
    """{staff: [(system, bars), ...]}, bars counted as `token_bars` does."""
    out = defaultdict(list)
    for s in strips:
        n, seen = 0, False
        for text in s["tokens"]:
            rhythm = text.split(" ")[0]
            if rhythm.startswith(("note", "rest")):
                seen = True
            if ends_bar(rhythm, seen):
                n, seen = n + 1, False
        out[s["staff"]].append((s["system"], n + seen))
    return out


def uneven(read, systems=None):
    """For every staff, the bars where the voices over all staves are not
    equally long. A short bar printed on purpose (before a repeat) is short in
    every voice. `systems` gives for every staff its [(system, bars), ...]; a
    system whose staves have different numbers of bars is marked whole, and
    the others are still compared bar by bar."""
    systems = systems or [[(0, len(s))] for s in read]
    at = []  # per staff: system -> its bars
    for s, parts in zip(read, systems):
        if sum(n for _, n in parts) != len(s):
            return [[True] * len(x) for x in read]
        here, i = {}, 0
        for system, n in parts:
            here[system] = s[i:i + n]
            i += n
        at.append(here)
    out = []
    for here, parts in zip(at, systems):
        marks = []
        for system, n in parts:
            row = [x[system] for x in at if system in x]
            if len({len(x) for x in row}) > 1:
                marks += [True] * n
            else:
                marks += [len(set().union(*(x[i]["lengths"] for x in row))) > 1 for i in range(n)]
        out.append(marks)
    return out


def bars_of(pages, truth_xml):
    """Every judged bar of a piece as a dict: right, short, sure, differs."""
    truth = [[b["notes"] for b in s] for s in staves(truth_xml)]
    read = [[] for _ in truth]
    extra, failed = 0, 0
    for path in pages:
        d = json.load(open(path))
        if "error" in d:
            failed += 1
            continue
        try:
            a, b = staves(d["xml"]), staves(d["xml2"])
        except ET.ParseError:
            failed += 1
            continue
        grand = {s["staff"]: s["grand"] for s in d["strips"]}
        sure = token_bars(d["strips"], lambda st, _: 2 if grand[st] else 1)
        which = match_staves([[x["notes"] for x in s] for s in a], truth)
        per = bars_per_strip(d["strips"])
        rows = [per[st] for st in sorted(per) for _ in range(2 if grand[st] else 1)]
        odd = uneven(a, rows) if len(rows) == len(a) else [[True] * len(s) for s in a]
        first = staff_index(d["xml"])
        doubts = {(first[x["part"]] + x["staff"] - 1, x["measure"]) for x in d.get("doubts", [])}
        extra += len(a) - len({w for w in which if w is not None})
        for t, w in enumerate(which):
            if w is None:
                continue
            bars = a[w]
            other = [x["notes"] for x in b[w]] if w < len(b) and len(a) == len(b) else []
            same, gaps = judge_same([x["notes"] for x in bars], other)
            low = sure.get(w, [])
            mapped = len(low) == len(bars)
            for i, x in enumerate(bars):
                read[t].append({"notes": x["notes"], "short": x["short"],
                                "sure": low[i] if mapped else 0.0, "mapped": mapped,
                                "uneven": odd[w][i], "doubt": (w, i) in doubts,
                                "differs": not same[i] or i in gaps or i + 1 in gaps})
    out = []
    for t, bars in enumerate(read):
        right, lost = judge([x["notes"] for x in bars], truth[t])
        for x, ok in zip(bars, right):
            out.append({**{k: x[k] for k in ("short", "uneven", "doubt", "sure", "differs", "mapped")}, "right": ok, "lost": False})
        for at in lost:
            near = [bars[i] for i in (at - 1, at) if 0 <= i < len(bars)]
            out.append({"right": False, "lost": True, "mapped": True,
                        "short": any(x["short"] for x in near),
                        "uneven": any(x["uneven"] for x in near),
                        "doubt": any(x["doubt"] for x in near),
                        "differs": any(x["differs"] for x in near),
                        "sure": min([x["sure"] for x in near], default=0.0)})
    return out, failed, extra


def staff_index(xml):
    """The first staff of every part, counted over the whole page."""
    out, n = [], 0
    for part in ET.fromstring(re.sub(r"<!DOCTYPE[^>]*>", "", xml)).findall("part"):
        out.append(n)
        n += max([int(x.text) for x in part.iter("staves")] + [1])
    return out


def judge_same(a, b):
    pairs = align(a, b)
    same = {i: j is not None and a[i] == b[j] for i, j in pairs if i is not None}
    gaps, at = set(), 0
    for i, _ in pairs:
        if i is None:
            gaps.add(at)
        else:
            at = i + 1
    return [same[i] for i in range(len(a))], gaps


def rates(bars, marked):
    """(share of wrong bars marked, share of right bars marked)"""
    wrong = [marked(b) for b in bars if not b["right"]]
    right = [marked(b) for b in bars if b["right"]]
    return sum(wrong) / max(1, len(wrong)), sum(right) / max(1, len(right))


def doubtful(b):
    """What the app marks: `cantor_homr::doubt`, written by `repair_try`."""
    return b["doubt"]


def old_rule(b):
    """The rule of 2026-12-26, before the repair."""
    return b["uneven"] or b["sure"] < 0.75


def load(folder):
    data = {}
    for t in sorted(glob.glob(os.path.join(folder, "*.truth.musicxml"))):
        base = t[: -len(".truth.musicxml")]
        for look in LOOKS:
            pages = sorted(glob.glob(f"{base}.{look}-*.read.json"))
            n = len(glob.glob(f"{base}.{look}-*.png"))
            if n and len(pages) == n:
                data[(os.path.basename(base), look)] = bars_of(pages, open(t, encoding="utf-8").read())
    return data


def main():
    data = load(sys.argv[1])
    for look in LOOKS:
        for lay in ("open", "closed"):
            sel = {k: v for k, v in data.items() if k[1] == look and k[0].endswith(lay)}
            bars = [b for v in sel.values() for b in v[0]]
            if not bars:
                continue
            wrong = sum(not b["right"] for b in bars)
            print(f"{look:5} {lay:6} {len(sel):3} pieces {len(bars):5} bars, wrong {wrong:4} ({100 * wrong / len(bars):.1f}%), "
                  f"never read {sum(b['lost'] for b in bars)}, unreadable pages {sum(v[1] for v in sel.values())}, "
                  f"extra staves {sum(v[2] for v in sel.values())}, no probability {sum(not b['mapped'] for b in bars)}")
    bars = [b for v in data.values() for b in v[0]]
    print(f"\nall {len(bars)} bars, {sum(not b['right'] for b in bars)} wrong")
    for look in LOOKS:
        some = [b for (_, k), v in data.items() if k == look for b in v[0]]
        w, r = rates(some, doubtful)
        n = sum(not b["right"] for b in some)
        hit = sum(doubtful(b) for b in some if not b["right"])
        print(f"chosen rule, {look:5}: {hit}/{n} wrong bars marked ({100 * w:.1f}%), right bars marked {100 * r:.1f}%")
    w, r = rates(bars, doubtful)
    print(f"chosen rule, all  : wrong bars marked {100 * w:.1f}%, right bars marked {100 * r:.1f}%\n")
    print("sign of doubt                      wrong bars marked   right bars marked")
    signs = [("rule of 2026-12-26", old_rule), ("bar check", lambda b: b["short"]), ("voices not equally long", lambda b: b["uneven"]),
             ("second look differs", lambda b: b["differs"])]
    signs += [(f"probability < {t}", lambda b, t=t: b["sure"] < t) for t in (0.5, 0.6, 0.7, 0.75, 0.8, 0.84, 0.86, 0.87, 0.88)]
    signs += [(f"uneven, differs or < {t}", lambda b, t=t: b["uneven"] or b["differs"] or b["sure"] < t)
              for t in (0.5, 0.6, 0.7, 0.75, 0.8, 0.84, 0.86, 0.87)]
    signs += [(f"uneven or < {t} (one look)", lambda b, t=t: b["uneven"] or b["sure"] < t)
              for t in (0.6, 0.7, 0.75, 0.8, 0.84, 0.86, 0.87)]
    for name, f in signs:
        w, r = rates(bars, f)
        print(f"{name:34} {100 * w:12.1f}% {100 * r:18.1f}%")
    worst = sorted(data.items(), key=lambda kv: -sum(not b["right"] for b in kv[1][0]) / max(1, len(kv[1][0])))
    print("\nworst pieces")
    for (name, look), (b, failed, extra) in worst[:10]:
        print(f"  {name} {look}: {sum(not x['right'] for x in b)}/{len(b)} wrong")


if __name__ == "__main__":
    main()
