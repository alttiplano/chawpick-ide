use super::*;
use crate::ide::status_bar::StatusBar;
use crate::test_support::{Output, Window, find, press};
use app_preferences::RadarPreferences;
use app_radar::{History, Metric, Reading};
use app_window::test_support::pointer;
use egui::{Event, Theme, pos2};
use std::time::{Duration, Instant};

struct Harness {
    window: Window,
    time: f64,
    radar: Radar,
    bar: StatusBar,
    language: Language,
    preferences: RadarPreferences,
    history: History,
}

impl Harness {
    fn new(language: Language) -> Self {
        let mut history = History::default();
        let start = Instant::now();
        for i in 0..=30 {
            history.record(
                start + Duration::from_secs(i * 2),
                [
                    (Metric::Cpu, Reading::Percent(18.4 + (i % 5) as f32)),
                    (Metric::Ram, Reading::Percent(65.5)),
                    (Metric::AppMemory, Reading::Bytes(148_000_000)),
                    (Metric::Gpu, Reading::Percent(24.8)),
                    (Metric::CpuTemperature, Reading::Celsius(41.)),
                    (Metric::Disk, Reading::Bytes(674_000_000_000)),
                    (Metric::Battery, Reading::Percent(87.)),
                    (
                        Metric::Network,
                        Reading::Network {
                            down: 2_200_000.,
                            up: 120_000.,
                        },
                    ),
                ],
            );
        }
        Self {
            time: 0.,
            window: Window::new(crate::MIN_SIZE, 1., 1.),
            radar: Radar::default(),
            bar: StatusBar::default(),
            language,
            preferences: RadarPreferences::default(),
            history,
        }
    }

    fn draw(&mut self, events: Vec<Event>) -> Output {
        self.draw_at(self.time + 1. / 60., events)
    }

    fn draw_at(&mut self, time: f64, events: Vec<Event>) -> Output {
        self.time = time;
        let mut change = None;
        let out = self.window.run_at(time, events, |ui| {
            egui::Panel::top("bar").exact_size(32.).show(ui, |ui| {
                self.radar.button(ui, pos2(24., 16.), self.language);
            });
            let view = RadarView {
                preferences: &self.preferences,
                history: &self.history,
                failed: false,
            };
            self.bar.show(ui, true, self.language, Some(view));
            if let Some(Clicked::SetRadar(value)) = self.radar.overlay(ui, self.language, view, false) {
                change = Some(value);
            }
        });
        if let Some(value) = change {
            self.preferences = value;
        }
        out
    }

    fn click(&mut self, label: &str) -> Output {
        let point = find(&self.draw(vec![]).widgets, label).rect.center();
        self.draw(pointer(point, Some(true)));
        self.draw(pointer(point, Some(false)));
        self.draw(vec![])
    }
}

#[test]
fn pinning_reorders_rows_and_shares_readings_with_the_status_bar() {
    let mut h = Harness::new(Language::Spanish);
    let out = h.click("Radar");
    let cpu = find(&out.widgets, "CPU 18,4 %").rect;
    let ram = find(&out.widgets, "RAM 65,5 %").rect;
    assert!(cpu.right() <= ram.left());
    assert!(ram.right() <= find(&out.widgets, h.language.text(Text::Offline)).rect.left());
    let out = h.click("Fijar Gráficos");
    let graphics = find(&out.widgets, "Desfijar Gráficos");
    assert!(graphics.rect.top() < find(&out.widgets, "Fijar Chawpick IDE").rect.top());
    find(&out.widgets, "Gráficos 24,8 %");
    h.click("Desfijar CPU");
    let out = h.draw(press(Key::Escape));
    assert!(!h.radar.is_open());
    assert!(!out.widgets.iter().any(|w| w.text == "CPU 18,4 %"));
    find(&out.widgets, "RAM 65,5 %");
}

#[test]
fn compact_layout_fits_all_locales_and_the_offline_indicator_survives_overflow() {
    for language in Language::ALL {
        let mut h = Harness::new(language);
        for (size, scale) in [(crate::INITIAL_SIZE, 1.), (crate::MIN_SIZE, 1.5), (crate::MIN_SIZE, 2.)] {
            h.window.resize(size * scale, scale, 1.);
            for theme in [Theme::Light, Theme::Dark] {
                h.window.set_theme(theme);
                h.preferences = RadarPreferences::default();
                let out = h.click(language.text(Text::Radar));
                let name = language.text_with(Text::RadarPin, &[("metric", language.text(Text::RadarBattery))]);
                let battery = find(&out.widgets, &name).rect;
                let offline = find(&out.widgets, language.text(Text::Offline)).rect;
                assert!(h.window.screen().contains_rect(battery));
                assert!(battery.bottom() < offline.top());
                h.preferences.pinned = Metric::ALL.into_iter().collect();
                let output = h.draw(vec![]);
                for widget in &output.widgets {
                    if widget.rect.top() >= offline.top() - 5. && widget.text != language.text(Text::Offline) {
                        assert!(
                            widget.rect.left() >= 26. && widget.rect.right() <= offline.left(),
                            "{widget:?}"
                        );
                    }
                }
                h.draw(pointer(pos2(480., 170.), Some(true)));
                h.draw(pointer(pos2(480., 170.), Some(false)));
                assert!(!h.radar.is_open());
            }
        }
    }
}

#[test]
fn options_clear_and_restore_pins_and_hidden_windows_dismiss_the_popup() {
    let mut h = Harness::new(Language::English);
    h.click("Radar");
    h.click("Radar settings");
    h.click("Show charts");
    assert!(!h.preferences.charts);
    h.click("Unpin all");
    assert!(h.preferences.pinned.is_empty());
    h.click("Restore defaults");
    assert_eq!(h.preferences, RadarPreferences::default());
    h.draw(press(Key::Escape));
    assert!(h.radar.is_open() && h.radar.page == Page::Metrics);
    h.window.set_occluded(true);
    h.draw(vec![]);
    assert!(!h.radar.is_open());
}

#[test]
fn keyboard_can_toggle_a_pin_and_reopen_from_the_trigger() {
    let mut h = Harness::new(Language::English);
    h.click("Radar");
    h.draw(press(Key::Escape));
    h.draw(press(Key::Enter));
    h.draw(vec![]);
    assert!(h.radar.is_open());
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::Enter));
    assert!(!h.preferences.pinned.contains(&Metric::Cpu));
}

#[test]
fn missing_hardware_is_hidden_and_old_pins_can_still_be_removed() {
    let mut h = Harness::new(Language::English);
    h.history.record(
        Instant::now() + Duration::from_secs(62),
        [(Metric::Ram, Reading::Percent(45.))],
    );
    let out = h.click("Radar");
    assert!(!out.widgets.iter().any(|w| w.text == "Pin Battery"));
    h.click("Unpin CPU");
    assert!(!h.preferences.pinned.contains(&Metric::Cpu));
}

#[test]
fn opening_another_tool_closes_radar_and_an_active_modal_blocks_it() {
    use super::super::Tools;
    let window = Window::new(crate::INITIAL_SIZE, 1., 1.);
    let mut tools = Tools::default();
    let mut draw = |events, blocked| {
        let out = window.run(events, |ui| {
            egui::Panel::top("tools").exact_size(32.).show(ui, |ui| {
                tools.show(ui, Language::English);
            });
            let view = RadarView {
                preferences: &RadarPreferences::default(),
                history: &History::default(),
                failed: false,
            };
            tools.radar.overlay(ui, Language::English, view, blocked);
        });
        (out, tools.radar.is_open())
    };
    let mut click = |key, blocked| {
        let center = find(&draw(vec![], blocked).0.widgets, Language::English.text(key))
            .rect
            .center();
        draw(pointer(center, None), blocked);
        draw(pointer(center, Some(true)), blocked);
        draw(pointer(center, Some(false)), blocked).1
    };
    assert!(click(Text::Radar, false));
    assert!(!click(Text::Settings, false));
    assert!(!click(Text::Radar, true));
    assert!(click(Text::Radar, false));
    assert!(!click(Text::QuickMenu, false));
}

#[test]
fn popup_grows_when_the_first_full_sample_arrives_and_after_leaving_options() {
    let mut h = Harness::new(Language::English);
    h.window.resize(crate::INITIAL_SIZE, 1., 1.);
    let full = std::mem::take(&mut h.history);
    h.history.record(
        Instant::now(),
        [
            (Metric::Cpu, Reading::Percent(18.4)),
            (Metric::Ram, Reading::Percent(65.5)),
        ],
    );
    h.click("Radar");
    h.history = full;
    let check = |out: Output| {
        for label in ["CPU", "Battery"] {
            assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == label && item.clip_rect.contains_rect(t.visual_bounding_rect())
            )), "{label} should be fully visible without scrolling");
        }
    };
    check(h.draw(vec![]));
    h.click("Radar settings");
    check(h.click("Back"));
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        h.window.resize(size, 1., 1.);
        h.draw(vec![]);
        check(h.draw(vec![]));
    }
}

#[test]
fn status_readings_use_the_secondary_text_color_in_both_themes() {
    let mut h = Harness::new(Language::English);
    for theme in [Theme::Light, Theme::Dark] {
        h.window.set_theme(theme);
        let muted = app_design::theme::Palette::for_theme(theme).muted;
        let out = h.draw(vec![]);
        for label in ["CPU 18.4 %", "RAM 65.5 %"] {
            assert!(out.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == label && t.galley.job.sections[0].format.color == muted
            )));
        }
    }
}

#[test]
fn dividers_separate_rows_without_underlining_the_last_metric() {
    let mut h = Harness::new(Language::English);
    h.window.resize(crate::INITIAL_SIZE, 1., 1.);
    h.click("Radar");
    for all_pinned in [false, true] {
        if all_pinned {
            h.preferences.pinned = Metric::ALL.into_iter().collect();
        }
        let out = h.draw(vec![]);
        let separators = out
            .shapes
            .iter()
            .filter(|item| {
                matches!(&item.shape,
                    egui::Shape::LineSegment {points,..} if points[0].y==points[1].y &&
                    (points[1].x-points[0].x).abs()==style::WIDTH-28.
                )
            })
            .count();
        assert_eq!(separators, Metric::ALL.len() - 1);
    }
}

#[test]
fn interval_selection_back_and_reset_in_all_languages() {
    for language in Language::ALL {
        for (size, scale, theme) in [
            (crate::MIN_SIZE, 1.5, Theme::Light),
            (crate::INITIAL_SIZE, 1., Theme::Dark),
        ] {
            let mut h = Harness::new(language);
            h.window.resize(size * scale, scale, 1.);
            h.window.set_theme(theme);
            h.click(language.text(Text::Radar));
            h.click(language.text(Text::RadarOptions));
            h.click(language.text(Text::RadarInterval));
            for seconds in ["1", "2", "5"] {
                let name = language.text_with(Text::RadarSeconds, &[("seconds", seconds)]);
                let out = h.click(&name);
                assert!(h.window.screen().contains_rect(find(&out.widgets, &name).rect));
                assert_eq!(h.preferences.interval.seconds().to_string(), seconds);
                assert!(h.radar.interval.is_open());
            }
            h.draw(press(Key::Escape));
            assert_eq!(h.radar.page, Page::Options);
            h.click(language.text(Text::RadarReset));
            assert_eq!(h.preferences, RadarPreferences::default());
            h.click(language.text(Text::RadarInterval));
            h.draw(press(Key::Escape));
            assert_eq!(h.radar.page, Page::Options);
            h.click(language.text(Text::Back));
            assert_eq!(h.radar.page, Page::Metrics);
        }
    }
}

#[test]
fn keyboard_can_choose_an_interval_and_return_one_level_at_a_time() {
    let mut h = Harness::new(Language::English);
    h.click("Radar");
    h.draw(press(Key::Escape));
    h.draw(press(Key::Enter));
    h.draw(vec![]);
    h.draw(press(Key::Enter));
    assert_eq!(h.radar.page, Page::Options);
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::Enter));
    assert!(h.radar.interval.is_open());
    h.draw(vec![]);
    h.draw(press(Key::Enter));
    assert_eq!(h.preferences.interval.seconds(), 1);
    h.draw(press(Key::ArrowDown));
    h.draw(press(Key::Enter));
    assert_eq!(h.preferences.interval.seconds(), 2);
    h.draw(press(Key::ArrowLeft));
    assert!(!h.radar.interval.is_open());
    h.draw(press(Key::ArrowRight));
    assert!(h.radar.interval.is_open());
    for page in [Page::Options, Page::Metrics] {
        h.draw(press(Key::Escape));
        assert_eq!(h.radar.page, page);
        assert!(h.radar.is_open());
    }
}

#[test]
fn interval_hover_allows_crossing_and_closes_only_after_leaving() {
    let mut h = Harness::new(Language::Spanish);
    h.click("Radar");
    let out = h.click(h.language.text(Text::RadarOptions));
    let row = find(&out.widgets, h.language.text(Text::RadarInterval)).rect;
    h.draw_at(1., pointer(row.center(), None));
    h.draw_at(1.179, vec![]);
    assert!(!h.radar.interval.is_open());
    h.draw_at(1.18, vec![]);
    assert!(h.radar.interval.is_open());
    let out = h.draw_at(1.2, vec![]);
    let choice = find(&out.widgets, "5 s").rect;
    assert!(choice.left() > row.right());
    h.draw_at(1.3, pointer(row.right_center() + egui::vec2(8., 0.), None));
    h.draw_at(2., vec![]);
    assert!(h.radar.interval.is_open());
    h.draw_at(2.1, pointer(choice.center(), None));
    h.click("5 s");
    assert_eq!(h.preferences.interval.seconds(), 5);
    let outside = pos2(550., 300.);
    h.draw_at(3., pointer(outside, None));
    h.draw_at(3.199, pointer(row.center(), None));
    h.draw_at(4., vec![]);
    assert!(h.radar.interval.is_open());
    h.draw_at(5., pointer(outside, None));
    h.draw_at(5.199, vec![]);
    assert!(h.radar.interval.is_open());
    h.draw_at(5.2, vec![]);
    assert!(!h.radar.interval.is_open());
    assert!(h.radar.is_open() && h.radar.page == Page::Options);
    h.draw_at(6., pointer(row.center(), None));
    h.draw_at(6.2, vec![]);
    assert!(h.radar.interval.is_open());
    h.draw(press(Key::Escape));
    h.draw_at(7., vec![]);
    assert!(!h.radar.interval.is_open());
}
