use crate::Reading;
use sysinfo::{MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub(super) fn ram(system: &mut System) -> Option<Reading> {
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    let total = system.total_memory();
    (total > 0).then(|| Reading::Percent(100. * system.used_memory() as f32 / total as f32))
}

pub(super) fn app(system: &mut System) -> Option<Reading> {
    let pid = Pid::from_u32(std::process::id());
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory().without_tasks(),
    );
    let bytes = system.process(pid)?.memory();
    (bytes > 0).then_some(Reading::Bytes(bytes))
}
