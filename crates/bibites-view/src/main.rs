//! Thin binary entrypoint for `rustibites-view`.

#![forbid(unsafe_code)]
// Portable/release builds are GUI executables: launching the desktop shortcut
// must not flash a console. Debug builds keep the console for tests/logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    bibites_view::run_main();
}
