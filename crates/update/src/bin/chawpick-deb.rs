#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    app_update::run_deb_helper()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
