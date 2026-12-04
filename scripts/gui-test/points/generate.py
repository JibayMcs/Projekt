"""Writes the two small files of the point cloud bench scenario, next to this script.

Usage: python3 -I scripts/gui-test/points/generate.py

- cloud.ply: a colored torus knot, binary little endian PLY (x y z red green blue).
- splats.ply: a sphere of flat Gaussian splats, 3DGS layout of degree 0, in the frame of the
  3DGS trainers (Y down), as read by default by `geometry.import_splats`.

Deterministic: no random number is drawn.
"""

import math
import pathlib
import struct

FOLDER = pathlib.Path(__file__).resolve().parent
SH_C0 = 0.28209479177387814
GOLDEN_ANGLE = math.pi * (3.0 - math.sqrt(5.0))


def header(count, properties):
    lines = ["ply", "format binary_little_endian 1.0", f"element vertex {count}"]
    lines += [f"property {kind} {name}" for kind, name in properties]
    lines.append("end_header")
    return ("\n".join(lines) + "\n").encode("ascii")


def rainbow(t):
    return [0.5 + 0.5 * math.cos(2.0 * math.pi * (t + shift)) for shift in (0.0, 1.0 / 3.0, 2.0 / 3.0)]


def cloud(count=8000):
    properties = [("float", n) for n in "xyz"] + [("uchar", n) for n in ("red", "green", "blue")]
    data = bytearray(header(count, properties))
    for i in range(count):
        t = i / count
        u = 2.0 * math.pi * t
        # (2, 3) torus knot, thickened by a spiral around the curve.
        ring = 2.0 + math.cos(3.0 * u)
        around = i * GOLDEN_ANGLE
        thickness = 0.35 * math.sqrt((i * 0.618034) % 1.0)
        x = ring * math.cos(2.0 * u) + thickness * math.cos(around)
        y = ring * math.sin(2.0 * u) + thickness * math.sin(around)
        z = math.sin(3.0 * u) + thickness * math.sin(around * 1.7)
        data += struct.pack("<3f3B", x, y, z, *(round(255 * c) for c in rainbow(t)))
    return bytes(data)


def splats(count=2500):
    names = ["x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity", "scale_0", "scale_1", "scale_2"]
    names += ["rot_0", "rot_1", "rot_2", "rot_3"]
    data = bytearray(header(count, [("float", n) for n in names]))
    for i in range(count):
        y = 1.0 - 2.0 * (i + 0.5) / count
        radius = math.sqrt(1.0 - y * y)
        angle = i * GOLDEN_ANGLE
        x, z = radius * math.cos(angle), radius * math.sin(angle)
        color = rainbow(0.5 * (y + 1.0) * 0.7 + angle / (2.0 * math.pi) % 1.0 * 0.15)
        # Rotation taking the local Z axis (the thin one) to the normal of the sphere.
        w, qx, qy = 1.0 + z, -y, x
        norm = math.sqrt(w * w + qx * qx + qy * qy) or 1.0
        data += struct.pack(
            "<14f",
            x, y, z,
            *((c - 0.5) / SH_C0 for c in color),
            3.0,  # opacity logit
            math.log(0.05), math.log(0.05), math.log(0.008),
            w / norm, qx / norm, qy / norm, 0.0,
        )
    return bytes(data)


if __name__ == "__main__":
    for name, content in (("cloud.ply", cloud()), ("splats.ply", splats())):
        (FOLDER / name).write_bytes(content)
        print(f"{name}: {len(content)} bytes")
