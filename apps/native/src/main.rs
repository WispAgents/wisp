// no console beside the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if wisp_native::bar::is_first() {
        wisp_native::app().run();
    }
}
