"""Painted texts and detector defects of the Projekt GUI test helper (see docs/gui-test.md).

The application writes, next to its positions file `<name>.json`:
  <name>.texts.json    visible texts of the main window (text, rectangle in points, layer, order)
  <name>.defects.json  defects found by the detector in the last frame

Usage:
  python3 -I painted.py find TEXTS TEXT [N]   prints "X Y" in pixels, relative to the window: center
                                              of the visible text TEXT (exact match, else the text
                                              starts with TEXT, else contains it), the topmost one,
                                              or the N-th from the top-left (1-based) if given,
                                              -N counting from the bottom-right;
                                              U+E3B4 in TEXT stands for that character (icons)
  python3 -I painted.py list TEXTS            lists the visible texts with their rectangles
  python3 -I painted.py summary DEFECTS       one count line, then one line per defect
  python3 -I painted.py audit FOLDER [SIZES [ZONE...]]
                                              audit report of a ui-audit.sh output folder (stdout),
                                              limited to the sizes ("1600x900 1280x720") and zones
                                              given; exit 1 if a scenario failed or an unmarked
                                              defect exists

Exit codes: 0 ok, 1 audit with failures or defects, 2 usage, 3 absent or unreadable.
"""

import json
import os
import re
import sys

USAGE, ABSENT = 2, 3


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def norm(text):
    return " ".join(text.split())


def decode(wanted):
    """`U+E3B4` stands for that character (an icon glyph of the Phosphor font)."""
    return re.sub(r"U\+([0-9A-Fa-f]{4,5})", lambda m: chr(int(m.group(1), 16)), wanted)


def find(texts, wanted, nth=None):
    """Center (points) of the text matching `wanted`: exact, then prefix, then substring."""
    wanted = norm(decode(wanted))
    entries = texts.get("texts", [])
    for test in (
        lambda t: t == wanted,
        lambda t: t.startswith(wanted),
        lambda t: wanted in t,
    ):
        found = [e for e in entries if test(norm(e.get("text") or ""))]
        if not found:
            continue
        if nth is None:
            # Topmost layer wins (a menu above the bar); then the last painted.
            e = max(enumerate(found), key=lambda p: (p[1].get("order", 0), p[0]))[1]
        else:
            found.sort(key=lambda e: (round(e["rect"]["y"] / 4), e["rect"]["x"]))
            if nth == 0 or abs(nth) > len(found):
                return None
            e = found[nth - 1] if nth > 0 else found[nth]
        r = e["rect"]
        return (r["x"] + r["width"] / 2, r["y"] + r["height"] / 2)
    return None


def describe(d):
    r = d["rect"]
    where = f"[{r['x']:.0f},{r['y']:.0f} {r['width']:.0f}x{r['height']:.0f}]"
    text = d.get("text") or "(shape)"
    if d.get("other"):
        text = f"{text!r} / {d['other']!r}"
    else:
        text = repr(text)
    mark = f" ({d['mark']})" if d.get("mark") else ""
    return f"{d['kind']}{mark} {text} {where} layer {d.get('layer', '?')}"


def key(d):
    """Identity of a defect across steps: same kind, texts (digits aside), layer kind and rounded place."""
    r = d["rect"]
    layer = (d.get("layer") or "").split(" ")[0]
    # Digits are ignored: a counter ("84 i/s", "0:12.3") is the same defect at every frame.
    texts = [re.sub(r"\d+", "#", t) if t else t for t in (d.get("text"), d.get("other"))]
    return (d["kind"], *texts, layer, round(r["x"] / 8), round(r["y"] / 8))


def counts(defects):
    real = [d for d in defects if not d.get("mark")]
    marked = [d for d in defects if d.get("mark")]
    by = {}
    for d in real:
        by[d["kind"]] = by.get(d["kind"], 0) + 1
    return real, marked, by


def summary(path):
    data = load(path)
    defects = data.get("defects", [])
    real, marked, by = counts(defects)
    detail = ", ".join(f"{k} {v}" for k, v in sorted(by.items())) or "none"
    print(f"detector: {len(real)} defect(s) ({detail}), {len(marked)} marked to check")
    for d in real:
        print(f"    DEFECT {describe(d)}")
    for d in marked:
        print(f"    check  {describe(d)}")


def audit(folder, sizes=None, zones=None):
    """Report of a ui-audit.sh run: folder/<size>/<zone>/<scenario>/ with report.txt, *.defects.json
    and status (exit code of gui-test.sh)."""
    lines = []
    failed = 0
    total_real = 0
    total_marked = 0
    per_zone = {}
    for size in sorted(os.listdir(folder)):
        size_dir = os.path.join(folder, size)
        if not os.path.isdir(size_dir) or not re.fullmatch(r"\d+x\d+", size):
            continue
        if sizes and size not in sizes:
            continue
        for zone in sorted(os.listdir(size_dir)):
            zone_dir = os.path.join(size_dir, zone)
            if not os.path.isdir(zone_dir) or (zones and zone not in zones):
                continue
            for scenario in sorted(os.listdir(zone_dir)):
                sdir = os.path.join(zone_dir, scenario)
                if not os.path.isdir(sdir):
                    continue
                status = "?"
                try:
                    with open(os.path.join(sdir, "status"), encoding="utf-8") as f:
                        status = f.read().strip()
                except OSError:
                    pass
                steps = 0
                failures = 0
                try:
                    with open(os.path.join(sdir, "report.txt"), encoding="utf-8") as f:
                        for line in f:
                            if line.startswith("== step "):
                                steps += 1
                            if "FAILURE:" in line:
                                failures += 1
                except OSError:
                    pass
                unique = {}
                for name in sorted(os.listdir(sdir)):
                    if not name.endswith(".defects.json"):
                        continue
                    try:
                        data = load(os.path.join(sdir, name))
                    except (OSError, ValueError):
                        continue
                    step = name.split("-", 1)[0]
                    for d in data.get("defects", []):
                        unique.setdefault(key(d), (d, step))
                real = [(d, s) for d, s in unique.values() if not d.get("mark")]
                marked = [(d, s) for d, s in unique.values() if d.get("mark")]
                ok = status == "0" and failures == 0
                if not ok:
                    failed += 1
                total_real += len(real)
                total_marked += len(marked)
                z = per_zone.setdefault((zone, size), [0, 0, 0])
                z[0] += len(real)
                z[1] += len(marked)
                z[2] += 0 if ok else 1
                lines.append(
                    f"{size} {zone}/{scenario}: {'ok' if ok else 'FAILED'} (exit {status}), {max(steps - 1, 0)} step(s), "
                    f"{failures} check failure(s), {len(real)} defect(s), {len(marked)} marked"
                )
                for d, s in sorted(real, key=lambda p: (p[1], p[0]["kind"])):
                    lines.append(f"    step {s}: DEFECT {describe(d)}")
                for d, s in sorted(marked, key=lambda p: (p[1], p[0]["kind"])):
                    lines.append(f"    step {s}: check  {describe(d)}")
    print("UI audit (scripts/ui-audit.sh): unique defects per scenario, all steps merged")
    print()
    print("Per zone and size: defects / marked to check / failed scenarios")
    for (zone, size), (r, m, f) in sorted(per_zone.items()):
        print(f"  {zone:12} {size:9} {r:4} / {m:4} / {f}")
    print()
    for line in lines:
        print(line)
    print()
    print(f"total: {total_real} defect(s), {total_marked} marked to check, {failed} failed scenario(s)")
    return 1 if failed or total_real else 0


def main(argv):
    if len(argv) < 3:
        print(__doc__, file=sys.stderr)
        return USAGE
    cmd, path = argv[1], argv[2]
    if cmd == "audit":
        sizes = argv[3].split() if len(argv) > 3 else None
        return audit(path, sizes, argv[4:] or None)
    try:
        data = load(path)
    except (OSError, ValueError) as error:
        print(f"unreadable {path}: {error}", file=sys.stderr)
        return ABSENT
    if cmd == "find" and len(argv) in (4, 5):
        nth = int(argv[4]) if len(argv) == 5 else None
        point = find(data, argv[3], nth)
        if point is None:
            print(f"text not visible: {argv[3]!r}", file=sys.stderr)
            return ABSENT
        scale = float(data.get("scale", 1.0))
        print(f"{point[0] * scale:.0f} {point[1] * scale:.0f}")
        return 0
    if cmd == "list":
        for e in data.get("texts", []):
            r = e["rect"]
            print(f"{r['x']:7.1f} {r['y']:6.1f} {r['width']:6.1f}x{r['height']:<5.1f} {e.get('layer', '')[:24]:24} {e.get('text')!r}")
        return 0
    if cmd == "summary":
        summary(path)
        return 0
    print(__doc__, file=sys.stderr)
    return USAGE


if __name__ == "__main__":
    sys.exit(main(sys.argv))
