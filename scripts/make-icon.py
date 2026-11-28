"""Draw the Reka Gaming app icon as a 1024x1024 PNG, standard library only.

Same pixel-art style as the RekaBytes RO3 icon (rekabytes-brand): a sprite
with a dark outline on a glowing plate, with square sparkles. Here the sprite
is a gamepad with a gold download arrow, in the app's blue.

    python3 scripts/make-icon.py crates/desktop/icons/source.png
    cd crates/desktop && cargo tauri icon icons/source.png

Keep the pixel art crisp: every sprite cell is a whole number of pixels.
"""

import math
import struct
import sys
import zlib

SIZE = 1024

# The app's tokens (crates/desktop/frontend/src/app.css), plus RekaBytes gold.
BG_EDGE = (11, 13, 18)
BG_GLOW = (30, 44, 92)
HALO = (91, 140, 255)
COLORS = {
    "o": (7, 9, 16),  # outline
    "h": (157, 184, 255),  # highlight
    "b": (91, 140, 255),  # accent blue
    "d": (58, 95, 196),  # shade
    "k": (18, 21, 29),  # d-pad, raised surface colour
    "g": (245, 185, 66),  # gold
    "G": (201, 130, 26),  # ember
    "w": (236, 233, 255),  # mist
}

W, H = 24, 16


def sprite():
    """Build the gamepad on a 24x16 grid of colour keys."""
    grid = [["." for _ in range(W)] for _ in range(H)]
    fill = set()
    for y in range(2, 11):
        for x in range(1, 23):
            fill.add((x, y))
    for y in range(11, 15):
        for x in list(range(1, 8)) + list(range(16, 23)):
            fill.add((x, y))
    for x in list(range(3, 9)) + list(range(15, 21)):
        fill.add((x, 1))
    # Round the corners.
    for cell in [(1, 2), (22, 2), (1, 14), (7, 14), (16, 14), (22, 14), (7, 13), (16, 13)]:
        fill.discard(cell)
    for x, y in fill:
        top = (x, y - 1) not in fill
        bottom = (x, y + 1) not in fill
        grid[y][x] = "h" if top else "d" if bottom else "b"
    # Outline: empty cells touching the body.
    for y in range(H):
        for x in range(W):
            if (x, y) in fill:
                continue
            if any((x + dx, y + dy) in fill for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                grid[y][x] = "o"
    # D-pad.
    for x in range(3, 8):
        grid[6][x] = "k"
    for y in range(4, 9):
        grid[y][5] = "k"
    # Face buttons.
    grid[4][18] = "g"
    grid[8][18] = "G"
    grid[6][16] = "w"
    grid[6][20] = "w"
    # Download arrow in the middle.
    for y in range(4, 7):
        grid[y][11] = "g"
        grid[y][12] = "G"
    for x in range(9, 15):
        grid[7][x] = "g" if x < 12 else "G"
    for x in range(10, 14):
        grid[8][x] = "g" if x < 12 else "G"
    grid[9][11] = "g"
    grid[9][12] = "G"
    return grid


def mix(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def plate_coverage(x, y):
    """Antialiased rounded square, the macOS icon grid: 824 px, radius 185."""
    lo, hi, r = 100, 924, 185
    total = 0
    for sy in (0.125, 0.375, 0.625, 0.875):
        for sx in (0.125, 0.375, 0.625, 0.875):
            px, py = x + sx, y + sy
            cx = min(max(px, lo + r), hi - r)
            cy = min(max(py, lo + r), hi - r)
            if (px - cx) ** 2 + (py - cy) ** 2 <= r * r and lo <= px <= hi and lo <= py <= hi:
                total += 1
    return total / 16


def render():
    u = 26
    grid = sprite()
    ox = (SIZE - W * u) // 2
    oy = (SIZE - H * u) // 2 + 20
    sparkles = [(232, 250, "g"), (770, 232, "w"), (790, 760, "b"), (210, 740, "w"), (300, 180, "b")]

    rows = bytearray()
    for y in range(SIZE):
        rows.append(0)
        for x in range(SIZE):
            inside = 100 <= x < 924 and 100 <= y < 924 and (285 <= x < 739 or 285 <= y < 739)
            cover = 1.0 if inside else plate_coverage(x, y)
            if cover == 0:
                rows.extend((0, 0, 0, 0))
                continue
            d = math.hypot((x - 512) / 512, (y - 470) / 512)
            colour = mix(BG_GLOW, BG_EDGE, min(d / 0.95, 1))
            halo = max(0.0, 1 - math.hypot((x - 512) / 330, (y - 520) / 260)) ** 2
            colour = mix(colour, HALO, halo * 0.5)
            gx, gy = (x - ox) // u, (y - oy) // u
            if 0 <= gx < W and 0 <= gy < H and x >= ox and y >= oy and grid[gy][gx] != ".":
                colour = COLORS[grid[gy][gx]]
            for sx, sy, key in sparkles:
                if sx <= x < sx + 18 and sy <= y < sy + 18:
                    colour = COLORS[key]
            rows.extend((*colour, round(255 * cover)))
    return bytes(rows)


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: make-icon.py OUT.png")
    ihdr = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(render(), 9))
        + chunk(b"IEND", b"")
    )
    with open(sys.argv[1], "wb") as out:
        out.write(png)


if __name__ == "__main__":
    main()
