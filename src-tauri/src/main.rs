#![cfg_attr(
    all(not(debug_assertions), not(feature = "probe")),
    windows_subsystem = "windows"
)]
mod anki;
mod catalog;
mod desktop;
mod focus;
mod memory;
mod native;
mod persistence;
mod queue;
#[cfg(test)]
mod scene_tests;
mod scenes;
mod service;
mod statistics;
mod study;

fn main() {
    desktop::run();
}
#[cfg(test)]
mod tests;
