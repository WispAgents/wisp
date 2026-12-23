// no console beside the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // a browser has a tab for each, a phone shows the one that's open
    if cfg!(not(desk)) || wisp_native::bar::is_first() {
        wisp_native::app().run();
    }
}
