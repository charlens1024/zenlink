//! Shared pieces of the ZenLink window: the backend API (served in this process since the
//! Python sidecar was removed), decoder records, data folders and updates.

use std::path::{Path, PathBuf};

pub mod api;
pub mod nal;
pub mod source;
pub mod stream;
pub mod update;

/// Product name for window titles and messages.
pub const APP_NAME: &str = "ZenLink";

/// Folder name under %APPDATA% and %LOCALAPPDATA% for prefs, settings and the
/// native DLLs. The stable build uses "ZenLink"; the beta never touches it.
pub const DATA_DIR_NAME: &str = "ZenLink-Next";

/// Window log file, in `log_dir()`. The stable build writes zenlink-next.log.
pub const LOG_FILE_NAME: &str = "zenlink-next-v25.log";

/// All logs (window, app windows, backend, crashes): `<data folder>\logs`.
/// The backend (zenlink/paths.py LOG_DIR) uses the same folder.
pub fn log_dir() -> PathBuf {
    match local_data_dir() {
        Some(d) => d.join("logs"),
        None => std::env::temp_dir().join(DATA_DIR_NAME).join("logs"),
    }
}

/// The beta's data folder inside a base folder such as %APPDATA% or %LOCALAPPDATA%.
pub fn data_dir_in(base: &Path) -> PathBuf {
    base.join(DATA_DIR_NAME)
}

/// `%LOCALAPPDATA%\ZenLink-Next`, or the first fallback that accepts a write.
///
/// Callers store native DLLs, platform-tools, driver kits and device lists
/// here, so the folder has to be writable by *this* process.
pub fn local_data_dir() -> Option<PathBuf> {
    static CHOSEN: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    resolve(&CHOSEN, "LOCALAPPDATA")
}

/// `%APPDATA%\ZenLink-Next`, or the first fallback that accepts a write.
/// Settings and favourites live here (they survive a reinstall).
pub fn app_data_dir() -> Option<PathBuf> {
    static CHOSEN: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    resolve(&CHOSEN, "APPDATA")
}

/// Preference order for a data folder: the environment's own folder, then one
/// beside the executable, then %TEMP%. Cached, because every candidate is
/// probed with a real file.
///
/// The fallbacks are not cosmetic. Endpoint protection on some managed PCs
/// refuses a write that crosses volumes (Lenovo Anti-Virus / Huorong does
/// exactly that here), so a portable build running from `F:` or `D:` gets
/// `Access denied (os error 5)` for anything under `%APPDATA%` on `C:`.
/// Without this the window would run with logging and settings silently
/// dead — the app looks fine and forgets every choice on restart.
fn resolve(cache: &'static std::sync::OnceLock<Option<PathBuf>>, env: &str) -> Option<PathBuf> {
    cache
        .get_or_init(|| {
            let mut candidates: Vec<PathBuf> = Vec::with_capacity(3);
            if let Some(base) = std::env::var_os(env) {
                candidates.push(data_dir_in(Path::new(&base)));
            }
            if let Some(dir) = exe_dir() {
                candidates.push(dir.join(DATA_DIR_NAME));
            }
            candidates.push(std::env::temp_dir().join(DATA_DIR_NAME));
            candidates.into_iter().find(|d| dir_accepts_file(d))
        })
        .clone()
}

/// Folder that holds the running executable.
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
}

/// True when `dir` can be created and a file written inside it right now.
pub fn dir_accepts_file(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-probe-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod isolation_tests {
    use super::*;

    #[test]
    fn beta_names_carry_beta() {
        assert_eq!(APP_NAME, "ZenLink");
        assert!(DATA_DIR_NAME.contains("Next"));
        assert!(LOG_FILE_NAME.contains("next-v25"));
        assert_ne!(LOG_FILE_NAME, "zenlink-next.log");
    }

    #[test]
    fn data_dir_is_beta_folder() {
        let base = Path::new("base");
        assert_eq!(data_dir_in(base), base.join("ZenLink-Next"));
        assert_ne!(data_dir_in(base), base.join("ZenLink"));
    }

    #[test]
    fn a_writable_folder_is_accepted() {
        let tmp = std::env::temp_dir().join("zenlink-write-probe-test");
        assert!(dir_accepts_file(&tmp));
        assert!(tmp.is_dir());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

/// Asks Windows to ACK every TCP segment at once on a socket that receives video.
/// Windows holds ACKs up to 200 ms; a sender with Nagle on (iOS) then holds its next small
/// frame until the ACK arrives, so a still or slow-moving screen comes in bursts with gaps of
/// several hundred ms and looks choppy although the frame rate is fine.
#[cfg(windows)]
pub fn quick_ack(s: &impl std::os::windows::io::AsRawSocket) {
    use windows::Win32::Networking::WinSock::{WSAIoctl, SIO_TCP_SET_ACK_FREQUENCY, SOCKET};
    let freq: u32 = 1;
    let mut n = 0u32;
    // SAFETY: a valid socket handle and a 4-byte input buffer that outlives the call.
    let r = unsafe {
        WSAIoctl(
            SOCKET(s.as_raw_socket() as usize),
            SIO_TCP_SET_ACK_FREQUENCY,
            Some(&freq as *const u32 as _),
            4,
            None,
            0,
            &mut n,
            None,
            None,
        )
    };
    if r != 0 {
        log::info!("quick ACK not available on this socket");
    }
}

#[cfg(not(windows))]
pub fn quick_ack<T>(_: &T) {}
