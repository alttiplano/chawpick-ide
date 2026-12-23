"""Rebuild the transparent Get Started icon sheet with PyGObject, librsvg and Pycairo."""

from pathlib import Path
from xml.etree import ElementTree

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

ASSETS = Path(__file__).resolve().parents[2] / "assets"
SOURCE = ASSETS / "icons" / "ai-logos" / "glass"
# Cell order matches onboarding/scene/logos.rs.
LOGOS = (
    "claude-code", "opencode", "antigravity-cli", "codex",
    "github-copilot", "cursor", "grok", "kiro",
    "deepseek", "kilocode", "qwen", "kimi",
)
CELL = 256
sheet = cairo.ImageSurface(cairo.FORMAT_ARGB32, 4 * CELL, 4 * CELL)
ctx = cairo.Context(sheet)

for index, name in enumerate(LOGOS):
    icon = cairo.ImageSurface.create_from_png(str(SOURCE / f"{name}.png"))
    if (icon.get_width(), icon.get_height()) != (CELL, CELL):
        raise ValueError(f"Expected a {CELL}px square for {name}")
    ctx.save()
    ctx.translate(index % 4 * CELL, index // 4 * CELL)
    ctx.set_source_surface(icon)
    ctx.paint()
    ctx.restore()

# The central mark occupies the third cell of the last row.
logo = ElementTree.parse(ASSETS / "app-icon" / "app-icon.svg").find(".//*[@id='logo']")
mark = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill="white" fill-rule="evenodd" d="{logo.attrib["d"]}"/></svg>'
box = Rsvg.Rectangle()
box.x = 2 * CELL + 4
box.y = 3 * CELL + 4
box.width = box.height = CELL - 8
Rsvg.Handle.new_from_data(mark.encode()).render_document(ctx, box)
sheet.write_to_png(str(ASSETS / "images" / "get-started" / "models.png"))
