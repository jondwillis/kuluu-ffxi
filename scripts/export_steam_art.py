#!/usr/bin/env python3
"""Cut the Steam library artwork in kuluu/assets/branding/steam from the committed branding art. Needs Pillow."""

from pathlib import Path

from PIL import Image

BRANDING = Path(__file__).resolve().parents[1] / "kuluu/assets/branding"
OUT = BRANDING / "steam"
WORDMARK_BOX = (590, 165, 1210, 375)
# Channel range over which the cream lettering fades into the dark green behind it.
DARK, LIGHT = 70, 215


def wordmark(preview):
    """The Kuluu lettering of the GitHub preview, with its background made transparent."""
    crop = preview.crop(WORDMARK_BOX)
    alpha = crop.getchannel("R").point(lambda v: max(0, min(255, round((v - DARK) * 255 / (LIGHT - DARK)))))
    solid = Image.new("RGB", crop.size, (246, 230, 200))
    lettering = Image.merge("RGBA", (*solid.split(), alpha))
    return lettering.crop(alpha.point(lambda v: 255 if v > 40 else 0).getbbox())


def fit_width(image, width):
    return image.resize((width, round(image.height * width / image.width)), Image.LANCZOS)


def main():
    preview = Image.open(BRANDING / "social/github-preview.png").convert("RGB")
    scene = Image.open(BRANDING / "social/discord-invite-splash.png").convert("RGB")
    letters = wordmark(preview)
    OUT.mkdir(exist_ok=True)

    scene.crop((0, 270, 1920, 890)).save(OUT / "hero.png", optimize=True)
    preview.crop((0, 21, 1280, 619)).resize((920, 430), Image.LANCZOS).save(OUT / "wide.png", optimize=True)

    portrait = scene.crop((1200, 0, 1920, 1080)).resize((600, 900), Image.LANCZOS).convert("RGBA")
    title = fit_width(letters, 440)
    portrait.alpha_composite(title, ((600 - title.width) // 2, 235))
    portrait.convert("RGB").save(OUT / "portrait.png", optimize=True)

    # The hero shows the lantern already, so the logo over it is the lettering alone.
    letters.save(OUT / "logo.png", optimize=True)


if __name__ == "__main__":
    main()
