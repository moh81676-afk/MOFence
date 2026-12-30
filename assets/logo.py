"""Regenerate the in-app 48px logo from the official MO Fence Windows icon.

Run from any working directory with Pillow installed:
    python assets/logo.py
"""
from pathlib import Path
from PIL import Image

ASSETS = Path(__file__).resolve().parent
SOURCE = ASSETS / "mofence.ico"
DESTINATION = ASSETS / "logo48.png"

icon = Image.open(SOURCE)
largest_size = max(icon.ico.sizes(), key=lambda size: size[0] * size[1])
official_mark = icon.ico.getimage(largest_size).convert("RGBA")
official_mark.resize((48, 48), Image.Resampling.LANCZOS).save(
    DESTINATION, format="PNG", optimize=True
)
print(f"Updated {DESTINATION} from {SOURCE}")
