"""Turn the photos and sounds in assets/ into the small files in crates/game/assets.

    python tools/prepare_assets.py

Only needed when a photo or sound changes: the results are kept in the repo. Needs pygame
(pip install pygame) and ffmpeg. The originals are megapixel photos (28 MB) that the game only
ever draws a few dozen pixels big, and everything here ends up inside the executable / .wasm.
"""
import os
import subprocess

os.environ.setdefault("SDL_VIDEODRIVER", "dummy")
import pygame as pg

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates", "game", "assets")
MAX_SIDE = 512
IMAGES = [
    "boss/verity.png", "boss/verity_attack.webp",
    "enemies/Kieran.png", "enemies/Tyler_1.png", "enemies/Tyler_2.png", "enemies/Tyler_3.png",
    "other/al gore.png", "other/apple.gif", "other/logo.png",
    "weapons/AssaultRifle.png", "weapons/Shotgun.webp", "weapons/flash.png", "weapons/grapple_arm.png",
    "weapons/grapple_hand_closed.png", "weapons/grapple_hand_open.png", "weapons/grenade.png", "weapons/pistol.png",
]
SOUNDS = ["weapons/Reload.opus"] + [f"weapons/punch{i}.mp3" for i in range(1, 7)]


def target(name, ext):
    """boss/verity_attack.webp -> <OUT>/verity_attack.png"""
    base = os.path.splitext(os.path.basename(name))[0].lower().replace(" ", "_")
    return os.path.join(OUT, base + ext)


def shrink(src, dst):
    img = pg.image.load(src)
    w, h = img.get_size()
    rgba = pg.Surface((w, h), pg.SRCALPHA, 32)  # also turns paletted images into plain RGBA
    rgba.blit(img, (0, 0))
    k = MAX_SIDE / max(w, h)
    if k < 1:
        rgba = pg.transform.smoothscale(rgba, (max(1, round(w * k)), max(1, round(h * k))))
    pg.image.save(rgba, dst)


def main():
    assets = os.path.join(ROOT, "assets")
    os.makedirs(OUT, exist_ok=True)
    for name in IMAGES:
        shrink(os.path.join(assets, name), target(name, ".png"))
    for name in SOUNDS:  # 22050 Hz mono, what the game's mixer runs at
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", os.path.join(assets, name), "-vn", "-ac", "1",
                        "-ar", "22050", "-c:a", "pcm_s16le", "-map_metadata", "-1", "-bitexact", target(name, ".wav")],
                       check=True)


if __name__ == "__main__":
    main()
