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


def verify():
    desktop = read("desktop", 1280)
    touch = read("touch", 1600)
    settings = read("settings", 1280)
    # Common 16:9 crop, excluding the left joystick and the menu button.
    samples = [(a[x * 4:x * 4 + 3], b[(x + 160) * 4:(x + 160) * 4 + 3])
               for a, b in zip(desktop[12::4], touch[12::4])
               for x in range(160, 1120, 4)]
    same = sum(max(abs(v - w) for v, w in zip(a, b)) <= 3 for a, b in samples)
    ratio = same / len(samples)
    print(f"Shared crop within 3/255: {ratio:.2%}")
    assert ratio > 0.98, "camera projection differs across viewports"
    assert len({a for a, _ in samples}) > 120, "missing geometry or sky"
    cream = (255, 248, 227)
    for image, x in [(desktop, 640), (touch, 800)]:
        for dx, dy in [(-9, 0), (9, 0), (0, -9), (0, 9)]:
            expect_rgb(image, x + dx, 360 + dy, cream, "reticle")
        for dx in (-7, 7):
            expect_rgb(image, 2 * x - 86 + dx, 78, cream, "pause icon")

    # The common crop alone cannot detect a missing touch overlay or blank menu.
    expect_rgb(touch, 166, 554, cream, "translucent joystick", tolerance=8)
    expect_rgb(settings, 520, 340, (24, 54, 58), "settings panel")
    expect_rgb(settings, 530, 364, (255, 147, 111), "sensitivity fill")
    expect_rgb(settings, 640, 364, cream, "sensitivity thumb")
    expect_rgb(settings, 735, 364, (79, 109, 109), "sensitivity track")


if __name__ == "__main__":
    verify()
