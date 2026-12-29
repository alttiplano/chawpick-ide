mod connectivity;
mod dialog;
mod file_drop;
pub mod frame;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(any(not(target_os = "linux"), test))]
mod reduced_motion;
mod state;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use connectivity::{OsConnectivity, SystemConnectivity};
pub use dialog::show_dialog;
pub use file_drop::{FileDrop, FileDrops};
pub use frame::NATIVE_TITLE_BAR;
#[cfg(target_os = "linux")]
pub use portal::SystemAppearance;
#[cfg(not(target_os = "linux"))]
pub use reduced_motion::SystemAppearance;
pub use state::{INITIAL_SIZE, MIN_SIZE, SetupWindow, WindowState};
