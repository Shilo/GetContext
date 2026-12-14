# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==13.0.0", "resvg-py==0.5.0"]
# ///
"""Rebuild the GetContext brand with uv run scripts/brand.py."""

from io import BytesIO
from pathlib import Path
from struct import pack

from PIL import Image
from resvg_py import svg_to_bytes

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "public"
BRAND = PUBLIC / "brand"
WINDOWS = ROOT / "src-tauri" / "icons"
PAPER = "#1B1B24"


def read(name):
    return (BRAND / f"{name}.svg").read_text(encoding="utf-8").strip()


def write(name, svg):
    (BRAND / f"{name}.svg").write_text(svg + "\n", encoding="utf-8", newline="\n")


def render(svg, width):
    data = svg_to_bytes(svg_string=svg, width=width)
    return Image.open(BytesIO(data)).convert("RGBA")


def composite(art, size, background):
    canvas = Image.new("RGB", size, background)
    x, y = ((a - b) // 2 for a, b in zip(size, art.size))
    canvas.paste(art, (x, y), art)
    return canvas


def ico(sizes):
    # Encode every frame directly so the 16 px drawing survives ICO assembly.
    entries = bytearray(pack("<HHH", 0, 1, len(sizes)))
    images = bytearray()
    for size in sizes:
        frame = BytesIO()
        render(read("favicon" if size == 16 else "symbol"), size).save(frame, "PNG", optimize=True)
        data = frame.getvalue()
        offset = 6 + 16 * len(sizes) + len(images)
        entries.extend(pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset))
        images.extend(data)
    return entries + images


# The outlined G starts at zero. The right parenthesis ends at x = 886.715.
# Fit the outlined comment by its ink bounds, independent of installed fonts.
inline = read("inline")
comment = read("comment").replace("<svg ", '<svg x="0" y="174" width="886.715" height="40" ', 1)
stacked = inline.replace("896 164", "896 226").replace("</svg>", comment + "</svg>")
write("stacked", stacked)
for name, art in [("inline", inline), ("stacked", stacked)]:
    write(name + "-light", art.replace("#F1F0FA", "#222233").replace("#B7B7CC", "#5B5D74"))

symbol = read("symbol")
tile = symbol.replace("<path ", f'<rect width="256" height="256" fill="{PAPER}"/><g transform="translate(36 36) scale(.71875)"><path ', 1)
tile = tile.replace("</svg>", "</g></svg>")
write("icon", tile)
render(tile, 1024).convert("RGB").save(BRAND / "icon.png", optimize=True)
for size in (16, 32, 48):
    render(read("favicon") if size == 16 else symbol, size).save(BRAND / f"favicon-{size}.png", optimize=True)
(BRAND / "favicon.ico").write_bytes(ico([16, 32, 48]))
app = ico([16, 20, 24, 28, 30, 32, 36, 40, 44, 48, 60, 64, 72, 80, 96, 128, 256])
(BRAND / "app.ico").write_bytes(app)
(WINDOWS / "icon.ico").write_bytes(app)
render(symbol, 256).save(BRAND / "app.png", optimize=True)
(WINDOWS / "icon.png").write_bytes((BRAND / "app.png").read_bytes())
# macOS draws app icons as tiles on Apple's grid: an 824 px rounded square on a
# transparent 1024 px canvas, so the Dock lines it up with other apps.
mac = symbol.replace("<path ", f'<rect x="25" y="25" width="206" height="206" rx="46.35" fill="{PAPER}"/><g transform="translate(54 54) scale(.578125)"><path ', 1)
mac = mac.replace("</svg>", "</g></svg>")
render(mac, 1024).save(WINDOWS / "icon.icns", format="ICNS")
composite(render(symbol, 104), (164, 314), PAPER).save(WINDOWS / "sidebar.bmp")
composite(render(read("inline-light"), 122), (150, 57), "white").save(WINDOWS / "header.bmp")

preview = PUBLIC / "og.png"
composite(render(stacked, 1024), (1280, 640), PAPER).save(preview, optimize=True)
if preview.stat().st_size >= 1_000_000:
    raise ValueError("Social preview exceeds the upload budget")
