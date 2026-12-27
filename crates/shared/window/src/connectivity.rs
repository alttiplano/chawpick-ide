//! Non-blocking OS network connectivity monitoring without third-party probes.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OsConnectivity {
    /// No reliable OS signal is available, or the interface is mid-transition.
    #[default]
    Unknown,
    /// The OS reports active internet connectivity (or an active routed network).
    Online,
    /// The OS explicitly confirms the device has no internet connectivity.
    Offline,
}

/// Watches operating-system connectivity changes off the UI thread.
pub struct SystemConnectivity {
    updates: Receiver<OsConnectivity>,
    // Dropping this sender wakes fallback polling threads promptly on shutdown.
    _stop: Sender<()>,
    current: OsConnectivity,
}

impl SystemConnectivity {
    pub fn follow(repaint: impl Fn() + Send + 'static) -> Self {
        let (sender, updates) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("system connectivity".to_owned())
            .spawn(move || {
                monitor(&sender, &stop_rx, &repaint);
            });
        Self {
            updates,
            _stop: stop_tx,
            current: OsConnectivity::Unknown,
        }
    }

    /// Drains pending connectivity updates without blocking the UI thread.
    pub fn update(&mut self) -> OsConnectivity {
        while let Ok(state) = self.updates.try_recv() {
            self.current = state;
        }
        self.current
    }
}

fn publish(
    sender: &Sender<OsConnectivity>,
    last: &mut Option<OsConnectivity>,
    next: OsConnectivity,
    notify: &dyn Fn(),
) -> bool {
    if *last == Some(next) {
        return true;
    }
    *last = Some(next);
    if sender.send(next).is_err() {
        return false;
    }
    notify();
    true
}

// ----------------------------- MARK: Linux D-Bus and /proc fallback

#[cfg(target_os = "linux")]
fn monitor(updates: &Sender<OsConnectivity>, stop: &Receiver<()>, notify: &dyn Fn()) {
    let mut last = None;
    if listen_portal(updates, &mut last, notify).is_ok() {
        return;
    }
    if listen_network_manager(updates, &mut last, notify).is_ok() {
        return;
    }
    poll_loop(updates, stop, &mut last, notify, probe_linux_routes);
}

#[cfg(target_os = "linux")]
fn listen_portal(
    updates: &Sender<OsConnectivity>,
    last: &mut Option<OsConnectivity>,
    notify: &dyn Fn(),
) -> zbus::Result<()> {
    use zbus::blocking::{Connection, Proxy};

    let connection = Connection::session()?;
    let monitor = Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.NetworkMonitor",
    )?;
    // Subscribe before reading the initial state so transitions cannot be missed.
    let changes = monitor.receive_signal("changed")?;

    let initial = read_portal_status(&monitor)?;
    if !publish(updates, last, initial, notify) {
        return Ok(());
    }

    for _ in changes {
        if let Ok(state) = read_portal_status(&monitor)
            && !publish(updates, last, state, notify)
        {
            break;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn read_portal_status(monitor: &zbus::blocking::Proxy<'_>) -> zbus::Result<OsConnectivity> {
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    if let Ok(status) = monitor.call::<_, _, HashMap<String, OwnedValue>>("GetStatus", &()) {
        let available = status.get("available").and_then(|v| match &**v {
            Value::Bool(b) => Some(*b),
            Value::Value(inner) => match &**inner {
                Value::Bool(b) => Some(*b),
                _ => None,
            },
            _ => None,
        });
        let connectivity = status.get("connectivity").and_then(|v| match &**v {
            Value::U32(n) => Some(*n),
            Value::Value(inner) => match &**inner {
                Value::U32(n) => Some(*n),
                _ => None,
            },
            _ => None,
        });
        return Ok(map_portal_status(available, connectivity));
    }

    let available: bool = monitor.call("GetAvailable", &())?;
    let connectivity: Option<u32> = monitor.call("GetConnectivity", &()).ok();
    Ok(map_portal_status(Some(available), connectivity))
}

#[cfg(target_os = "linux")]
fn listen_network_manager(
    updates: &Sender<OsConnectivity>,
    last: &mut Option<OsConnectivity>,
    notify: &dyn Fn(),
) -> zbus::Result<()> {
    use zbus::blocking::{Connection, Proxy};

    let connection = Connection::system()?;
    let nm = Proxy::new(
        &connection,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )?;
    let state_signals = nm.receive_signal("StateChanged")?;

    let read = || -> zbus::Result<OsConnectivity> {
        let state: u32 = nm.get_property("State")?;
        let connectivity: u32 = nm.get_property("Connectivity").unwrap_or(0);
        let mapped = map_network_manager(state, connectivity);
        // Avoid falsely claiming offline when another daemon maintains a kernel default route.
        if mapped == OsConnectivity::Offline && linux_has_default_route() {
            return Ok(OsConnectivity::Unknown);
        }
        Ok(mapped)
    };

    let initial = read()?;
    if !publish(updates, last, initial, notify) {
        return Ok(());
    }

    for _ in state_signals {
        if let Ok(state) = read()
            && !publish(updates, last, state, notify)
        {
            break;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn linux_has_default_route() -> bool {
    let ipv4 = std::fs::read_to_string("/proc/net/route")
        .ok()
        .is_some_and(|text| has_linux_ipv4_default_route(&text));
    if ipv4 {
        return true;
    }
    std::fs::read_to_string("/proc/net/ipv6_route")
        .ok()
        .is_some_and(|text| has_linux_ipv6_default_route(&text))
}

#[cfg(target_os = "linux")]
fn probe_linux_routes() -> OsConnectivity {
    let ipv4 = std::fs::read_to_string("/proc/net/route").ok();
    let ipv6 = std::fs::read_to_string("/proc/net/ipv6_route").ok();
    match (ipv4, ipv6) {
        (None, None) => OsConnectivity::Unknown,
        (v4, v6) => {
            let has_v4 = v4.as_deref().is_some_and(has_linux_ipv4_default_route);
            let has_v6 = v6.as_deref().is_some_and(has_linux_ipv6_default_route);
            if has_v4 || has_v6 {
                // A route alone without portal verification is conservative: do not assume offline.
                OsConnectivity::Online
            } else {
                OsConnectivity::Offline
            }
        }
    }
}

// ----------------------------- MARK: macOS and Windows monitors

#[cfg(target_os = "macos")]
fn monitor(updates: &Sender<OsConnectivity>, stop: &Receiver<()>, notify: &dyn Fn()) {
    let mut last = None;
    poll_loop(updates, stop, &mut last, notify, || {
        let Ok(output) = std::process::Command::new("scutil").arg("--nwi").output() else {
            return OsConnectivity::Unknown;
        };
        if !output.status.success() {
            return OsConnectivity::Unknown;
        }
        parse_macos_nwi(&String::from_utf8_lossy(&output.stdout))
    });
}

#[cfg(target_os = "windows")]
fn monitor(updates: &Sender<OsConnectivity>, stop: &Receiver<()>, notify: &dyn Fn()) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut last = None;
    poll_loop(updates, stop, &mut last, notify, || {
        let Ok(output) = std::process::Command::new("route")
            .args(["print", "0.0.0.0"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return OsConnectivity::Unknown;
        };
        if !output.status.success() {
            return OsConnectivity::Unknown;
        }
        parse_windows_default_route(&String::from_utf8_lossy(&output.stdout))
    });
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn monitor(_updates: &Sender<OsConnectivity>, _stop: &Receiver<()>, _notify: &dyn Fn()) {}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn poll_loop(
    updates: &Sender<OsConnectivity>,
    stop: &Receiver<()>,
    last: &mut Option<OsConnectivity>,
    notify: &dyn Fn(),
    probe: impl Fn() -> OsConnectivity,
) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    const FALLBACK_INTERVAL: Duration = Duration::from_secs(5);
    loop {
        if !publish(updates, last, probe(), notify) {
            return;
        }
        match stop.recv_timeout(FALLBACK_INTERVAL) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

// ----------------------------- MARK: Pure OS signal parsers

/// XDG Portal NetworkMonitor: connectivity 1=Local, 2=Limited, 3=Captive portal, 4=Full.
#[cfg(any(target_os = "linux", test))]
fn map_portal_status(available: Option<bool>, connectivity: Option<u32>) -> OsConnectivity {
    if available == Some(false) {
        return OsConnectivity::Offline;
    }
    match connectivity {
        Some(1..=3) => OsConnectivity::Offline,
        Some(4) => OsConnectivity::Online,
        None if available == Some(true) => OsConnectivity::Online,
        _ => OsConnectivity::Unknown,
    }
}

/// NetworkManager: State 10..=30/50 = no internet, 40 = connecting, 70 = global;
/// Connectivity 1=None, 2=Portal, 3=Limited, 4=Full.
#[cfg(any(target_os = "linux", test))]
fn map_network_manager(state: u32, connectivity: u32) -> OsConnectivity {
    if state == 40 {
        return OsConnectivity::Unknown;
    }
    if matches!(state, 10 | 20 | 30 | 50) || matches!(connectivity, 1..=3) {
        return OsConnectivity::Offline;
    }
    if state == 70 && matches!(connectivity, 0 | 4) {
        return OsConnectivity::Online;
    }
    OsConnectivity::Unknown
}

#[cfg(any(target_os = "linux", test))]
fn has_linux_ipv4_default_route(contents: &str) -> bool {
    for line in contents.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let Some(iface) = fields.next() else { continue };
        let Some(dest) = fields.next() else { continue };
        let Some(_gateway) = fields.next() else { continue };
        let Some(flags) = fields.next() else { continue };
        if iface == "lo" || dest != "00000000" {
            continue;
        }
        if u32::from_str_radix(flags, 16).is_ok_and(|f| (f & 0x1) != 0) {
            return true;
        }
    }
    false
}

#[cfg(any(target_os = "linux", test))]
fn has_linux_ipv6_default_route(contents: &str) -> bool {
    const ZERO_V6: &str = "00000000000000000000000000000000";
    for line in contents.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        let (dest, prefix, flags, iface) = (parts[0], parts[1], parts[8], parts[9]);
        if iface == "lo" || dest != ZERO_V6 || prefix != "00" {
            continue;
        }
        if u32::from_str_radix(flags, 16).is_ok_and(|f| (f & 0x1) != 0) {
            return true;
        }
    }
    false
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_nwi(stdout: &str) -> OsConnectivity {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return OsConnectivity::Unknown;
    }
    if trimmed.contains("No network configuration") {
        return OsConnectivity::Offline;
    }
    let mut saw_reach = false;
    for line in trimmed.lines() {
        if let Some((_, right)) = line.split_once("REACH") {
            saw_reach = true;
            if right.contains("Reachable") && !right.contains("Not Reachable") {
                return OsConnectivity::Online;
            }
        }
    }
    if saw_reach {
        OsConnectivity::Offline
    } else {
        OsConnectivity::Unknown
    }
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_default_route(stdout: &str) -> OsConnectivity {
    if stdout.trim().is_empty() {
        return OsConnectivity::Unknown;
    }
    for line in stdout.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 && cols[0] == "0.0.0.0" && cols[1] == "0.0.0.0" {
            return OsConnectivity::Online;
        }
    }
    if stdout.contains("IPv4") || stdout.contains("Route Table") || stdout.contains("Active Routes") {
        OsConnectivity::Offline
    } else {
        OsConnectivity::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_portal_network_monitor_maps_conservatively() {
        assert_eq!(map_portal_status(Some(false), Some(4)), OsConnectivity::Offline);
        assert_eq!(map_portal_status(Some(true), Some(1)), OsConnectivity::Offline);
        assert_eq!(map_portal_status(Some(true), Some(2)), OsConnectivity::Offline);
        assert_eq!(map_portal_status(Some(true), Some(3)), OsConnectivity::Offline);
        assert_eq!(map_portal_status(Some(true), Some(4)), OsConnectivity::Online);
        assert_eq!(map_portal_status(Some(true), None), OsConnectivity::Online);
        assert_eq!(map_portal_status(None, Some(0)), OsConnectivity::Unknown);
        assert_eq!(map_portal_status(None, None), OsConnectivity::Unknown);
    }

    #[test]
    fn network_manager_states_distinguish_connecting_limited_and_global() {
        assert_eq!(map_network_manager(20, 1), OsConnectivity::Offline);
        assert_eq!(map_network_manager(60, 3), OsConnectivity::Offline);
        assert_eq!(map_network_manager(70, 2), OsConnectivity::Offline);
        assert_eq!(map_network_manager(40, 1), OsConnectivity::Unknown);
        assert_eq!(map_network_manager(70, 4), OsConnectivity::Online);
        assert_eq!(map_network_manager(70, 0), OsConnectivity::Online);
    }

    #[test]
    fn linux_proc_routes_detect_default_gateways() {
        let with_route = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlp2s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
wlp2s0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";
        let without_route = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
lo\t00000000\t00000000\t0003\t0\t0\t0\t00000000\t0\t0\t0
wlp2s0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";
        assert!(has_linux_ipv4_default_route(with_route));
        assert!(!has_linux_ipv4_default_route(without_route));

        let v6_default = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000003 eth0\n";
        let v6_local = "fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n";
        assert!(has_linux_ipv6_default_route(v6_default));
        assert!(!has_linux_ipv6_default_route(v6_local));
    }

    #[test]
    fn macos_and_windows_parsers_stay_conservative() {
        assert_eq!(parse_macos_nwi("No network configuration\n"), OsConnectivity::Offline);
        assert_eq!(
            parse_macos_nwi(
                "IPv4 network interface information\n  en0 : flags 0x5 (IPv4,DNS)\n  REACH : flags 0x2 (Reachable)\n"
            ),
            OsConnectivity::Online
        );
        assert_eq!(
            parse_macos_nwi("REACH : flags 0x0 (Not Reachable)\n"),
            OsConnectivity::Offline
        );
        assert_eq!(parse_macos_nwi("unexpected"), OsConnectivity::Unknown);

        let win_online = "\
IPv4 Route Table
Active Routes:
Network Destination        Netmask          Gateway       Interface  Metric
          0.0.0.0          0.0.0.0      192.168.1.1    192.168.1.42     25
";
        let win_offline = "\
IPv4 Route Table
Active Routes:
  None
";
        assert_eq!(parse_windows_default_route(win_online), OsConnectivity::Online);
        assert_eq!(parse_windows_default_route(win_offline), OsConnectivity::Offline);
        assert_eq!(parse_windows_default_route("unexpected"), OsConnectivity::Unknown);
    }
}
