// No console window for the GUI; the CLI attaches to the caller's console.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod cli;
mod config;
mod controller;
#[cfg(target_os = "linux")]
mod dbus;
mod dim;
mod hw;
mod json;
mod levels;
mod lid;
#[cfg(target_os = "macos")]
mod macos;
// The platform-independent part of the macOS backends, tested everywhere.
#[cfg(all(test, not(target_os = "macos")))]
#[path = "macos/logic.rs"]
mod macos_logic;
mod package;
mod runtime;
mod settings;
mod ui;
#[cfg(windows)]
mod win32;

use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    // GApplication's own options (Linux, e.g. --gapplication-service from D-Bus activation).
    let gapplication_arg = cfg!(target_os = "linux") && argv.iter().skip(1).all(|a| a.starts_with("--gapplication"));
    if argv.len() > 1 && !gapplication_arg {
        #[cfg(windows)]
        win32::attach_parent_console();
        return cli::run(&argv);
    }
    #[cfg(target_os = "linux")]
    glib::set_application_name(config::APP_NAME);
    app::run(argv)
}
