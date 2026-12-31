use super::{
    Agent, Detector, Error, Package, Path, Result, Target, Value, Version, data_root, fs, json, runtime::Runtime,
    stable,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TTL: Duration = Duration::from_secs(6 * 3600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub(super) target: Target,
    pub(super) runtime: Runtime,
    pub(super) version: Version,
}

impl Offer {
    pub fn package(&self) -> &'static str {
        self.target.package.name
    }
    pub fn agent(&self) -> Agent {
        self.target.package.agent
    }
    pub fn version(&self) -> &Version {
        &self.version
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub current: Option<Version>,
    pub latest: Option<Version>,
    pub checked: Option<SystemTime>,
    pub error: Option<Error>,
    pub offer: Option<Offer>,
}

impl Report {
    pub fn failed(error: Error) -> Self {
        Self {
            current: None,
            latest: None,
            checked: None,
            error: Some(error),
            offer: None,
        }
    }
    pub fn expired(&self) -> bool {
        self.checked.and_then(|t| t.elapsed().ok()).is_none_or(|age| age >= TTL)
    }
    pub fn update(&self) -> bool {
        self.current
            .as_ref()
            .zip(self.latest.as_ref())
            .is_some_and(|(a, b)| a < b)
    }
}

pub(super) fn latest(package: &Package) -> Result<Version> {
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
    let url = format!("https://registry.npmjs.org/{}/latest", package.name.replace('/', "%2f"));
    let mut response = client.get(&url).call().map_err(|_| Error::Network)?;
    if response.status() != 200 {
        return Err(Error::Invalid);
    }
    let manifest: Value = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_json()
        .map_err(|_| Error::Invalid)?;
    package.release(&manifest)
}

pub(super) fn save(path: &Path, info: &Value) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Storage)?).map_err(|_| Error::Storage)?;
    serde_json::to_writer(&mut file, info).map_err(|_| Error::Storage)?;
    file.as_file().sync_all().map_err(|_| Error::Storage)?;
    file.persist(path).map_err(|_| Error::Storage)?;
    Ok(())
}

fn cached(path: &Path, p: &Package) -> Option<(Version, SystemTime)> {
    let value = json(path).ok()?;
    if value["name"] != p.name {
        return None;
    }
    let time = UNIX_EPOCH.checked_add(Duration::from_secs(value["checked"].as_u64()?))?;
    time.elapsed().ok()?;
    Some((stable(value["version"].as_str()?).ok()?, time))
}

pub(super) fn lookup(
    target: &Target,
    force: bool,
    cancel: &dyn Fn() -> bool,
    fetch: impl FnOnce(&Package) -> Result<Version>,
) -> Report {
    let path = target.root.join("latest.json");
    let mut report = Report {
        current: target.current.as_ref().map(|i| i.0.clone()),
        latest: None,
        checked: None,
        offer: None,
        error: None,
    };
    if let Some((version, time)) = cached(&path, &target.package) {
        report.latest = Some(version);
        report.checked = Some(time);
        if !force && !report.expired() {
            return report;
        }
    }
    if cancel() {
        return Report::failed(Error::Cancelled);
    }
    let result = fetch(&target.package);
    if cancel() {
        return Report::failed(Error::Cancelled);
    }
    match result {
        Ok(version) => {
            let now = SystemTime::now();
            let info = serde_json::json!({"name":target.package.name,"version":version.to_string(),"checked":now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()});
            if fs::create_dir_all(&target.root).is_ok() {
                let _ = save(&path, &info);
            }
            report.latest = Some(version);
            report.checked = Some(now);
        }
        Err(e) => report.error = Some(e),
    }
    report
}

/// A passive check never contacts the registry for an absent CLI.
pub fn check(detector: &Detector, agent: Agent, explicit: bool, cancel: &dyn Fn() -> bool) -> Option<Report> {
    let target = match data_root().and_then(|base| Target::inspect(detector, agent, &base)) {
        Ok(t) => t,
        Err(e) => return Some(Report::failed(e)),
    };
    if !explicit && target.current.is_none() {
        return None;
    }
    let mut report = lookup(&target, explicit, cancel, latest);
    if report.error.is_none() && (report.current.is_none() || report.update()) {
        match Runtime::detect(detector, cancel) {
            Ok(runtime) => {
                report.offer = Some(Offer {
                    target,
                    runtime,
                    version: report.latest.clone().unwrap(),
                })
            }
            Err(e) => report.error = Some(e),
        }
    }
    Some(report)
}
