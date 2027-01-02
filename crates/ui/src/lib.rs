mod app;
mod ide;
mod onboarding;

#[cfg(test)]
mod test_support;

pub use app::App;
pub use app_window::{INITIAL_SIZE, MIN_SIZE, NATIVE_TITLE_BAR};
pub use ide::TerminalSurface;
