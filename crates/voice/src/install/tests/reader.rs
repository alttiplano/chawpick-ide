//! Contract probes for the external readers. Onboarding never runs a synthesizer.

use super::*;
use app_i18n::Language;
use std::{
    io::Read,
    process::{Command, Stdio},
};

fn sentence(language: Language, text: &str) -> bool {
    if text.len() >= 1024 || text.contains(char::is_control) {
        return false;
    }
    let mut spoken = false;
    for c in text.chars() {
        if c.is_ascii_punctuation() || c.is_whitespace() || "¿¡，。！？".contains(c) {
            continue;
        }
        let supported = c.is_ascii_digit()
            || match language {
                Language::English => c.is_ascii_alphabetic(),
                Language::Spanish => c.is_ascii_alphabetic() || "áéíóúüñÁÉÍÓÚÜÑ".contains(c),
                Language::SimplifiedChinese => ('一'..='鿿').contains(&c),
            };
        if !supported {
            return false;
        }
        spoken = true;
    }
    spoken
}

fn audible(bytes: &[u8]) -> bool {
    if !bytes.len().is_multiple_of(4) || !(2400 * 4..=24_000 * 4 * 30).contains(&bytes.len()) {
        return false;
    }
    let mut peak = 0.0_f32;
    for frame in bytes.as_chunks::<4>().0 {
        let value = f32::from_le_bytes(*frame);
        if !value.is_finite() {
            return false;
        }
        peak = peak.max(value.abs());
    }
    peak > 0.02
}

#[test]
fn reject_silence_unsupported_scripts_and_unbounded_input() {
    for lang in Language::ALL {
        for bad in ["", " . ! ", "🛠", "абв", "1\n2", &"1".repeat(1025)] {
            assert!(!sentence(lang, bad));
        }
    }
    assert!(!audible(&[0; 4096]));
    assert!(!audible(&f32::NAN.to_le_bytes()));
    assert!(!audible(&[1, 2, 3]));
}

pub(super) fn probe(installed: &InstalledVoice, lang: Language) {
    let text = match lang {
        Language::Spanish => "Revisé tu proyecto y encontré dos errores. ¿Quieres que los corrijamos juntos?",
        Language::English => "I checked your project and found two errors. Would you like me to fix them?",
        Language::SimplifiedChinese => "我检查了你的项目，发现了两个错误。需要我帮你修复吗？",
    };
    assert!(sentence(lang, text));
    let mut command = Command::new(
        installed
            .directory
            .join(if cfg!(windows) { "reader.exe" } else { "reader" }),
    );
    command
        .current_dir(&installed.directory)
        .env_clear()
        .env("LANG", "C.UTF-8")
        .env("ORT_DISABLE_TELEMETRY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        command
            .env("SystemRoot", &system)
            .env("PATH", system.join("System32"))
            .creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    command.env("PATH", "/nonexistent");
    let mut canceled = command.spawn().unwrap();
    canceled.kill().unwrap();
    assert!(!canceled.wait().unwrap().success());

    let mut child = command.spawn().unwrap();
    writeln!(child.stdin.take().unwrap(), "{text}").unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut pcm = Vec::new();
        let result = stdout.take(24_000 * 4 * 30 + 1).read_to_end(&mut pcm);
        let _ = tx.send(result.is_ok() && audible(&pcm));
    });
    let audible = rx.recv_timeout(Duration::from_secs(60)).unwrap_or(false);
    if !audible {
        let _ = child.kill();
    }
    let status = child.wait().unwrap();
    reader.join().unwrap();
    assert!(status.success() && audible, "{}", installed.id);
}
