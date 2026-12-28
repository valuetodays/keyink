#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    ui::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("KeyInk preferences requires Windows.");
}
