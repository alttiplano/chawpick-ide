use super::super::{
    Agent, Error, Result, Value, Version,
    releases::{Source, read},
    stable,
};
use std::env::consts::{ARCH, OS};

const CLAUDE: &str = "https://downloads.claude.ai/claude-code-releases";
const KIMI: &str = "https://cdn.kimi.com/kimi-code";
const KIRO: &str = "https://prod.download.cli.kiro.dev/stable";
const GROK: &str = "https://storage.googleapis.com/grok-build-public-artifacts/cli/unified";

pub(super) struct Artifact {
    pub url: String,
    pub digest: String,
}

impl Artifact {
    fn new(url: String, hash: Option<&str>) -> Result<Self> {
        let digest = hash
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(Error::Invalid)?;
        Ok(Self {
            url,
            digest: digest.to_ascii_lowercase(),
        })
    }
}

pub(crate) fn source(agent: Agent) -> Option<&'static str> {
    source_for(agent, OS, ARCH, cfg!(target_env = "musl"))
}

fn source_for(agent: Agent, os: &str, arch: &str, musl: bool) -> Option<&'static str> {
    if !matches!(arch, "x86_64" | "aarch64") || !matches!(os, "linux" | "macos" | "windows") {
        return None;
    }
    match agent {
        // Kiro only publishes MSI on Windows. Grok also needs a signed launcher and Git.
        Agent::Kiro | Agent::Grok if os == "windows" => None,
        Agent::Qwen if os == "windows" && arch == "aarch64" => None,
        Agent::Kimi | Agent::Grok | Agent::Qwen | Agent::Antigravity if musl => None,
        Agent::ClaudeCode => Some("downloads.claude.ai"),
        Agent::Kimi => Some("cdn.kimi.com"),
        Agent::Grok => Some("storage.googleapis.com/grok-build-public-artifacts"),
        Agent::Kiro => Some("prod.download.cli.kiro.dev"),
        _ => github(agent).map(|(repo, _)| repo),
    }
}

pub(crate) fn github(agent: Agent) -> Option<(&'static str, &'static str)> {
    match agent {
        Agent::OpenCode => Some(("anomalyco/opencode", "v")),
        Agent::Codex => Some(("openai/codex", "rust-v")),
        Agent::Antigravity => Some(("google-antigravity/antigravity-cli", "")),
        Agent::GitHubCopilot => Some(("github/copilot-cli", "v")),
        Agent::Qwen => Some(("QwenLM/qwen-code", "v")),
        _ => None,
    }
}

pub(crate) fn latest(agent: Agent) -> Result<Version> {
    if source(agent).is_none() {
        return Err(Error::Unsupported);
    }
    match agent {
        // This repository also publishes SDK releases under unrelated tags.
        Agent::Qwen => Source::Npm("@qwen-code/qwen-code").fetch(),
        Agent::Kiro => Source::Kiro.fetch(),
        Agent::ClaudeCode => stable(read(&format!("{CLAUDE}/latest"))?.trim()),
        Agent::Kimi => stable(read(&format!("{KIMI}/latest"))?.trim()),
        Agent::Grok => stable(read(&format!("{GROK}/latest"))?.trim()),
        _ => {
            let (repo, prefix) = github(agent).ok_or(Error::Unsupported)?;
            Source::GitHub(repo, prefix).fetch()
        }
    }
}

fn manifest(url: &str) -> Result<Value> {
    serde_json::from_str(&read(url)?).map_err(|_| Error::Invalid)
}

fn github_name(agent: Agent, os: &str, cpu: &str) -> Result<String> {
    let arch = if cpu == "x86_64" { "x64" } else { "arm64" };
    let platform = if os == "macos" { "darwin" } else { os };
    let extension = if os == "windows" { "zip" } else { "tar.gz" };
    Ok(match agent {
        Agent::Codex => {
            let triple = match os {
                "macos" => "apple-darwin",
                "windows" => "pc-windows-msvc",
                _ => "unknown-linux-musl",
            };
            format!("codex-package-{cpu}-{triple}.tar.gz")
        }
        Agent::OpenCode => {
            let extension = if os == "linux" { "tar.gz" } else { "zip" };
            let baseline = if arch == "x64" { "-baseline" } else { "" };
            let libc = if cfg!(target_env = "musl") && os == "linux" {
                "-musl"
            } else {
                ""
            };
            format!("opencode-{platform}-{arch}{baseline}{libc}.{extension}")
        }
        Agent::Antigravity => {
            let os = if os == "macos" { "mac" } else { os };
            format!("agy_cli_{os}_{arch}.{extension}")
        }
        Agent::GitHubCopilot => {
            let platform = if os == "windows" {
                "win32"
            } else if os == "linux" && cfg!(target_env = "musl") {
                "linuxmusl"
            } else {
                platform
            };
            format!("copilot-{platform}-{arch}.{extension}")
        }
        Agent::Qwen => {
            let platform = if os == "windows" { "win" } else { platform };
            format!("qwen-code-{platform}-{arch}.{extension}")
        }
        _ => return Err(Error::Unsupported),
    })
}

fn github_asset(data: &Value, repo: &str, tag: &str, name: &str) -> Result<Artifact> {
    if data["tag_name"] != tag || data["draft"] != false || data["prerelease"] != false {
        return Err(Error::Invalid);
    }
    let url = format!("https://github.com/{repo}/releases/download/{tag}/{name}");
    let asset = data["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["name"] == name && v["browser_download_url"] == url))
        .ok_or(Error::Unsupported)?;
    Artifact::new(url, asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")))
}

pub(super) fn resolve(agent: Agent, version: &Version) -> Result<Artifact> {
    if source(agent).is_none() {
        return Err(Error::Unsupported);
    }
    if let Some((repo, prefix)) = github(agent) {
        if agent == Agent::OpenCode && version.major != 2 {
            return Err(Error::Unsupported);
        }
        let tag = format!("{prefix}{version}");
        let data = manifest(&format!("https://api.github.com/repos/{repo}/releases/tags/{tag}"))?;
        return github_asset(&data, repo, &tag, &github_name(agent, OS, ARCH)?);
    }
    let exe = std::env::consts::EXE_SUFFIX;
    match agent {
        Agent::ClaudeCode | Agent::Kimi => {
            let os = match OS {
                "macos" => "darwin",
                "windows" => "win32",
                _ => "linux",
            };
            let arch = if ARCH == "aarch64" { "arm64" } else { "x64" };
            let mut platform = format!("{os}-{arch}");
            let (base, name) = if agent == Agent::ClaudeCode {
                if cfg!(target_env = "musl") {
                    platform.push_str("-musl")
                }
                (format!("{CLAUDE}/{version}"), format!("{platform}/claude{exe}"))
            } else {
                (
                    format!("{KIMI}/binaries/{version}"),
                    format!("kimi-code-{platform}{exe}"),
                )
            };
            let data = manifest(&format!("{base}/manifest.json"))?;
            if data["version"] != version.to_string() {
                return Err(Error::Changed);
            }
            let entry = &data["platforms"][platform];
            let field = if agent == Agent::ClaudeCode {
                "binary"
            } else {
                "filename"
            };
            if entry[field].as_str() != name.rsplit('/').next() {
                return Err(Error::Changed);
            }
            Artifact::new(format!("{base}/{name}"), entry["checksum"].as_str())
        }
        Agent::Kiro => {
            let data = manifest(&Source::Kiro.url())?;
            let name = match OS {
                "macos" => "kirocli-universal-darwin.zip".into(),
                "windows" => return Err(Error::Unsupported),
                _ => format!(
                    "kirocli-{ARCH}-linux{}.zip",
                    if cfg!(target_env = "musl") { "-musl" } else { "" }
                ),
            };
            if data["version"] != version.to_string() {
                return Err(Error::Changed);
            }
            let path = format!("{version}/{name}");
            let entry = data["packages"]
                .as_array()
                .and_then(|list| list.iter().find(|e| e["download"] == path && e["channel"] == "stable"))
                .ok_or(Error::Changed)?;
            Artifact::new(format!("{KIRO}/{path}"), entry["sha256"].as_str())
        }
        Agent::Grok => {
            let url = format!("{GROK}/agent-host-{version}-{OS}-{ARCH}{exe}");
            let hash = read(&format!("{url}.sha256"))?;
            Artifact::new(url, hash.split_whitespace().next())
        }
        _ => Err(Error::Unsupported),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_methods_are_limited_to_reviewed_targets() {
        for agent in [Agent::Cursor, Agent::KiloCode, Agent::DeepSeek] {
            assert_eq!(source_for(agent, "linux", "x86_64", false), None);
        }
        for agent in [Agent::Grok, Agent::Kiro, Agent::Qwen] {
            assert_eq!(source_for(agent, "windows", "aarch64", false), None);
        }
        assert!(source_for(Agent::Qwen, "windows", "x86_64", false).is_some());
        assert!(source_for(Agent::Kiro, "linux", "aarch64", true).is_some());
        assert!(source_for(Agent::ClaudeCode, "macos", "x86_64", false).is_some());
        assert_eq!(source_for(Agent::Kimi, "linux", "x86_64", true), None);
        assert_eq!(source_for(Agent::Codex, "linux", "arm", false), None);
        assert_eq!(source_for(Agent::Codex, "freebsd", "x86_64", false), None);
    }

    #[test]
    fn release_names_and_origin_are_exact() {
        assert_eq!(
            github_name(Agent::Codex, "windows", "x86_64").unwrap(),
            "codex-package-x86_64-pc-windows-msvc.tar.gz"
        );
        assert_eq!(
            github_name(Agent::Antigravity, "macos", "aarch64").unwrap(),
            "agy_cli_mac_arm64.tar.gz"
        );
        assert_eq!(
            github_name(Agent::Qwen, "linux", "x86_64").unwrap(),
            "qwen-code-linux-x64.tar.gz"
        );
        let mut m = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v1","assets":[{"name":"cli","browser_download_url":"https://github.com/a/b/releases/download/v1/cli","digest":format!("sha256:{}","a".repeat(64))}]});
        assert!(github_asset(&m, "a/b", "v1", "cli").is_ok());
        assert!(github_asset(&m, "other/b", "v1", "cli").is_err());
        m["assets"][0]["digest"] = Value::Null;
        assert!(github_asset(&m, "a/b", "v1", "cli").is_err());
    }
}
