# Chawpick Icons

Status: proposal for a future IDE tool.

## Goal

Let developers and AI agents browse icon collections, preview individual glyphs and add only the icons their project uses. Start with Chawpick's own title bar as a working example.

## First workflow

1. Open a local WOFF or TTF file and its optional JSON name map, or import an original SVG.
2. Search by name, alias or Unicode value. Preview the outline on light and dark backgrounds at the intended size and display scale.
3. Select icons and give them semantic names. Show the source glyph next to the exported preview so the developer can check orientation and state.
4. Preview the destination paths, changes and license notices. Require confirmation before overwriting existing files.
5. Export editable, monochrome SVGs. Save the selection as a reproducible manifest with source version, code points, names and attribution.

## Reference selection

The [title bar](../icons-title-bar/) uses individual SVGs, including the [Chawpick wordmark](../icons-title-bar/chawpick-txt.svg). This folder contains the [Lynx Test font](lynx-test-icons.woff) and its [name map](lynx-test-icon.json). Verify the artwork because the source names for the filled sidebars are reversed.

| Source glyph | Project asset | Appearance |
| --- | --- | --- |
| Custom | [upload.svg](../icons-title-bar/i-title-bar-left/upload.svg) | Solid arrow above a line |
| Material U+EA08 | [settings.svg](../icons-title-bar/i-title-bar-left/settings.svg) | Gear |
| Test U+EB94 | [menu.svg](../icons-title-bar/i-title-bar-left/menu.svg) | Three horizontal lines |
| Test U+EBF3 | [panel-left-visible.svg](../icons-title-bar/i-title-bar-right/panel-left-visible.svg) | Left filled |
| Test U+EC02 | [panel-left-hidden.svg](../icons-title-bar/i-title-bar-right/panel-left-hidden.svg) | Left outlined |
| Test U+EC01 | [panel-bottom-hidden.svg](../icons-title-bar/i-title-bar-right/panel-bottom-hidden.svg) | Bottom outlined |
| Test U+EBF2 | [panel-bottom-visible.svg](../icons-title-bar/i-title-bar-right/panel-bottom-visible.svg) | Bottom filled |
| Test U+EBF4 | [panel-right-visible.svg](../icons-title-bar/i-title-bar-right/panel-right-visible.svg) | Right filled |
| Test U+EC02, mirrored | [panel-right-hidden.svg](../icons-title-bar/i-title-bar-right/panel-right-hidden.svg) | Right outlined |

Keep the Lynx license with the exports. Document the workflow in `tools/icons/README.md`. Keep source catalogs out of application packages.

## Possible extensions

- Use the same import, preview and export logic for an IDE panel and an agent command. Support a read-only preview that lists proposed file changes.
- Add custom icons and compare stroke weight, padding and alignment with an existing set.
- Generate an optional subset font with stable code points and a name map. Compare TTF for native projects and WOFF for web projects against individual SVGs using real package size, render quality and load time.

## Acceptance checks

Recreate the three panel icons from a saved selection. Verify orientation and transparency at 1×, 1.5× and 2×. Repeating an export should produce identical files. Missing glyphs, unsupported input and naming conflicts should leave existing assets intact.
