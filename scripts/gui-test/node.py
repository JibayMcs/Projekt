"""On-screen position of a node header, recorded by the Projekt GUI test helper.

Usage:
  python3 -I node.py POSITIONS NAME      prints "X Y WIDTH" in pixels, relative to the window:
                                         center of the header and its width
  python3 -I node.py POSITIONS           lists the names of the recorded nodes
  python3 -I node.py POSITIONS NAME body    point in the node body (whole frame, low part: the preview)
  python3 -I node.py POSITIONS NAME tree    center of the node row in the tree
  python3 -I node.py POSITIONS - panel      name of the node shown in the parameters panel
  python3 -I node.py POSITIONS - level      name of the open component ("Projet" at the root)
  python3 -I node.py POSITIONS - up         center of the floating "Remonter" button
  python3 -I node.py POSITIONS - ableton    center of the Ableton state of the tool bar
  python3 -I node.py POSITIONS - audio-source  center of the "Son à analyser" list of the panel

Exit codes: 0 found and visible in the editor area, 2 usage,
3 absent (or unreadable file), 4 present but outside the visible area.
"""

import json
import sys

USAGE, ABSENT, OUT_OF_AREA = 2, 3, 4


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def center_of(box, scale):
    """Center and width of a recorded rectangle, in screen pixels."""
    return (
        f"{(box['x'] + box['width'] / 2) * scale:.0f} "
        f"{(box['y'] + box['height'] / 2) * scale:.0f} "
        f"{box['width'] * scale:.0f}"
    )


def main(argv):
    if len(argv) not in (2, 3, 4):
        print(__doc__, file=sys.stderr)
        return USAGE
    try:
        state = load(argv[1])
    except (OSError, ValueError) as error:
        print(f"unreadable positions: {error}", file=sys.stderr)
        return ABSENT
    if len(argv) == 2:
        for n in state.get("nodes", []):
            print(n["name"])
        return 0
    name = argv[2]
    scale = float(state.get("scale", 1.0))
    mode = argv[3] if len(argv) == 4 else "header"
    if mode == "panel":
        print(state.get("panel") or "")
        return 0 if state.get("panel") else ABSENT
    if mode == "level":
        print(state.get("level") or "")
        return 0
    if mode == "audio-source":
        b = state.get("audio_source")
        if not b:
            print('"Son à analyser" list absent from the panel', file=sys.stderr)
            return ABSENT
        print(center_of(b, scale))
        return 0
    if mode == "up":
        b = state.get("up_button")
        if not b:
            print("Up button absent", file=sys.stderr)
            return ABSENT
        print(center_of(b, scale))
        return 0
    if mode == "ableton":
        b = state.get("ableton_status")
        if not b:
            print("Ableton state absent from the tool bar", file=sys.stderr)
            return ABSENT
        print(center_of(b, scale))
        return 0
    key = {"header": "nodes", "body": "frames", "tree": "tree"}.get(mode)
    if key is None:
        print(f"unknown mode: {mode}", file=sys.stderr)
        return USAGE
    found = [n for n in state.get(key, []) if n.get("name") == name]
    if not found:
        print(f'node "{name}" absent from the editor', file=sys.stderr)
        return ABSENT
    r = found[0]["rect"]
    area = state["area"]
    # The rectangles are in egui points; the mouse and the captures work in pixels.
    center_x = r["x"] + r["width"] / 2
    center_y = r["y"] + r["height"] / 2
    if mode == "body":
        # Low part of the frame: the preview (or the body), away from the header.
        center_y = r["y"] + r["height"] * 0.72
    in_area = mode == "tree" or (
        area["x"] <= center_x <= area["x"] + area["width"]
        and area["y"] <= center_y <= area["y"] + area["height"]
    )
    if not in_area:
        print(
            f'node "{name}" outside the visible editor area '
            f"(center {center_x:.0f},{center_y:.0f}; area {area['x']:.0f},{area['y']:.0f} "
            f"{area['width']:.0f}x{area['height']:.0f})",
            file=sys.stderr,
        )
        return OUT_OF_AREA
    print(f"{center_x * scale:.0f} {center_y * scale:.0f} {r['width'] * scale:.0f}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
