use eframe::egui;
use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum FileDrop {
    Path(PathBuf),
    InvalidSelection,
    TransferFailed,
}

/// Supplements egui's file events on backends where winit does not deliver them.
#[derive(Default)]
pub struct FileDrops {
    #[cfg(target_os = "linux")]
    wayland: Option<(usize, smithay_clipboard::UriDrops)>,
}

impl FileDrops {
    /// Report support even while a modal temporarily disables the drop target.
    pub fn update(&mut self, frame: &eframe::Frame, ctx: &egui::Context, active: bool) -> bool {
        let handle = frame.window_handle().ok().map(|window| window.as_raw());
        #[cfg(target_os = "linux")]
        {
            let surface = match handle {
                Some(RawWindowHandle::Wayland(window)) => Some(window.surface.as_ptr() as usize),
                _ => None,
            };
            // Unsubscribe before replacing a surface or leaving the welcome screen.
            // A transfer finishing later can only publish to the old receiver.
            if !active || self.wayland.as_ref().map(|(id, _)| *id) != surface {
                self.wayland = None;
            }
            if let Some(id) = surface {
                if active && self.wayland.is_none() {
                    let ctx = ctx.clone();
                    self.wayland = smithay_clipboard::UriDrops::attach(frame, move || ctx.request_repaint())
                        .map(|drops| (id, drops));
                }
                return !active || self.wayland.is_some();
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (ctx, active);
        handle.is_some_and(winit_delivers_files)
    }

    /// True while the supplemental backend has an active URI offer.
    pub fn hovering(&self) -> bool {
        #[cfg(target_os = "linux")]
        if let Some((_, drops)) = &self.wayland {
            return drops.hovering();
        }
        false
    }

    /// Take a completed transfer once. Other backends use egui's raw input.
    pub fn take(&self) -> Option<FileDrop> {
        #[cfg(target_os = "linux")]
        if let Some((_, drops)) = &self.wayland {
            return drops.take().map(decode_drop);
        }
        None
    }
}

fn winit_delivers_files(handle: RawWindowHandle) -> bool {
    use RawWindowHandle::*;
    matches!(handle, Xlib(_) | Xcb(_) | Win32(_) | AppKit(_))
}

#[cfg(target_os = "linux")]
fn decode_drop(data: std::io::Result<String>) -> FileDrop {
    let Ok(data) = data else {
        return FileDrop::TransferFailed;
    };
    // Bound work on the UI thread, even for very large multi-item transfers.
    if data.len() > 64 * 1024 {
        return FileDrop::InvalidSelection;
    }
    let mut entries = data.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let Some(uri) = entries.next() else {
        return FileDrop::InvalidSelection;
    };
    if entries.next().is_some() {
        return FileDrop::InvalidSelection;
    }
    local_path(uri).map_or(FileDrop::InvalidSelection, FileDrop::Path)
}

#[cfg(target_os = "linux")]
fn local_path(uri: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    // Browser URL parsing can invent a root for an empty authority or rewrite
    // backslashes and dot segments. Only decode explicit local absolute paths.
    let (scheme, rest) = uri.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    let path = if let Some(authority) = rest.strip_prefix("//") {
        let (host, path) = authority.split_at(authority.find('/')?);
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return None;
        }
        path
    } else {
        rest
    };
    if !path.starts_with('/') || path.contains(['?', '#']) || path.chars().any(char::is_control) {
        return None;
    }
    for escape in path.split('%').skip(1) {
        let hex = escape.get(..2)?;
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) || hex.eq_ignore_ascii_case("2f") {
            return None;
        }
    }
    let bytes: Vec<_> = percent_encoding::percent_decode_str(path).collect();
    if bytes.contains(&0) || bytes.split(|&b| b == b'/').any(|part| part == b"..") {
        return None;
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::wgpu::rwh::{WaylandWindowHandle, XlibWindowHandle};

    #[test]
    fn only_wayland_needs_a_supplemental_receiver_on_linux() {
        assert!(winit_delivers_files(RawWindowHandle::Xlib(XlibWindowHandle::new(1))));
        let wayland = WaylandWindowHandle::new(std::ptr::NonNull::from(&()).cast());
        assert!(!winit_delivers_files(RawWindowHandle::Wayland(wayland)));
        let mut drops = FileDrops::default();
        assert!(!drops.update(&eframe::Frame::_new_kittest(), &egui::Context::default(), true));
        assert_eq!(drops.take(), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn local_uri_lists_preserve_native_paths_without_accessing_disk() {
        use std::os::unix::ffi::OsStrExt;
        let data = "# source\r\n\r\nfile:///tmp/Mi%20proyecto%23%25/%E5%9B%BE\r\n";
        assert_eq!(
            decode_drop(Ok(data.into())),
            FileDrop::Path("/tmp/Mi proyecto#%/图".into())
        );
        let path = std::ffi::OsStr::from_bytes(b"/tmp/\xff");
        assert_eq!(
            decode_drop(Ok("file://localhost/tmp/%FF".into())),
            FileDrop::Path(path.into())
        );
        assert_eq!(local_path("file:/tmp/a%5Cb%20"), Some("/tmp/a\\b ".into()));
        assert_eq!(local_path("file:///"), Some("/".into()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reject_whole_invalid_or_multiple_drops_and_distinguish_transfer_errors() {
        for data in [
            "",
            "# comment\n",
            "file://",
            "file://localhost",
            "file:relative",
            "file://remote/tmp/test",
            "https://example.com",
            "file:///tmp/a\nfile:///tmp/b",
            "file:///tmp/a\r\nsmb://remote/b",
            "file:///tmp/%00",
            "file:///tmp/%",
            "file:///tmp/%GG",
            "file:///tmp/%2e%2e",
            "file:///tmp/a%2Fb",
            "file:///tmp/a?x",
            "file:///tmp/a#b",
            "file:///tmp/a\tb",
        ] {
            assert_eq!(decode_drop(Ok(data.into())), FileDrop::InvalidSelection);
        }
        assert_eq!(decode_drop(Ok("a".repeat(65537))), FileDrop::InvalidSelection);
        assert_eq!(
            decode_drop(Err(std::io::ErrorKind::TimedOut.into())),
            FileDrop::TransferFailed
        );
    }
}
