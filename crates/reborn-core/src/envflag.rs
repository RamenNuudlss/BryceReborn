//! The REBORN_* switches, read from the environment once. `std::env::var_os` locks the process
//! environment and, on Windows, asks the OS each time; the wireframe and render code check
//! switches per line and per pixel, and that alone made dragging an object in duck take 400 ms
//! a move (user report: "moving things around is extremely laggy"). Nothing sets these at run
//! time, so a snapshot taken at the first check answers the same.
use std::collections::HashSet;
use std::sync::OnceLock;

static SET: OnceLock<HashSet<String>> = OnceLock::new();

/// Whether the environment variable `name` (a REBORN_* switch) was set when the program started.
pub fn flag(name: &str) -> bool {
    SET.get_or_init(|| std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()).filter(|k| k.starts_with("REBORN_")).collect()).contains(name)
}
