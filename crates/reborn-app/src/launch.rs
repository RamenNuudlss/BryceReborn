//! Starting up: the console it was started from, and where Bryce 3D's files are. None of it is the
//! original's.
//!
//! The folder is REBORN_BRYCE, else the one chosen before (`bryce folder.txt` in the settings
//! folder), else one found beside the program or in the usual places, else the user is asked.

use std::path::{Path, PathBuf};

/// Does this folder hold Bryce 3D?
pub fn holds_bryce(p: &Path) -> bool {
    p.join("Data").is_dir() && (p.join("Bryce 3D.exe").is_file() || p.join("Data").join("docwindow.dat").is_file())
}

/// The folder meant by the one picked: itself, the one above when "Data" itself was picked, or a
/// Bryce 3D folder right inside it.
fn meant(p: &Path) -> Option<PathBuf> {
    let mut tries = vec![p.to_path_buf()];
    tries.extend(p.parent().map(Path::to_path_buf));
    tries.extend(std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    tries.into_iter().find(|p| holds_bryce(p))
}

fn note() -> PathBuf {
    crate::texio::settings_dir().join("bryce folder.txt")
}

pub fn remembered() -> Option<PathBuf> {
    let p = PathBuf::from(std::fs::read_to_string(note()).ok()?.trim());
    holds_bryce(&p).then_some(p)
}

fn remember(p: &Path) {
    std::fs::create_dir_all(crate::texio::settings_dir()).ok();
    std::fs::write(note(), p.display().to_string()).ok();
}

/// Asks for the folder until it is the right one or the user has had enough.
pub fn ask() -> Option<PathBuf> {
    let mut why = "Bryce Reborn needs the files of your Bryce 3D installation and could not find them.";
    loop {
        if !crate::ask("Bryce Reborn", &format!("{why}\n\nChoose the Bryce 3D folder now? It is the one with \"Bryce 3D.exe\" and \"Data\" in it.")) {
            return None;
        }
        match pick_folder("Choose your Bryce 3D folder") {
            Some(p) => match meant(&p) {
                Some(p) => {
                    remember(&p);
                    return Some(p);
                }
                None => why = "There is no Bryce 3D in that folder.",
            },
            None => return None,
        }
    }
}

/// The program has no console of its own; started from one, it writes there.
#[cfg(windows)]
pub fn console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
        fn AttachConsole(process: u32) -> i32;
    }
    // STD_ERROR_HANDLE; something there already is a file or a pipe. ATTACH_PARENT_PROCESS.
    unsafe {
        let h = GetStdHandle(-12i32 as u32);
        if h.is_null() || h as isize == -1 {
            AttachConsole(u32::MAX);
        }
    }
}

#[cfg(not(windows))]
pub fn console() {}

#[cfg(windows)]
fn pick_folder(title: &str) -> Option<PathBuf> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;
    #[repr(C)]
    struct BrowseInfo {
        owner: *mut c_void,
        root: *const c_void,
        shown: *mut u16,
        title: *const u16,
        flags: u32,
        call: *const c_void,
        param: isize,
        image: i32,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHBrowseForFolderW(b: *mut BrowseInfo) -> *mut c_void;
        fn SHGetPathFromIDListW(id: *const c_void, path: *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn OleInitialize(r: *mut c_void) -> i32;
        fn CoTaskMemFree(p: *mut c_void);
    }
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let (mut shown, mut path) = ([0u16; 260], [0u16; 260]);
    // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON
    let mut b = BrowseInfo { owner: std::ptr::null_mut(), root: std::ptr::null(), shown: shown.as_mut_ptr(), title: title.as_ptr(), flags: 0x1 | 0x40 | 0x200, call: std::ptr::null(), param: 0, image: 0 };
    let ok = unsafe {
        OleInitialize(std::ptr::null_mut());
        let id = SHBrowseForFolderW(&mut b);
        if id.is_null() {
            return None;
        }
        let ok = SHGetPathFromIDListW(id, path.as_mut_ptr());
        CoTaskMemFree(id);
        ok
    };
    let n = path.iter().position(|c| *c == 0).unwrap_or(260);
    (ok != 0 && n > 0).then(|| std::ffi::OsString::from_wide(&path[..n]).into())
}

#[cfg(not(windows))]
fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_meant() {
        let dir = std::env::temp_dir().join(format!("reborn-launch-{}", std::process::id()));
        let bryce = dir.join("Bryce 3D");
        std::fs::create_dir_all(bryce.join("Data")).unwrap();
        assert_eq!(meant(&dir), None);
        std::fs::write(bryce.join("Data").join("docwindow.dat"), "").unwrap();
        for p in [dir.clone(), bryce.clone(), bryce.join("Data")] {
            assert_eq!(meant(&p), Some(bryce.clone()));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
