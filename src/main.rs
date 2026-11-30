#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(non_snake_case)]

extern crate HMCLauncher as hmclauncher;

/// Run the launcher and forward its exit status.
fn main() {
    std::process::exit(hmclauncher::run());
}
