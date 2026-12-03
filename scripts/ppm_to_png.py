"""Encode a Bevy RGB PPM snapshot as PNG with the Python standard library."""
import binascii
from pathlib import Path
import struct
import sys
import zlib


def convert(source: str) -> None:
    path = Path(source)
    magic, size, limit, data = path.read_bytes().split(b"\n", 3)
    width, height = map(int, size.split())
    if magic != b"P6" or limit != b"255" or len(data) != width * height * 3:
        raise ValueError("Expected a tightly packed 8-bit RGB PPM screenshot")

    def chunk(kind: bytes, payload: bytes) -> bytes:
        return (
            struct.pack(">I", len(payload)) + kind + payload
            + struct.pack(">I", binascii.crc32(kind + payload) & 0xFFFFFFFF)
        )

    rows = b"".join(b"\0" + data[y * width * 3:(y + 1) * width * 3] for y in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    path.with_suffix(".png").write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    )


if __name__ == "__main__":
    for source in sys.argv[1:]:
        convert(source)
