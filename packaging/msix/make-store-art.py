"""Builds the Partner Center "Store logos" and hero images from app-icon.png and VM screenshots.

Usage (repo root):  python3 packaging/msix/make-store-art.py
Inputs: app-icon.png and target-msix/shots/{01-clipboard,03-tools,04-stats}.png (full 3024x1796
captures from .vm-shots.ps1, popover moved to 1720,150). Output: packaging/msix/store-art/.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "packaging/msix/store-art"
SHOTS = ROOT / "target-msix/shots"
ICON = Image.open(ROOT / "app-icon.png").convert("RGBA")
FONT = "/System/Library/Fonts/Avenir Next.ttc"
# Popover inside the 3024x1796 captures (380x560 at 200% scaling, moved to 1720,150 by the script).
POPOVER_BOX = (1732, 151, 2491, 1270)
LOW, HIGH = (8, 72, 230), (6, 196, 220)  # logo gradient ends: deep blue -> cyan


def font(size: int, weight: str = "Bold") -> ImageFont.FreeTypeFont:
    for i in range(16):
        try:
            f = ImageFont.truetype(FONT, size, index=i)
        except OSError:
            break
        if f.getname()[1] == weight:
            return f
    return ImageFont.truetype(FONT, size)


def gradient(w: int, h: int) -> Image.Image:
    """Diagonal blue -> cyan, bottom-left to top-right, like the logo tile."""
    small = Image.new("RGB", (64, 64))
    px = small.load()
    for y in range(64):
        for x in range(64):
            t = (x / 63 + (63 - y) / 63) / 2
            px[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(LOW, HIGH))
    return small.resize((w, h), Image.BICUBIC).convert("RGBA")


def popover(name: str, width: int) -> Image.Image:
    shot = Image.open(SHOTS / f"{name}.png").convert("RGBA").crop(POPOVER_BOX)
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, *shot.size), radius=18, fill=255)
    shot.putalpha(mask)
    return shot.resize((width, round(shot.height * width / shot.width)), Image.LANCZOS)


def paste_card(canvas: Image.Image, card: Image.Image, x: int, y: int, shadow: int) -> None:
    pad = shadow * 3
    sh = Image.new("RGBA", (card.width + pad * 2, card.height + pad * 2), (0, 0, 0, 0))
    ImageDraw.Draw(sh).rounded_rectangle(
        (pad, pad + shadow // 2, pad + card.width, pad + card.height + shadow // 2), radius=24, fill=(0, 20, 60, 120)
    )
    sh = sh.filter(ImageFilter.GaussianBlur(shadow))
    canvas.alpha_composite(sh, (x - pad, y - pad))
    canvas.alpha_composite(card, (x, y))


def icon(size: int) -> Image.Image:
    return ICON.resize((size, size), Image.LANCZOS)


def centered_text(draw: ImageDraw.ImageDraw, w: int, y: int, text: str, f, fill) -> None:
    x0, _, x1, _ = draw.textbbox((0, 0), text, font=f)
    draw.text(((w - (x1 - x0)) // 2 - x0, y), text, font=f, fill=fill)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)

    # Store display images (tile icons): the logo itself.
    for size in (300, 150, 71):
        icon(size).save(OUT / f"tile-{size}x{size}.png")

    # 1:1 Box art 2160x2160: logo + product name.
    box = gradient(2160, 2160)
    glow = Image.new("RGBA", box.size, (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((380, 260, 1780, 1660), fill=(255, 255, 255, 40))
    box.alpha_composite(glow.filter(ImageFilter.GaussianBlur(160)))
    box.alpha_composite(icon(1000), (580, 430))
    centered_text(ImageDraw.Draw(box), 2160, 1560, "Koryx", font(250), (255, 255, 255, 255))
    box.convert("RGB").save(OUT / "box-art-2160x2160.png")

    # 9:16 Poster art 1440x2160: logo, name, tagline, real popover.
    poster = gradient(1440, 2160)
    d = ImageDraw.Draw(poster)
    poster.alpha_composite(icon(300), (570, 170))
    centered_text(d, 1440, 500, "Koryx", font(150), (255, 255, 255, 255))
    centered_text(d, 1440, 700, "Your Windows toolkit,", font(64, "Medium"), (255, 255, 255, 225))
    centered_text(d, 1440, 785, "one click away in the tray", font(64, "Medium"), (255, 255, 255, 225))
    paste_card(poster, popover("01-clipboard", 900), 270, 960, 40)
    poster.convert("RGB").save(OUT / "poster-art-1440x2160.png")

    # 16:9 Super hero art 3840x2160: no text (Microsoft overlays the title), three real popovers.
    hero = gradient(3840, 2160)
    glow = Image.new("RGBA", hero.size, (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((1100, 200, 3500, 2000), fill=(255, 255, 255, 36))
    hero.alpha_composite(glow.filter(ImageFilter.GaussianBlur(220)))
    side, mid = 900, 1060
    left, center, right = popover("03-tools", side), popover("01-clipboard", mid), popover("04-stats", side)
    cx = 2300  # group sits right of centre; the Store puts the title bottom-left
    paste_card(hero, left, cx - mid // 2 - side + 120, 430, 50)
    paste_card(hero, right, cx + mid // 2 - 120, 430, 50)
    paste_card(hero, center, cx - mid // 2, 280, 60)
    hero.convert("RGB").save(OUT / "super-hero-art-3840x2160.png")

    for p in sorted(OUT.iterdir()):
        print(p.name, Image.open(p).size)


if __name__ == "__main__":
    main()
