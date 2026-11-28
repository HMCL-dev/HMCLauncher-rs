#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(non_snake_case)]

extern crate HMCLauncher as hmclauncher;

/// Request the high-performance NVIDIA GPU on dual-GPU systems.
#[cfg(windows)]
#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static NvOptimusEnablement: u32 = 1;

/// Request the high-performance AMD GPU on dual-GPU systems.
#[cfg(windows)]
#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

/// Run the launcher and forward its exit status.
fn main() {
    std::process::exit(hmclauncher::run());
}
