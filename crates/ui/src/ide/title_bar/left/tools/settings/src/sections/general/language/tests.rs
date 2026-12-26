use super::*;
use egui::epaint::text::{FontData, FontInsert};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

#[test]
fn opening_again_shares_the_lookup_and_retries_a_missing_font() {
    let ctx = Context::default();
    let ui_thread = std::thread::current().id();
    let (request, requests) = mpsc::channel();
    let (reply, replies) = mpsc::channel();
    let replies = Mutex::new(replies);
    let timeout = Duration::from_secs(5);
    let provider = move |req: &FallbackRequest<'_>| {
        request
            .send((std::thread::current().id(), req.family.clone(), req.cluster.to_owned()))
            .unwrap();
        replies.lock().unwrap().recv_timeout(timeout).unwrap()
    };
    app_design::theme::fonts::install_system(&ctx, Arc::new(provider));

    let wait = || {
        let start = Instant::now();
        while matches!(font_state(&ctx), Some(LanguageFont::Loading)) {
            assert!(start.elapsed() < timeout);
            std::thread::yield_now();
        }
    };
    let open = || crate::Settings::open(&ctx, Id::unique("gear"));
    drop(open());
    let (thread, family, _) = requests.recv_timeout(timeout).unwrap();
    assert_ne!(thread, ui_thread);
    assert_eq!(family, FontFamily::Proportional);
    drop(open());
    reply.send(None).unwrap();
    wait();
    assert!(matches!(font_state(&ctx), Some(LanguageFont::Unavailable)));

    drop(open());
    for ch in Language::SimplifiedChinese.text(Text::LanguageName).chars() {
        assert_eq!(requests.recv_timeout(timeout).unwrap().2, ch.to_string());
        reply
            .send(Some(FontInsert {
                name: "test".into(),
                data: FontData::from_static(&[]),
                families: vec![],
            }))
            .unwrap();
    }
    wait();
    drop(open());
    assert!(matches!(font_state(&ctx), Some(LanguageFont::Ready)));
    assert!(requests.try_recv().is_err());
}

#[test]
fn the_language_picker_stays_interactive_until_the_native_name_is_ready() {
    use app_preferences::PreferenceStore;
    use app_window::test_support::{Window, find, pointer};

    let window = Window::new(app_window::MIN_SIZE, 1., 1.);
    let folder = tempfile::tempdir().unwrap();
    let mut store = PreferenceStore::load_from(folder.path().join("settings.json"));
    store.set_effects_muted(true);
    let chinese = Language::SimplifiedChinese;
    let draw = |events, store: &mut PreferenceStore| {
        window.frame(events, |ui| {
            let mut view = View {
                language: Language::English,
                store,
                profile: None,
                motion: app_design::motion::MotionPreference::Reduced,
                updates: false,
            };
            show(ui, &mut view, &mut None);
        })
    };
    for state in [LanguageFont::Loading, LanguageFont::Unavailable] {
        window.context().data_mut(|data| data.insert_temp(font_id(), state));
        let widgets = draw(vec![], &mut store);
        assert!(!widgets.iter().any(|w| w.text == chinese.text(Text::LanguageName)));
        let pos = find(&widgets, chinese.tag()).rect.center();
        draw(pointer(pos, Some(true)), &mut store);
        draw(pointer(pos, Some(false)), &mut store);
        assert_eq!(store.preferences().language, Some(chinese));
        store.set_language(Language::English);
    }
    window
        .context()
        .data_mut(|data| data.insert_temp(font_id(), LanguageFont::Ready));
    find(&draw(vec![], &mut store), chinese.text(Text::LanguageName));
}
