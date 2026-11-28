"""Write a 512x512 RGBA placeholder PNG using only the standard library."""

import struct
import zlib
from pathlib import Path

SIZE = 512
# Solid dark teal, opaque. Replace it before shipping.
RGBA = (18, 74, 79, 255)

pixel = bytes(RGBA)
raw = bytearray()
for _ in range(SIZE):
    raw.append(0)  # filter type: none
    raw.extend(pixel * SIZE)


def chunk(tag: bytes, data: bytes) -> bytes:
    body = tag + data
    return (
        struct.pack(">I", len(data))
        + body
        + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
    )


ihdr = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)  # 8-bit RGBA
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", ihdr)
    + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    + chunk(b"IEND", b"")
)

out = Path(__file__).resolve().parent.parent / "packages/desktop/src-tauri/icons"
out.mkdir(parents=True, exist_ok=True)
(out / "icon.png").write_bytes(png)
print(f"wrote {out / 'icon.png'} ({len(png)} bytes)")
