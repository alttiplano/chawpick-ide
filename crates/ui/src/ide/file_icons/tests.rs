use super::{cache, catalog, resolver::Kind};
use crate::test_support::contrast;
use app_design::theme::Palette;
use eframe::egui::{Color32, Context, Theme};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

fn id(key: &str) -> usize {
    catalog::IDS.iter().find(|(name, _)| *name == key).unwrap().1
}

#[test]
fn names_paths_and_compound_extensions_take_priority() {
    for (name, expected) in [
        ("Cargo.toml", "cargo-toml"),
        ("main.rs", "rust"),
        ("icon.svg", "icon-png"),
        ("MAIN.RS", "rust"),
        ("api.service.dart", "service-file"),
        ("LICENSE", "license"),
        ("license", "certificate"),
        ("License", "file"),
        ("License.txt", "file"),
        ("项目.unknown-extension", "file"),
    ] {
        assert_eq!(
            Kind::File.resolve(name, None, None, Theme::Dark),
            id(expected),
            "{name}"
        );
    }
    assert_eq!(
        Kind::File.resolve("FUNDING.yml", Some(".github/FUNDING.yml"), Some("rust"), Theme::Dark),
        id("github-sponsors")
    );
    assert_eq!(
        Kind::File.resolve("unknown", None, Some("rust"), Theme::Dark),
        id("rust")
    );
    assert_eq!(
        Kind::File.resolve("main.svg", None, None, Theme::Light),
        id("svg-light")
    );
    assert_eq!(Kind::File.resolve("main.rs", None, None, Theme::Light), id("rust"));
    assert_eq!(
        Kind::Folder(true).resolve("jinja", None, None, Theme::Light),
        id("folder-jinja-open-light")
    );
}

#[test]
fn file_extensions_work_without_language_detection() {
    for (name, dark, light) in [
        ("app.js", "js", "javascript-light"),
        ("lib.cjs", "javascript", "javascript-light"),
        ("lib.mjs", "javascript", "javascript-light"),
        ("lib.esx", "javascript", "javascript-light"),
        ("index.ts", "typescript", "typescript-light"),
        ("lib.cts", "typescript", "typescript-light"),
        ("lib.mts", "typescript", "typescript-light"),
        ("lib.ets", "typescript", "typescript-light"),
        ("index.php", "php", "php"),
        ("index.HTML", "html", "html"),
        ("config.yaml", "yaml", "yaml"),
        ("config.yml", "yaml", "yaml"),
        ("changes.diff", "diff", "diff"),
        ("main.ts", "main-ts", "main-ts"),
        ("api.d.ts", "typescript-def", "typescript-def"),
        ("api.test.cjs", "test-js", "test-js"),
        ("view.blade.php", "laravel", "laravel"),
        ("docker-compose.yml", "docker", "docker"),
        ("api.openapi.yaml", "openapi", "openapi-light"),
        (".ncurc.json", "dependencies-update", "dependencies-update"),
        (".ncurc.yml", "dependencies-update", "dependencies-update"),
        (".ncurc.js", "dependencies-update", "dependencies-update"),
    ] {
        for (theme, expected) in [(Theme::Dark, dark), (Theme::Light, light)] {
            assert_eq!(
                Kind::File.resolve(name, None, None, theme),
                id(expected),
                "{name} {theme:?}"
            );
        }
    }
}

#[test]
fn named_files_and_cursor_folders_keep_their_theme_variants() {
    for (name, dark, light) in [
        ("AGENTS.md", "agents", "agents-black"),
        ("agents.md", "agents", "agents-black"),
        (".nvmrc", "nodejs", "nodejs"),
        ("package.json", "nodejs-file", "nodejs-file"),
        ("data.json", "json", "json"),
        ("qwik.config.ts", "qwik", "qwik"),
        ("rsbuild.config.mjs", "rstack", "rstack"),
        ("rspack.config.js", "rstack", "rstack"),
        (".cursorrules", "cursor", "cursor-light"),
        (".shellcheckrc", "shellcheck", "shellcheck-light"),
        ("warp.toml", "warp", "warp-light"),
        ("main.tofu", "opentofu", "opentofu-light"),
        ("game.verse", "verse", "verse-light"),
    ] {
        for (theme, expected) in [(Theme::Dark, dark), (Theme::Light, light)] {
            assert_eq!(Kind::File.resolve(name, None, None, theme), id(expected), "{name}");
        }
    }
    for name in ["cursor", ".cursor", "_cursor", "__cursor__"] {
        for (open, base) in [(false, "folder-cursor"), (true, "folder-cursor-open")] {
            let folder = Kind::Folder(open);
            assert_eq!(folder.resolve(name, None, None, Theme::Dark), id(base));
            assert_eq!(
                folder.resolve(name, None, None, Theme::Light),
                id(&format!("{base}-light"))
            );
        }
    }
}

#[test]
fn every_named_folder_has_distinct_closed_and_open_icons() {
    assert_eq!(catalog::FOLDERS.len(), catalog::EXPANDED.len());
    for (closed, open) in catalog::FOLDERS.iter().zip(catalog::EXPANDED) {
        assert_eq!(closed.1, open.1);
        for variant in 0..2 {
            assert_ne!(closed.2[variant], open.2[variant], "{}", closed.1);
        }
    }
    for name in ["bloc", ".bloc", "_bloc", "__bloc__"] {
        for theme in [Theme::Dark, Theme::Light] {
            assert_eq!(Kind::Folder(false).resolve(name, None, None, theme), id("folder-bloc"));
            assert_eq!(
                Kind::Folder(true).resolve(name, None, None, theme),
                id("bloc-folder-open")
            );
        }
    }
}

#[test]
fn roots_and_directories_follow_expansion() {
    for open in [false, true] {
        let suffix = if open { "-open" } else { "" };
        assert_eq!(
            Kind::Root(open).resolve("src", None, None, Theme::Dark),
            id(&format!("folder-root{suffix}"))
        );
        for (name, path, expected) in [
            ("src", None, "folder-src"),
            ("crates", None, "folder-crates"),
            ("ui", None, "folder-ui"),
            ("workflows", Some(".github/workflows"), "folder-gh-workflows"),
            ("workflows", Some("other/workflows"), "folder"),
            ("other-synthetic-directory", None, "folder"),
        ] {
            assert_eq!(
                Kind::Folder(open).resolve(name, path, None, Theme::Dark),
                id(&format!("{expected}{suffix}")),
                "{name}"
            );
        }
    }
}

#[test]
fn aliases_share_the_same_svg() {
    for (alias, original) in [
        ("mobx2-file", "mobx-file"),
        ("sty", "latex-package"),
        ("ltx", "latex"),
        ("dtx", "doctex"),
        ("angular-resolver", "angular-guard"),
    ] {
        assert_eq!(id(alias), id(original), "{alias}");
    }
}

#[test]
fn svg_files_match_the_manifest_without_duplicate_artwork() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/filesystem");
    let mut paths = BTreeSet::new();
    for dir in ["files", "folders"] {
        for entry in root.join(dir).read_dir().unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
                paths.insert(path.strip_prefix(&root).unwrap().to_owned());
            }
        }
    }
    let mut artwork = HashMap::new();
    for (&name, &svg) in catalog::PATHS.iter().zip(catalog::SVG) {
        assert!(paths.remove(Path::new(name)), "Missing SVG: {name}");
        if let Some(other) = artwork.insert(svg, name) {
            panic!("Duplicate SVGs: {other} and {name}. Use a shared manifest path.");
        }
    }
    assert!(paths.is_empty(), "Unlisted SVGs: {paths:?}");
}

fn active_icons(theme: Theme) -> BTreeSet<usize> {
    let mut icons = BTreeSet::from([
        catalog::FILE,
        catalog::FOLDER,
        catalog::OPEN,
        catalog::ROOT,
        catalog::ROOT_OPEN,
    ]);
    let variant = usize::from(theme == Theme::Light);
    for table in [
        catalog::FILES,
        catalog::EXTENSIONS,
        catalog::LANGUAGES,
        catalog::FOLDERS,
        catalog::EXPANDED,
        catalog::ROOTS,
        catalog::ROOTS_EXPANDED,
    ] {
        icons.extend(table.iter().map(|entry| usize::from(entry.2[variant])));
    }
    icons
}

#[test]
fn every_svg_has_an_association_or_is_a_fallback() {
    let mut used = active_icons(Theme::Dark);
    used.extend(active_icons(Theme::Light));
    for (index, name) in catalog::PATHS.iter().enumerate() {
        assert!(used.contains(&index), "Unused SVG: {name}");
    }
}

#[test]
fn svg_and_supabase_keep_their_source_colors() {
    for (file, theme, color) in [
        ("main.svg", Theme::Dark, Color32::from_rgb(255, 235, 59)),
        ("main.svg", Theme::Light, Color32::from_rgb(191, 54, 12)),
        ("supabase.ts", Theme::Dark, Color32::from_rgb(46, 204, 113)),
        ("supabase.js", Theme::Light, Color32::from_rgb(46, 204, 113)),
    ] {
        let svg = catalog::SVG[Kind::File.resolve(file, None, None, theme)];
        let image = cache::rasterize(svg, 16).unwrap();
        assert!(image.pixels().contains(&color), "{file} {theme:?}");
    }
}

#[test]
fn nested_svg_and_png_layers_render_at_each_scale() {
    for pixels in [16, 24, 32] {
        let render = |key| cache::render(catalog::SVG[id(key)], pixels, Theme::Dark).unwrap();
        let closed = render("folder-shortcuts");
        let open = render("folder-shortcuts-open");
        assert_ne!(open.pixels(), closed.pixels());
        for image in [open, closed, render("css")] {
            assert_eq!(image.resolution(), [pixels as usize; 2]);
            let opaque = image.pixels().iter().filter(|p| p.a() > 100).count();
            assert!(opaque > image.pixels().len() / 8);
            assert!(image.pixels().iter().any(|p| p.a() == 0));
        }
    }
    assert!(cache::render("<svg/>", 16, Theme::Dark).is_none());
    assert!(cache::render("invalid", 16, Theme::Dark).is_none());
}

#[test]
fn active_icons_render_with_contrast_and_preserve_alpha_at_each_scale() {
    for theme in [Theme::Dark, Theme::Light] {
        let background = Palette::for_theme(theme).background;
        for index in active_icons(theme) {
            let key = catalog::PATHS[index];
            for pixels in [16, 24, 32] {
                let image = cache::render(catalog::SVG[index], pixels, theme)
                    .unwrap_or_else(|| panic!("Failed to render {key} at {pixels}px"));
                let original = cache::rasterize(catalog::SVG[index], pixels).unwrap();
                let mut solid = 0;
                let mut visible = 0;
                for (&before, &after) in original.pixels().iter().zip(image.pixels()) {
                    assert_eq!(before.a(), after.a(), "{key} {theme:?} {pixels}px");
                    if after.a() >= 128 {
                        solid += 1;
                        if contrast(background, background.blend(after)) >= 3.0 {
                            visible += 1;
                        }
                    }
                }
                assert!(visible > 0 && visible * 8 >= solid, "{key} {theme:?} {pixels}px");
            }
        }
    }
}

#[test]
fn readable_icons_keep_their_original_colors() {
    for theme in [Theme::Dark, Theme::Light] {
        for name in ["AGENTS.md", "package.json", "main.svg"] {
            let svg = catalog::SVG[Kind::File.resolve(name, None, None, theme)];
            let original = cache::rasterize(svg, 16).unwrap();
            let rendered = cache::render(svg, 16, theme).unwrap();
            assert_eq!(original.pixels(), rendered.pixels(), "{name} {theme:?}");
        }
    }
}

#[test]
fn textures_are_shared_and_old_scales_and_themes_are_released() {
    let ctx = Context::default();
    ctx.set_theme(Theme::Dark);
    let mut cache = cache::Cache::default();
    let icon = id("rust");
    cache.begin(&ctx, 16);
    let first = cache.texture(&ctx, icon).unwrap();
    cache.begin(&ctx, 16);
    assert_eq!(cache.texture(&ctx, icon), Some(first));
    cache.begin(&ctx, 32);
    assert!(ctx.tex_manager().read().meta(first).is_none());
    let large = cache.texture(&ctx, icon).unwrap();
    assert_eq!(ctx.tex_manager().read().meta(large).unwrap().resolution, [32; 2]);
    ctx.set_theme(Theme::Light);
    cache.begin(&ctx, 32);
    assert!(ctx.tex_manager().read().meta(large).is_none());
}

#[test]
fn large_icons_finish_in_the_background_and_survive_a_scale_change() {
    let ctx = Context::default();
    let mut cache = cache::Cache::default();
    let icon = id("folder-shortcuts");
    cache.begin(&ctx, 16);
    assert_eq!(cache.texture(&ctx, icon), None);
    cache.begin(&ctx, 24);
    assert_eq!(cache.texture(&ctx, icon), None);
    let start = Instant::now();
    loop {
        cache.begin(&ctx, 24);
        if let Some(texture) = cache.texture(&ctx, icon) {
            assert_eq!(ctx.tex_manager().read().meta(texture).unwrap().resolution, [24; 2]);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn tree_and_editor_share_path_associations_and_textures() {
    let ctx = Context::default();
    let mut icons = super::Icons::default();
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_theme(theme);
        icons.0.begin(&ctx, 16);
        for (relative, expected) in [
            ("src/main.rs", "rust"),
            ("未知.zzzz", "file"),
            (".github/FUNDING.yml", "github-sponsors"),
        ] {
            let path = Path::new(relative);
            let name = path.file_name().unwrap();
            let row = super::resolve(
                Kind::File,
                name,
                (path.components().count() == 2).then_some(path),
                theme,
            );
            let tab = super::resolve(Kind::File, name, Some(path), theme);
            assert_eq!(row, id(expected));
            assert_eq!(tab, row);
            let texture = icons.0.texture(&ctx, row).unwrap();
            assert_eq!(icons.0.texture(&ctx, tab), Some(texture));
        }
    }
}
