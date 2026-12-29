//! Keeps memory low while Hat runs without a window.
//!
//! With `free_memory_on_close`, closing the window destroys the webview, but GTK, WebKit and the graphics drivers stay loaded in
//! this process. On Linux that is most of the remaining memory, so once nothing is being
//! compressed anymore, Hat replaces itself with a fresh copy that starts hidden.

use std::sync::atomic::{AtomicUsize, Ordering};

const RESTARTED_AT_ARG: &str = "--restarted-at=";

static ACTIVE_JOBS: AtomicUsize = AtomicUsize::new(0);

/// Work that a restart must not interrupt, for as long as this is alive.
pub struct Job(());

impl Job {
    pub fn begin() -> Self {
        ACTIVE_JOBS.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        ACTIVE_JOBS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether this process replaced one whose window was closed.
pub fn was_restarted() -> bool {
    std::env::args().any(|arg| arg.starts_with(RESTARTED_AT_ARG))
}

#[cfg(target_os = "linux")]
pub use linux::{init, missed_files, restart_when_idle};

#[cfg(not(target_os = "linux"))]
pub fn init() {}

#[cfg(not(target_os = "linux"))]
pub fn restart_when_idle(_app: &tauri::AppHandle) {}

#[cfg(not(target_os = "linux"))]
pub fn missed_files(_folders: &[String]) -> Vec<std::path::PathBuf> {
    Vec::new()
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{ACTIVE_JOBS, RESTARTED_AT_ARG};
    use log::{error, info};
    use std::collections::HashSet;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::sync::{atomic::Ordering, OnceLock};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tauri::Manager;

    /// Leaves time to reopen the window right away, and for the closing notification to be sent.
    const GRACE_PERIOD: Duration = Duration::from_secs(2);
    const POLLING_INTERVAL: Duration = Duration::from_millis(250);
    /// File timestamps can lag slightly behind the clock. Files this old that the previous
    /// process saw were still being waited on, so it can't have handled them already.
    const TIMESTAMP_MARGIN: Duration = Duration::from_millis(100);

    struct Startup {
        exe: PathBuf,
        /// File descriptors passed on by whatever started Hat, e.g. the AppImage runtime.
        inherited_fds: HashSet<i32>,
    }

    static STARTUP: OnceLock<Startup> = OnceLock::new();

    /// Must run before anything else, while the process still looks like it was started.
    pub fn init() {
        reap_inherited_children();
        // Resolved now because the path is no longer valid once an update replaces the file
        match std::env::current_exe() {
            Ok(exe) => {
                let _ = STARTUP.set(Startup {
                    exe,
                    inherited_fds: open_fds().into_iter().collect(),
                });
            }
            Err(e) => eprintln!("Failed to resolve the current executable: {e}"),
        }
    }

    /// Replaces this process with a hidden one as soon as no work is left, unless the window is
    /// opened again before that.
    pub fn restart_when_idle(app: &tauri::AppHandle) {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(GRACE_PERIOD);
            while !has_window(&app) {
                if ACTIVE_JOBS.load(Ordering::SeqCst) == 0 {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || restart(&handle));
                }
                std::thread::sleep(POLLING_INTERVAL);
            }
        });
    }

    fn has_window(app: &tauri::AppHandle) -> bool {
        app.get_webview_window(crate::window::MAIN_WINDOW).is_some()
    }

    fn restart(app: &tauri::AppHandle) {
        // Taken before the last check, so that a file arriving after it is picked up again
        let restarted_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let Some(startup) = STARTUP.get().filter(|startup| startup.exe.is_file()) else {
            return;
        };
        if has_window(app) || ACTIVE_JOBS.load(Ordering::SeqCst) != 0 {
            return;
        }

        info!("[background] Restarting without a window to free memory");
        // Removes the tray icon and releases the single instance lock
        app.cleanup_before_exit();
        for fd in open_fds() {
            if !startup.inherited_fds.contains(&fd) {
                unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
            }
        }
        let e = std::process::Command::new(&startup.exe)
            .arg(crate::autostart::HIDDEN_ARG)
            .arg(format!("{RESTARTED_AT_ARG}{restarted_at}"))
            .exec();
        // Only reached if it failed, and there is nothing left to go back to
        error!("[background] Failed to restart: {e}");
        std::process::exit(1);
    }

    /// Files that appeared in the watched folders while neither process was watching them.
    pub fn missed_files(folders: &[String]) -> Vec<PathBuf> {
        let Some(since) = restarted_at() else {
            return Vec::new();
        };
        folders
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flat_map(|entries| entries.flatten())
            .filter(|entry| {
                entry.metadata().is_ok_and(|metadata| {
                    // Renaming a finished download only updates its change time
                    let changed = Duration::new(
                        metadata.ctime().max(0) as u64,
                        metadata.ctime_nsec().max(0) as u32,
                    );
                    metadata.is_file() && changed + TIMESTAMP_MARGIN >= since
                })
            })
            .map(|entry| entry.path())
            .collect()
    }

    fn restarted_at() -> Option<Duration> {
        std::env::args()
            .find_map(|arg| arg.strip_prefix(RESTARTED_AT_ARG)?.parse().ok())
            .map(Duration::from_millis)
    }

    fn open_fds() -> Vec<i32> {
        std::fs::read_dir("/proc/self/fd")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .collect()
    }

    /// WebKit's network process outlives the window and stays a child of the restarted process,
    /// which has to collect it once it exits.
    fn reap_inherited_children() {
        let pid = std::process::id();
        let children = std::fs::read_to_string(format!("/proc/self/task/{pid}/children"));
        for child in children.unwrap_or_default().split_whitespace() {
            if let Ok(child) = child.parse::<i32>() {
                std::thread::spawn(move || unsafe {
                    libc::waitpid(child, std::ptr::null_mut(), 0);
                });
            }
        }
    }
}
