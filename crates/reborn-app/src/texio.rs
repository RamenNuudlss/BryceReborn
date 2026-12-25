//! Where the program keeps what is the user's.

/// The user's settings folder (%APPDATA%\Bryce Reborn).
pub fn settings_dir() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").or_else(|_| std::env::var("XDG_CONFIG_HOME")).or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.config"))).unwrap_or_else(|_| ".".into());
    std::path::Path::new(&base).join("Bryce Reborn")
}
