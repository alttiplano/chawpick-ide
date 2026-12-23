use std::collections::HashSet;

use super::manifest::Asset;

pub(super) const LEGACY: &str = "linux-x86_64-gnu";

pub(super) struct Layout {
    pub reader: &'static str,
    pub helper: &'static str,
    pub ort: &'static str,
    pub library: &'static str,
    pub sherpa: &'static str,
}

impl Layout {
    pub(super) fn new(platform: &str, kokoro: bool) -> Option<Self> {
        let mut layout = Self {
            reader: "reader",
            helper: "espeak/espeak-ng",
            ort: if kokoro { "1.28.2" } else { "1.32.0" },
            library: if kokoro {
                "libonnxruntime.so"
            } else {
                "libonnxruntime.so.1"
            },
            sherpa: "libsherpa-onnx-c-api.so",
        };
        match platform {
            LEGACY | "linux-aarch64-gnu" => {}
            "windows-x86_64-msvc" | "windows-aarch64-msvc" => {
                layout.reader = "reader.exe";
                layout.helper = "espeak/espeak-ng.exe";
                layout.library = "onnxruntime.dll";
                layout.sherpa = "sherpa-onnx-c-api.dll";
            }
            "macos-aarch64" | "macos-x86_64" => {
                layout.sherpa = "libsherpa-onnx-c-api.dylib";
                layout.library = if kokoro {
                    "libonnxruntime.dylib"
                } else if platform == "macos-x86_64" {
                    layout.ort = "1.23.2";
                    "libonnxruntime.1.23.2.dylib"
                } else {
                    "libonnxruntime.1.dylib"
                };
            }
            _ => return None,
        }
        Some(layout)
    }

    pub(super) fn valid_files(&self, platform: &str, group: &str, files: &[Asset]) -> bool {
        let mut required = HashSet::from([self.reader, self.library]);
        if group == "kokoro" {
            required.insert(self.sherpa);
        }
        if matches!(group, "mini" | "nano") {
            required.extend([
                self.helper,
                "espeak/espeak-ng-data/phontab",
                "espeak/espeak-ng-data/phonindex",
                "espeak/espeak-ng-data/phondata",
                "espeak/espeak-ng-data/intonations",
                "espeak/espeak-ng-data/es_dict",
                "espeak/espeak-ng-data/lang/roa/es-419",
            ]);
        }
        for file in files {
            let path = file.path.as_str();
            if file.executable != (path == self.reader || path == self.helper) {
                return false;
            }
            let native = required.remove(path);
            let Some(key) = file.object.key.strip_prefix("ide/voices/runtime/") else {
                if native || !portable(path, &file.object.key) {
                    return false;
                }
                continue;
            };
            if !native {
                return false;
            }
            if platform == LEGACY {
                if !key.starts_with("linux-x86_64-gnu-") {
                    return false;
                }
                continue;
            }
            // Direct ORT and Kokoro both install onnxruntime.dll on Windows.
            let family = if path.starts_with("espeak/") {
                "espeak"
            } else if path == self.library && group != "kokoro" {
                "ort"
            } else {
                group
            };
            let name = path.rsplit('/').next().unwrap_or_default();
            let suffix = if key.ends_with(".zst") { ".zst" } else { "" };
            if key != format!("{platform}/{family}/{}/{name}{suffix}", file.object.sha256) {
                return false;
            }
        }
        required.is_empty()
    }
}

fn portable(path: &str, key: &str) -> bool {
    if path.starts_with("licenses/") || matches!(path, "reuse/CC-BY-SA-4.0.txt" | "reuse/ATTRIBUTION.md") {
        return key.starts_with("ide/voices/licenses/")
            && (path.ends_with(".txt") || path.ends_with(".html") || path.ends_with(".md"));
    }
    if matches!(path, "voice.bin" | "voice.npy") {
        return key.starts_with("ide/voices/speakers/");
    }
    key.starts_with("ide/voices/models/")
        && matches!(
            path,
            "model.onnx"
                | "nano.onnx"
                | "pos.onnx"
                | "bart.onnx"
                | "haiyue.onnx"
                | "reuse/polyphonic.txt"
                | "verified.onnx"
                | "lexicon-zh.txt"
                | "tokens.txt"
                | "date-zh.fst"
                | "number-zh.fst"
                | "phone-zh.fst"
        )
}
