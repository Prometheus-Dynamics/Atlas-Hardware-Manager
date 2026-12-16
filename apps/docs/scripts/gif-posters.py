"""Writes the small still the app shows for each walkthrough GIF: media/posters/<name>.webp.

The app does not ship the GIFs (70 MB together); it shows this still until the GIF plays from the online docs, and
keeps it when they cannot be reached. The still is the GIF's last frame, the result the walkthrough ends on, at
480 px wide.

    python3 apps/docs/scripts/gif-posters.py [media-dir]
"""

import sys
from pathlib import Path

from PIL import Image

WIDTH = 480
QUALITY = 72


def main() -> None:
    media = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "public" / "media"
    posters = media / "posters"
    posters.mkdir(exist_ok=True)
    wanted = set()
    for gif in sorted(media.glob("*.gif")):
        with Image.open(gif) as im:
            im.seek(im.n_frames - 1)
            frame = im.convert("RGB")
        height = round(frame.height * WIDTH / frame.width)
        out = posters / f"{gif.stem}.webp"
        frame.resize((WIDTH, height), Image.LANCZOS).save(out, "WEBP", quality=QUALITY, method=6)
        wanted.add(out.name)
        print(f"{out.name} {out.stat().st_size // 1024} KB")
    for stale in posters.glob("*.webp"):
        if stale.name not in wanted:
            stale.unlink()
            print(f"removed {stale.name}")


if __name__ == "__main__":
    main()
