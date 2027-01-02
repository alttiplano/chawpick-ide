use super::{
    Agent, Detector, Error, Package, Path, Result, Target, Value, Version, data_root, fs, json, runtime::Runtime,
    stable,
};
use super::{
    check_path, command,
    external::Installed,
    releases::{self, Source},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Cached,
    Background,
    Explicit,
}

pub const INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub(super) method: Method,
    pub(super) version: Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Method {
    Private { target: Target, runtime: Runtime },
    Native(Installed),
    Bundle(super::bundle::Bundle),
}

impl Offer {
    pub fn is_bundle(&self) -> bool {
        matches!(self.method, Method::Bundle(_))
    }
    pub fn package(&self) -> &'static str {
        match &self.method {
            Method::Private { target, .. } => target.package.name,
            Method::Bundle(b) => command(b.agent).unwrap().0,
            Method::Native(local) => command(local.agent).unwrap().0,
        }
    }
    pub fn native_command(&self) -> Option<String> {
        match &self.method {
            Method::Private { .. } | Method::Bundle(_) => None,
            Method::Native(local) => Some(format!("{} {}", self.package(), local.method?)),
        }
    }
    pub fn agent(&self) -> Agent {
        match &self.method {
            Method::Private { target, .. } => target.package.agent,
            Method::Bundle(b) => b.agent,
            Method::Native(local) => local.agent,
        }
    }
    pub fn version(&self) -> &Version {
        &self.version
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub announced: bool,
    pub current: Option<Version>,
    pub latest: Option<Version>,
    pub checked: Option<SystemTime>,
    pub error: Option<Error>,
    pub offer: Option<Offer>,
}

impl Report {
    pub fn failed(error: Error) -> Self {
        Self {
            announced: false,
            current: None,
            latest: None,
            checked: None,
            error: Some(error),
            offer: None,
        }
    }
    pub fn expired(&self) -> bool {
        self.checked
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| age >= INTERVAL)
    }
    pub fn update(&self) -> bool {
        self.current
            .as_ref()
            .zip(self.latest.as_ref())
            .is_some_and(|(a, b)| a < b)
    }
}

pub(super) fn latest(package: &Package) -> Result<Version> {
    let body = releases::read(&Source::Npm(package.name).url())?;
    let manifest: Value = serde_json::from_str(&body).map_err(|_| Error::Invalid)?;
    package.release(&manifest)
}

pub(super) fn save(path: &Path, info: &Value) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Storage)?).map_err(|_| Error::Storage)?;
    serde_json::to_writer(&mut file, info).map_err(|_| Error::Storage)?;
    file.as_file().sync_all().map_err(|_| Error::Storage)?;
    file.persist(path).map_err(|_| Error::Storage)?;
    Ok(())
}

pub(super) fn cached(path: &Path, name: &str) -> Option<(Version, SystemTime)> {
    let value = json(path).ok()?;
    if value["name"] != name {
        return None;
    }
    let time = UNIX_EPOCH.checked_add(Duration::from_secs(value["checked"].as_u64()?))?;
    time.elapsed().ok()?;
    Some((stable(value["version"].as_str()?).ok()?, time))
}

pub(super) fn save_version(path: &Path, name: &str, version: &Version, now: SystemTime) {
    let info = serde_json::json!({
        "name":name, "version":version.to_string(),
        "checked":now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
    });
    if let Some(root) = path.parent()
        && fs::create_dir_all(root).is_ok()
    {
        let _ = save(path, &info);
    }
}

pub(super) fn lookup(
    target: &Target,
    force: bool,
    cancel: &dyn Fn() -> bool,
    fetch: impl FnOnce(&Package) -> Result<Version>,
) -> Report {
    query(
        &target.root,
        target.package.name,
        target.current.as_ref().map(|i| i.0.clone()),
        force,
        cancel,
        || fetch(&target.package),
    )
}

fn query(
    root: &Path,
    name: &str,
    current: Option<Version>,
    force: bool,
    cancel: &dyn Fn() -> bool,
    fetch: impl FnOnce() -> Result<Version>,
) -> Report {
    let path = root.join("latest.json");
    let mut report = Report {
        current,
        latest: None,
        checked: None,
        error: None,
        offer: None,
        announced: false,
    };
    if let Some((version, time)) = cached(&path, name) {
        report.latest = Some(version);
        report.checked = Some(time);
        if !force && !report.expired() {
            return report;
        }
    }
    if cancel() {
        return Report::failed(Error::Cancelled);
    }
    let result = fetch();
    if cancel() {
        return Report::failed(Error::Cancelled);
    }
    match result {
        Ok(version) => {
            let now = SystemTime::now();
            save_version(&path, name, &version, now);
            report.latest = Some(version);
            report.checked = Some(now);
        }
        Err(e) => report.error = Some(e),
    }
    report
}

/// A passive check never contacts the registry for an absent CLI.
pub fn check(detector: &Detector, agent: Agent, explicit: bool, cancel: &dyn Fn() -> bool) -> Option<Report> {
    let mode = if explicit { Check::Explicit } else { Check::Background };
    let mut report = match data_root().and_then(|base| inspect(detector, agent, mode, &base, cancel)) {
        Ok(report) => report?,
        Err(error) => Report::failed(error),
    };
    if report.update()
        && let Ok(file) = notice_path(detector, agent)
        && let Ok(info) = json(&file)
    {
        report.announced = report.latest.as_ref().is_some_and(|v| info["version"] == v.to_string());
    }
    Some(report)
}

fn notice_path(detector: &Detector, agent: Agent) -> Result<std::path::PathBuf> {
    let root = data_root()?.join(command(agent).ok_or(Error::Unsupported)?.0);
    check_path(&root, detector)?;
    Ok(root.join("announced.json"))
}

pub fn remember(detector: &Detector, agent: Agent, version: &Version) -> Result<()> {
    let file = notice_path(detector, agent)?;
    fs::create_dir_all(file.parent().unwrap()).map_err(|_| Error::Storage)?;
    save(&file, &serde_json::json!({"version":version.to_string()}))
}

/// Reconstruct the last known versions without running commands, contacting providers or authorizing updates.
pub fn restore(detector: &Detector, agent: Agent) -> Option<Report> {
    inspect(detector, agent, Check::Cached, &data_root().ok()?, &|| false)
        .ok()
        .flatten()
}

fn snapshot(root: &Path, name: &str, current: Version) -> Option<Report> {
    let (latest, checked) = cached(&root.join("latest.json"), name)?;
    Some(Report {
        current: Some(current),
        latest: Some(latest),
        checked: Some(checked),
        announced: true,
        offer: None,
        error: None,
    })
}

pub(super) fn inspect(
    detector: &Detector,
    agent: Agent,
    mode: Check,
    base: &Path,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Report>> {
    let explicit = mode == Check::Explicit;
    let (bin, args) = command(agent).ok_or(Error::Unsupported)?;
    if let Ok(launch) = detector.resolve(bin, args) {
        let local = Installed::inspect(detector, agent, launch.executable, mode, cancel)?;
        let source = Source::for_agent(agent, &local.version, local.package)?;
        let root = base.join(bin).join("external");
        check_path(&root, detector)?;
        if mode == Check::Cached {
            return Ok(snapshot(&root, &source.url(), local.version));
        }
        let mut report = query(
            &root,
            &source.url(),
            Some(local.version.clone()),
            explicit,
            cancel,
            || source.fetch(),
        );
        if report.update() && report.error.is_none() {
            if local.method.is_some() {
                report.offer = Some(Offer {
                    version: report.latest.clone().unwrap(),
                    method: Method::Native(local),
                });
            } else {
                report.error = Some(Error::External);
            }
        }
        return Ok(Some(report));
    }
    if let Some(bundle) = super::bundle::Bundle::find(detector, base, agent)? {
        let root = base.join(bin).join("releases");
        check_path(&root, detector)?;
        if mode == Check::Cached {
            return Ok(snapshot(&root, bin, bundle.version));
        }
        let mut report = query(&root, bin, Some(bundle.version.clone()), explicit, cancel, || {
            super::bundle::latest(agent)
        });
        if report.update() && report.error.is_none() {
            report.offer = Some(Offer {
                version: report.latest.clone().unwrap(),
                method: Method::Bundle(bundle),
            });
        }
        return Ok(Some(report));
    }
    let target = Target::inspect(detector, agent, base)?;
    if mode == Check::Cached {
        return Ok(target
            .current
            .and_then(|(version, _)| snapshot(&target.root, target.package.name, version)));
    }
    if target.current.is_none() {
        return Ok(None);
    }
    let mut report = lookup(&target, explicit, cancel, latest);
    if report.error.is_none() && report.update() {
        match Runtime::detect(detector, cancel) {
            Ok(runtime) => {
                report.offer = Some(Offer {
                    method: Method::Private { target, runtime },
                    version: report.latest.clone().unwrap(),
                })
            }
            Err(e) => report.error = Some(e),
        }
    }
    Ok(Some(report))
}
