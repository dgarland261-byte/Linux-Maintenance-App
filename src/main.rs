#![cfg_attr(windows, windows_subsystem = "windows")]

mod checks;
mod session;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod winui;

#[cfg(target_os = "linux")]
fn main() -> eframe::Result {
    // SAFETY: geteuid takes no arguments and has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("Run Maintenance as your normal desktop user.");
        std::process::exit(1);
    }
    linux::run()
}

#[cfg(windows)]
fn main() {
    if let Err(err) = winui::run() {
        winui::alert(&format!(
            "Cannot start Maintenance. Use Windows 11 with the x64 Windows App Runtime 1.8 installed.\n\n{err}"
        ));
        std::process::exit(1);
    }
}
