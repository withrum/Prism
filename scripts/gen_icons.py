#!/usr/bin/env python3
"""Generate the Prism crystal icon set (stdlib only): PNG (RGBA) + ICO."""
import math, os, struct, zlib

OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "icons")


def png(size):
    w = h = size
    px = bytearray()
    cx = cy = (size - 1) / 2
    r_out = size * 0.46
    for y in range(h):
        px.append(0)
        for x in range(w):
            dx, dy = x - cx, y - cy
            # rounded-square mask
            n = 5.0
            d = (abs(dx) / r_out) ** n + (abs(dy) / r_out) ** n
            if d > 1.0:
                px += bytes((0, 0, 0, 0))
                continue
            a = 255 if d < 0.94 else int(255 * (1 - d) / 0.06)
            t = (x + y) / (2 * size)
            # base gradient navy -> deep blue
            r = int(14 + 10 * t)
            g = int(18 + 30 * t)
            b = int(40 + 70 * t)
            # prism triangle
            tri_h = size * 0.56
            top = cy - tri_h / 2
            ty = (y - top) / tri_h
            if 0 <= ty <= 1:
                half = ty * size * 0.26
                if abs(dx) <= half:
                    inside = 1 - abs(dx) / max(half, 1)
                    r = int(180 + 60 * inside)
                    g = int(220 + 30 * inside)
                    b = 255
                    edge = abs(abs(dx) - half)
                    if edge < size * 0.012:
                        r, g, b = 255, 255, 255
            # refracted spectrum beam on the right
            if dx > size * 0.05 and abs(dy - (dx - size * 0.05) * 0.35 + size * 0.02) < size * 0.07:
                k = (dy + size * 0.1) / (size * 0.2)
                k = min(max(k, 0), 1)
                r = int(255 * (1 - k) + 10 * k)
                g = int(69 + 140 * k)
                b = int(58 + 190 * k)
            px += bytes((min(r, 255), min(g, 255), min(b, 255), a))
    raw = bytes(px)

    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def ico(sizes):
    imgs = [png(s) for s in sizes]
    head = struct.pack("<HHH", 0, 1, len(sizes))
    off = 6 + 16 * len(sizes)
    entries = b""
    for s, d in zip(sizes, imgs):
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), off)
        off += len(d)
    return head + entries + b"".join(imgs)


os.makedirs(OUT, exist_ok=True)
for name, s in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)]:
    open(os.path.join(OUT, name), "wb").write(png(s))
open(os.path.join(OUT, "icon.ico"), "wb").write(ico([16, 32, 48, 64, 128, 256]))
print("icons written to", os.path.abspath(OUT))
