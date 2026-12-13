#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    getcontext_lib::run();
}
