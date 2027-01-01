use super::*;

#[test]
fn connectivity_lifecycle_separates_general_outage_service_outage_and_local_save_failure() {
    use crate::app::connectivity::{OFFLINE_DEBOUNCE, ONLINE_DEBOUNCE};
    use app_window::OsConnectivity;
    use app_window::test_support::pointer;
    use std::time::Duration;

    let window = Window::new(crate::INITIAL_SIZE, 1.0, 1.0);
    let mut ide = Ide::default();
    let bell = window.screen().right_bottom() - egui::vec2(13.0, 13.0);

    let step = |ide: &mut Ide,
                time: f64,
                owner: Option<&str>,
                session_offline: bool,
                os: OsConnectivity,
                save_failed: bool,
                events: Vec<Event>| {
        let mut retry_triggered = false;
        let out = window.run_at(time, events, |ui| {
            retry_triggered = ide.update_connectivity_and_alerts(ui, owner, session_offline, os, save_failed);
            let _ = ide
                .status_bar
                .show(ui, owner, Language::English, None, Default::default());
        });
        (out, retry_triggered)
    };

    // 1. Normal startup with internet: zero notifications, no false Back online, no idle repaint.
    let (out, retry) = step(
        &mut ide,
        0.0,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!retry);
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));
    // Let egui settle initial panel/texture frames, then verify steady-state frames remain idle.
    step(
        &mut ide,
        0.1,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    for time in [0.2, 0.3] {
        let (idle, _) = step(
            &mut ide,
            time,
            Some("user-a"),
            false,
            OsConnectivity::Online,
            false,
            vec![],
        );
        assert_eq!(idle.repaint_delay, Duration::MAX);
    }

    // 2. Isolated account service failure (HTTP 503) while internet works -> Reconnecting account (NOT No internet).
    step(
        &mut ide,
        1.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    // Open the notification center.
    for down in [true, false] {
        step(
            &mut ide,
            1.1,
            Some("user-a"),
            true,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        1.2,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Reconnecting account…");
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));

    // 3. Individual service recovers while internet stayed online -> clears without false Back online.
    let (out, _) = step(
        &mut ide,
        2.0,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "No notifications");
    // Close center.
    for down in [true, false] {
        step(
            &mut ide,
            2.1,
            Some("user-a"),
            false,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        2.2,
        Some("user-a"),
        false,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));

    // 4. Confirmed general internet loss + simultaneous local save failure -> two grouped cards!
    step(
        &mut ide,
        3.0,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    step(
        &mut ide,
        3.0 + OFFLINE_DEBOUNCE + 0.1,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    for down in [true, false] {
        step(
            &mut ide,
            5.0,
            Some("user-a"),
            true,
            OsConnectivity::Offline,
            true,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        5.1,
        Some("user-a"),
        true,
        OsConnectivity::Offline,
        true,
        vec![],
    );
    find(&out.widgets, "Close");
    find(&out.widgets, "No internet connection");
    find(&out.widgets, "Failed to save changes");
    // AccountReconnecting is suppressed beneath confirmed general outage.
    assert!(!out.widgets.iter().any(|w| w.text == "Reconnecting account…"));
    // Close center before recovery so Back online renders immediately.
    for down in [true, false] {
        step(
            &mut ide,
            5.2,
            Some("user-a"),
            true,
            OsConnectivity::Offline,
            true,
            pointer(bell, Some(down)),
        );
    }

    // 5. Internet returns while account service is STILL unavailable (HTTP 503):
    //    - Triggers service retry on rising edge
    //    - Removes No internet connection
    //    - Shows Back online once for ~3s
    //    - Preserves Reconnecting account… in the notification center!
    let (_, retry) = step(
        &mut ide,
        6.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(retry);
    let (out, _) = step(
        &mut ide,
        6.0 + ONLINE_DEBOUNCE + 0.1,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Back online");

    // Back online disappears after 3 seconds and does not repeat.
    let (out, _) = step(
        &mut ide,
        11.0,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    assert!(!out.widgets.iter().any(|w| w.text == "Back online"));

    // Opening the center confirms No internet is gone while Reconnecting account… remains active.
    for down in [true, false] {
        step(
            &mut ide,
            11.1,
            Some("user-a"),
            true,
            OsConnectivity::Online,
            false,
            pointer(bell, Some(down)),
        );
    }
    let (out, _) = step(
        &mut ide,
        11.2,
        Some("user-a"),
        true,
        OsConnectivity::Online,
        false,
        vec![],
    );
    find(&out.widgets, "Reconnecting account…");
    assert!(!out.widgets.iter().any(|w| w.text == "No internet connection"));
}

#[test]
fn offline_saved_session_startup_and_account_switch_isolation() {
    use app_window::OsConnectivity;
    use app_window::test_support::pointer;

    let window = Window::new(crate::MIN_SIZE, 1.0, 1.0);
    let mut ide = Ide::default();
    let bell = window.screen().right_bottom() - egui::vec2(13.0, 13.0);

    // Startup with saved session and no internet confirms immediately (no false Back online).
    window.run_at(0.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
    });
    for down in [true, false] {
        window.run_at(0.1, pointer(bell, Some(down)), |ui| {
            ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
            let _ = ide
                .status_bar
                .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
        });
    }
    let out = window.run_at(0.2, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-a"), true, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-a"), Language::Spanish, None, Default::default());
    });
    find(&out.widgets, "Sin conexión a internet");

    // Sign out (owner -> None) and sign into user-b online: user-b sees no leftover notifications or Back online.
    window.run_at(1.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, None, false, OsConnectivity::Offline, false);
        let _ = ide
            .status_bar
            .show(ui, None, Language::Spanish, None, Default::default());
    });
    let out = window.run_at(2.0, vec![], |ui| {
        ide.update_connectivity_and_alerts(ui, Some("user-b"), false, OsConnectivity::Online, false);
        let _ = ide
            .status_bar
            .show(ui, Some("user-b"), Language::Spanish, None, Default::default());
    });
    find(&out.widgets, "No hay notificaciones");
    assert!(!out.widgets.iter().any(|w| w.text == "Conexión restablecida"));
}
