#[cfg(not(target_os = "linux"))]
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
#[cfg(not(target_os = "linux"))]
use std::thread;
#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};

#[cfg(not(target_os = "linux"))]
use eframe::egui;

#[cfg(not(target_os = "linux"))]
use app_design::motion::MotionPreference;

#[cfg(not(target_os = "linux"))]
const FIRST_ANSWER: Duration = Duration::from_millis(100);
#[cfg(not(target_os = "linux"))]
const MAX_PENDING: Duration = Duration::from_secs(2);

// ----------------------------- MARK: Non-Linux startup probe

// eframe follows the system theme directly on macOS and Windows; probe reduced motion once off the UI thread.
#[cfg(not(target_os = "linux"))]
pub struct SystemAppearance {
    answers: Option<Receiver<Option<bool>>>,
    motion: MotionPreference,
    pending_since: Option<Instant>,
}

#[cfg(not(target_os = "linux"))]
impl SystemAppearance {
    pub fn follow(ctx: &egui::Context) -> Self {
        let (sender, answers) = mpsc::channel();
        let repaint = ctx.clone();
        let spawned = thread::Builder::new()
            .name("reduced motion".to_owned())
            .spawn(move || {
                let reduced = detect_reduced_motion();
                if sender.send(reduced).is_ok() {
                    repaint.request_repaint();
                }
            })
            .is_ok();
        if !spawned {
            return Self {
                answers: None,
                motion: MotionPreference::Normal,
                pending_since: None,
            };
        }
        match answers.recv_timeout(FIRST_ANSWER) {
            Ok(reduced) => Self {
                answers: None,
                motion: motion_from(reduced.unwrap_or(false)),
                pending_since: None,
            },
            Err(RecvTimeoutError::Disconnected) => Self {
                answers: None,
                motion: MotionPreference::Normal,
                pending_since: None,
            },
            Err(RecvTimeoutError::Timeout) => Self {
                answers: Some(answers),
                motion: MotionPreference::Pending,
                pending_since: Some(Instant::now()),
            },
        }
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        if let Some(answers) = &self.answers {
            match answers.try_recv() {
                Ok(reduced) => {
                    self.motion = motion_from(reduced.unwrap_or(false));
                    self.answers = None;
                    self.pending_since = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.motion = MotionPreference::Normal;
                    self.answers = None;
                    self.pending_since = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(started) = self.pending_since {
            let elapsed = started.elapsed();
            if elapsed >= MAX_PENDING {
                self.motion = MotionPreference::Normal;
                self.pending_since = None;
            } else {
                ctx.request_repaint_after(MAX_PENDING - elapsed);
            }
        }
    }

    pub fn motion_preference(&self) -> MotionPreference {
        self.motion
    }
}

#[cfg(not(target_os = "linux"))]
fn motion_from(reduced: bool) -> MotionPreference {
    if reduced {
        MotionPreference::Reduced
    } else {
        MotionPreference::Normal
    }
}

#[cfg(target_os = "macos")]
fn detect_reduced_motion() -> Option<bool> {
    let output = std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .ok()?;
    if !output.status.success() {
        return Some(false);
    }
    parse_macos_reduce_motion(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "windows")]
fn detect_reduced_motion() -> Option<bool> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args(["query", r"HKCU\Control Panel\Desktop", "/v", "UserPreferencesMask"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_windows_user_preferences_mask(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn detect_reduced_motion() -> Option<bool> {
    Some(false)
}

// ----------------------------- MARK: Platform parsers

#[cfg(any(target_os = "macos", test))]
fn parse_macos_reduce_motion(stdout: &str) -> Option<bool> {
    match stdout.trim() {
        "1" | "true" | "YES" => Some(true),
        "0" | "false" | "NO" => Some(false),
        _ => None,
    }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_user_preferences_mask(stdout: &str) -> Option<bool> {
    let line = stdout
        .lines()
        .find(|line| line.contains("UserPreferencesMask") && line.contains("REG_BINARY"))?;
    let hex = line.split_whitespace().last()?;
    if hex.len() < 10 || !hex.len().is_multiple_of(2) {
        return None;
    }
    let byte3 = u8::from_str_radix(&hex[6..8], 16).ok()?;
    let byte4 = u8::from_str_radix(&hex[8..10], 16).ok()?;
    // Byte 3 bit 7 is UI effects; byte 4 bit 1 is SPI_GETCLIENTAREAANIMATION.
    let animations_enabled = (byte3 & 0x80) != 0 && (byte4 & 0x02) != 0;
    Some(!animations_enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_defaults_output_maps_to_reduced_motion() {
        assert_eq!(parse_macos_reduce_motion("1\n"), Some(true));
        assert_eq!(parse_macos_reduce_motion("0\n"), Some(false));
        assert_eq!(parse_macos_reduce_motion("YES"), Some(true));
        assert_eq!(parse_macos_reduce_motion("NO"), Some(false));
        assert_eq!(parse_macos_reduce_motion("unexpected"), None);
    }

    #[test]
    fn windows_user_preferences_mask_maps_to_reduced_motion() {
        let enabled = "HKEY_CURRENT_USER\\Control Panel\\Desktop\r\n    UserPreferencesMask    REG_BINARY    9E1E078012000000\r\n";
        let disabled = "HKEY_CURRENT_USER\\Control Panel\\Desktop\r\n    UserPreferencesMask    REG_BINARY    9012038010000000\r\n";
        let ui_off = "    UserPreferencesMask    REG_BINARY    9E1E070012000000";
        assert_eq!(parse_windows_user_preferences_mask(enabled), Some(false));
        assert_eq!(parse_windows_user_preferences_mask(disabled), Some(true));
        assert_eq!(parse_windows_user_preferences_mask(ui_off), Some(true));
        assert_eq!(parse_windows_user_preferences_mask("short"), None);
    }
}
