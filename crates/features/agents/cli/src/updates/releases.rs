use super::{Agent, Error, Result, Version, external::cursor_version, stable};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Npm(&'static str),
    GitHub(&'static str, &'static str),
    Plain(&'static str),
    Cursor,
    Kiro,
}

impl Source {
    pub fn for_agent(agent: Agent, version: &Version, package: Option<&'static str>) -> Result<Self> {
        if let Some(name) = package {
            return Ok(Self::Npm(name));
        }
        Ok(match agent {
            Agent::Codex => Self::GitHub("openai/codex", "rust-v"),
            Agent::ClaudeCode => Self::Plain("https://downloads.claude.ai/claude-code-releases/latest"),
            Agent::OpenCode if version.major < 2 => Self::Npm("opencode-ai"),
            Agent::OpenCode => Self::Npm("@opencode/cli"),
            Agent::GitHubCopilot => Self::GitHub("github/copilot-cli", "v"),
            Agent::Antigravity => Self::GitHub("google-antigravity/antigravity-cli", ""),
            Agent::KiloCode => Self::Npm("@kilocode/cli"),
            Agent::Kimi => Self::Npm("@moonshot-ai/kimi-code"),
            Agent::Grok => Self::Plain("https://x.ai/cli/stable"),
            Agent::Cursor => Self::Cursor,
            Agent::Kiro => Self::Kiro,
            Agent::Qwen => Self::Npm("@qwen-code/qwen-code"),
            Agent::DeepSeek => return Err(Error::Unsupported),
        })
    }

    pub fn url(self) -> String {
        match self {
            Self::Npm(name) => format!("https://registry.npmjs.org/{}/latest", name.replace('/', "%2f")),
            Self::GitHub(repo, _) => format!("https://api.github.com/repos/{repo}/releases/latest"),
            Self::Plain(url) => url.into(),
            Self::Cursor => "https://cursor.com/install".into(),
            Self::Kiro => "https://prod.download.cli.kiro.dev/stable/latest/manifest.json".into(),
        }
    }

    fn parse(self, body: &str) -> Result<Version> {
        if self == Self::Cursor {
            // Read the build identifier as data. Never execute the installer.
            let build = body
                .lines()
                .find_map(|line| line.strip_prefix("DOWNLOAD_URL=\"https://downloads.cursor.com/lab/"))
                .and_then(|s| s.split_once('/'))
                .map(|(build, _)| build)
                .ok_or(Error::Invalid)?;
            return cursor_version(build);
        }
        if let Self::Plain(_) = self {
            return stable(body.trim());
        }
        let m: Value = serde_json::from_str(body).map_err(|_| Error::Invalid)?;
        let v = match self {
            Self::Npm(name) if m["name"] == name && m["deprecated"].is_null() => m["version"].as_str(),
            Self::GitHub(repo, prefix)
                if m["draft"] == false
                    && m["prerelease"] == false
                    && m["url"].as_str().is_some_and(|url| {
                        url.starts_with(&format!("https://api.github.com/repos/{repo}/releases/"))
                    }) =>
            {
                m["tag_name"].as_str().and_then(|s| s.strip_prefix(prefix))
            }
            Self::Kiro if m["packages"].as_array().is_some_and(|items| !items.is_empty()) => m["version"].as_str(),
            _ => None,
        };
        stable(v.ok_or(Error::Invalid)?)
    }

    pub fn fetch(self) -> Result<Version> {
        self.parse(&read(&self.url())?)
    }
}

pub(super) fn read(url: &str) -> Result<String> {
    let timeout = Some(Duration::from_secs(8));
    let client: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(timeout)
        .timeout_resolve(timeout)
        .timeout_connect(timeout)
        .timeout_per_read(timeout)
        .build()
        .into();
    let mut response = client
        .get(url)
        .header("User-Agent", app_brand::MACHINE_NAME)
        .call()
        .map_err(|_| Error::Network)?;
    if response.status() != 200 {
        return Err(Error::Invalid);
    }
    response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|_| Error::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releases_are_scoped_to_provider_and_stable_channel() {
        let git = Source::GitHub("github/copilot-cli", "v");
        let raw = r#"{"url":"https://api.github.com/repos/github/copilot-cli/releases/123","draft":false,"prerelease":false,"tag_name":"v1.0.105"}"#;
        assert_eq!(git.parse(raw), stable("1.0.105"));
        for invalid in [
            raw.replace("false", "true"),
            raw.replace("copilot-cli", "other"),
            raw.replace("105", "105-beta"),
        ] {
            assert_eq!(git.parse(&invalid), Err(Error::Invalid));
        }
        assert_eq!(
            Source::Npm("@opencode/cli").parse(r#"{"name":"opencode-ai","version":"2.0.0"}"#),
            Err(Error::Invalid)
        );
        assert_eq!(
            Source::Kiro.parse(r#"{"version":"3.0.0","packages":[{}]}"#),
            stable("3.0.0")
        );
        assert_eq!(
            Source::Cursor.parse("DOWNLOAD_URL=\"https://downloads.cursor.com/lab/2026.12.29-c9d2c23/linux/file\""),
            stable("2026.12.29")
        );
        assert_eq!(
            Source::Cursor.parse("DOWNLOAD_URL=\"https://unknown/lab/2026.12.29-c9d2c23/linux/file\""),
            Err(Error::Invalid)
        );
    }
}
