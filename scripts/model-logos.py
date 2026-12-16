"""Rebuild the Get Started texture with PyGObject, librsvg and Pycairo."""

from math import pi
from pathlib import Path

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

ASSETS = Path(__file__).resolve().parents[1] / "assets"
# Cells correspond to the placements in get_started.rs, in reading order.
LOGOS = (
    "claude-code", "opencode", "antigravity-cli", "codex",
    "github-copilot", "cursor", "grok", "kiro",
    "deepseek", "mistral", "qwen", "kimi", "kilocode",
)
CELL = 160
sheet = cairo.ImageSurface(cairo.FORMAT_ARGB32, 4 * CELL, 4 * CELL)
ctx = cairo.Context(sheet)


def tile(radius, offset):
    ctx.new_path()
    for i, (x, y) in enumerate(((118, 42), (118, 118), (42, 118), (42, 42))):
        ctx.arc(x, y + offset, radius, (i - 1) * pi / 2, i * pi / 2)
    ctx.close_path()
    ctx.fill()


for index, name in enumerate(LOGOS):
    ctx.save()
    ctx.translate(index % 4 * CELL, index // 4 * CELL)
    ctx.set_source_rgba(0.04, 0.04, 0.18, 0.024)
    for spread in range(-5, 13):
        tile(22 + spread, 7)
    ctx.set_source_rgb(1, 1, 1)
    tile(22, 0)
    svg = Rsvg.Handle.new_from_file(str(ASSETS / "icons" / "ai-model-logos" / f"{name}.svg"))
    box = Rsvg.Rectangle()
    box.x = box.y = 43
    box.width = box.height = 74
    svg.render_document(ctx, box)
    ctx.restore()

sheet.write_to_png(str(ASSETS / "images" / "get-started" / "models.png"))
