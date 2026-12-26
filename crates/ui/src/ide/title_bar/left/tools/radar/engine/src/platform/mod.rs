#[cfg(unix)]
pub(super) fn free_space() -> Option<u64> {
    let stats = rustix::fs::statvfs("/").ok()?;
    stats.f_bavail.checked_mul(stats.f_frsize)
}

#[cfg(windows)]
pub(super) fn free_space() -> Option<u64> {
    use sysinfo::{DiskRefreshKind, Disks};
    let root = std::path::PathBuf::from(std::env::var_os("SystemRoot")?);
    let disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage()).ok()?;
    disks
        .iter()
        .find(|disk| root.starts_with(disk.mount_point()))
        .map(|disk| disk.available_space())
}
