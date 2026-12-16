"""Rebuild the transparent Get Started icon sheet with PyGObject, librsvg and Pycairo."""

from pathlib import Path
from xml.etree import ElementTree

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

ASSETS = Path(__file__).resolve().parents[1] / "assets"
# Cell order matches bg_onboarding/models.rs. White masks take the theme's text color.
LOGOS = (
    "claude-code", "opencode", "antigravity-cli", "codex",
    "github-copilot", "cursor", "grok", "kiro",
    "deepseek", "mistral", "qwen", "kimi", "kilocode",
)
MONO = {"opencode", "github-copilot", "cursor", "grok", "kimi", "kilocode"}
CELL = 64
sheet = cairo.ImageSurface(cairo.FORMAT_ARGB32, 4 * CELL, 4 * CELL)
ctx = cairo.Context(sheet)
box = Rsvg.Rectangle()
box.x = box.y = 1
box.width = box.height = CELL - 2

for index, name in enumerate(LOGOS):
    ctx.save()
    ctx.translate(index % 4 * CELL, index // 4 * CELL)
    svg = Rsvg.Handle.new_from_file(str(ASSETS / "icons" / "ai-model-logos" / f"{name}.svg"))
    svg.render_document(ctx, box)
    if name in MONO:
        ctx.set_operator(cairo.OPERATOR_IN)
        ctx.set_source_rgb(1, 1, 1)
        ctx.rectangle(0, 0, CELL, CELL)
        ctx.clip()
        ctx.paint()
    ctx.restore()

# The central mark occupies the third cell of the last row.
logo = ElementTree.parse(ASSETS / "app-icon" / "app-icon.svg").find(".//*[@id='logo']")
mark = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill="white" fill-rule="evenodd" d="{logo.attrib["d"]}"/></svg>'
box.x = 2 * CELL
box.y = 3 * CELL
Rsvg.Handle.new_from_data(mark.encode()).render_document(ctx, box)
sheet.write_to_png(str(ASSETS / "images" / "get-started" / "models.png"))
