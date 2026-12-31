"""Validate the readback of the real GPU pass, keeping PNGs for inspection."""
from pathlib import Path
from struct import pack
from zlib import compress, crc32

ROOT = Path("artifacts")
HEIGHT = 720


def chunk(tag, data):
    return pack(">I", len(data)) + tag + data + pack(">I", crc32(tag + data))


def read(name, width):
    pixels = (ROOT / f"{name}.rgba").read_bytes()
    return write_png(name, pixels, width)


def write_png(name, pixels, width):
    stride = width * 4
    assert len(pixels) == stride * HEIGHT, f"invalid {name} buffer size"
    lines = [pixels[i:i + stride] for i in range(0, len(pixels), stride)]
    header = pack(">IIBBBBB", width, HEIGHT, 8, 6, 0, 0, 0)
    (ROOT / f"{name}.png").write_bytes(
        bytes.fromhex("89504e470d0a1a0a") + chunk(b"IHDR", header)
        + chunk(b"IDAT", compress(b"".join(bytes(1) + line for line in lines)))
        + chunk(b"IEND", b"")
    )
    return lines


def expect_rgb(lines, x, y, expected, label, tolerance=3):
    actual = tuple(lines[y][x * 4:x * 4 + 3])
    if max(abs(a - b) for a, b in zip(actual, expected)) > tolerance:
        raise AssertionError(f"{label} at ({x}, {y}): expected {expected}, got {actual}")
