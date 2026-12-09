"""Draw the app icon (a microphone on a rounded gradient tile) and write every
file the build uses. Needs Pillow:  python make_icons.py

Outputs, next to this script:
  icon.png (512), 128x128@2x.png (256), 128x128.png, 32x32.png  - Tauri bundle icons
  icon.ico (16..256)                                            - Windows exe, taskbar, shortcuts
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
S = 1024  # drawing canvas; everything is downscaled from it
TOP, BOTTOM = (79, 70, 229), (155, 89, 200)  # indigo -> purple
WHITE = (255, 255, 255, 255)


def tile() -> Image.Image:
    gradient = Image.new("RGBA", (S, S))
    px = gradient.load()
    for y in range(S):
        t = y / (S - 1)
        color = tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)) + (255,)
        for x in range(S):
            px[x, y] = color
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), radius=224, fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(gradient, (0, 0), mask)
    return out


def microphone(img: Image.Image) -> None:
    d = ImageDraw.Draw(img)
    cx, w = S // 2, 60  # centre line, stroke width
    r = w // 2

    def dot(x: int, y: int) -> None:
        d.ellipse((x - r, y - r, x + r, y + r), fill=WHITE)

    # Capsule.
    d.rounded_rectangle((cx - 124, 168, cx + 124, 592), radius=124, fill=WHITE)

    # Cradle: a U around the lower half of the capsule, with rounded ends.
    arc_y, arc_r, arm_top = 460, 222, 404
    box = (cx - arc_r - r, arc_y - arc_r - r, cx + arc_r + r, arc_y + arc_r + r)
    d.arc(box, start=0, end=180, fill=WHITE, width=w)
    for x in (cx - arc_r, cx + arc_r):
        d.rectangle((x - r, arm_top, x + r, arc_y), fill=WHITE)
        dot(x, arm_top)

    # Stem and base.
    base_y = 812
    d.rectangle((cx - r, arc_y + arc_r - r, cx + r, base_y), fill=WHITE)
    d.rectangle((cx - 136, base_y - r, cx + 136, base_y + r), fill=WHITE)
    dot(cx - 136, base_y)
    dot(cx + 136, base_y)


def main() -> None:
    art = tile()
    microphone(art)

    def sized(n: int) -> Image.Image:
        return art.resize((n, n), Image.LANCZOS)

    sized(512).save(HERE / "icon.png")
    sized(256).save(HERE / "128x128@2x.png")
    sized(128).save(HERE / "128x128.png")
    sized(32).save(HERE / "32x32.png")
    ico_sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    sized(256).save(HERE / "icon.ico", sizes=[(n, n) for n in ico_sizes])


if __name__ == "__main__":
    main()
