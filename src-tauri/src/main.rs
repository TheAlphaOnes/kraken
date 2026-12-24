// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if !kraken_code_lib::ran_as_bridge() {
        kraken_code_lib::run();
    }
}
