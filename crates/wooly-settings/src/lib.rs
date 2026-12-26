//! Shared settings persistence, atomic file writes, and appearance preferences for the Wooly app suite.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::thread::JoinHandle;

/// Standard filename for per-app user preferences.
pub const SETTINGS_FILE: &str = "settings.json";

/// Suite-wide maximum paths kept in `File → Recent Files` and `settings.json`.
pub const MAX_RECENT_FILES: usize = 5;

/// Suite-wide minimum width for collapsible sidebars (logical px).
pub const SIDEBAR_MIN_W: f32 = 196.0;

/// Suite-wide maximum width for collapsible sidebars (logical px).
pub const SIDEBAR_MAX_W: f32 = 360.0;

/// Suite-wide default left sidebar width (logical px).
pub const DEFAULT_LEFT_SIDEBAR_WIDTH: f32 = 236.0;

/// Suite-wide default right sidebar width (logical px).
pub const DEFAULT_RIGHT_SIDEBAR_WIDTH: f32 = 228.0;

static SETTINGS_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Appearance preference stored as `"default"`, `"light"`, or `"dark"`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorTheme {
    #[default]
    System,
    Light,
    Dark,
}

impl ColorTheme {
    /// Parse a stored appearance string (`"light"`, `"dark"`, or `"default"` / anything else → `System`).
    pub fn from_storage(s: &str) -> Self {
        match s.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    /// Canonical storage representation (`"light"`, `"dark"`, `"default"`).
    pub fn to_storage(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "default",
        }
    }
}

impl Serialize for ColorTheme {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.to_storage())
    }
}

impl<'de> Deserialize<'de> for ColorTheme {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        })
    }
}

/// Platform config directory for an app (`~/.config/<app_slug>` on Unix or `%APPDATA%\<app_slug>` on Windows).
pub fn config_dir(app_slug: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("APPDATA")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let mut h = std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                h.push("AppData");
                h.push("Roaming");
                h
            });
        base.join(app_slug)
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let mut h = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                h.push(".config");
                h
            });
        base.join(app_slug)
    }
}

/// Platform path for an app's `settings.json`.
pub fn settings_path(app_slug: &str) -> PathBuf {
    config_dir(app_slug).join(SETTINGS_FILE)
}

/// Clamp a sidebar width into `[SIDEBAR_MIN_W, SIDEBAR_MAX_W]`, falling back to `default` if non-finite.
pub fn clamp_sidebar_width(width: f32, default: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W)
    } else {
        default.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W)
    }
}

/// Move `path` to the front of `recent` (deduplicated) and truncate to `max`.
pub fn record_recent_path(recent: &mut Vec<PathBuf>, path: PathBuf, max: usize) {
    recent.retain(|p| p != &path);
    recent.insert(0, path);
    recent.truncate(max);
}

/// Deduplicate, optionally filter to existing files, and cap a recent-files list.
pub fn sanitize_recent_paths(
    paths: impl IntoIterator<Item = PathBuf>,
    max: usize,
    require_existing_file: bool,
) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(max);
    for path in paths {
        if path.as_os_str().is_empty() {
            continue;
        }
        if require_existing_file && !path.is_file() {
            continue;
        }
        if !out.contains(&path) {
            out.push(path);
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

/// Atomically write `contents` to `path` via a unique sibling temp file, `sync_all`,
/// regular-file destination check, `rename`, and Unix parent-directory `sync_all`.
pub fn atomic_write(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(SETTINGS_FILE);
    let n = SETTINGS_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{file_name}.wooly-tmp-{}-{n}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        if path.exists() && !path.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "destination is not a regular file",
            ));
        }
        std::fs::rename(&tmp, path)?;
        #[cfg(not(windows))]
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write serialized settings to `path` atomically unless the file already holds identical bytes.
/// Returns `Ok(true)` when the file was written, `Ok(false)` when skipped as unchanged.
pub fn write_settings_bytes(app_slug: &str, path: &Path, json: &str) -> Result<bool, String> {
    if std::fs::read(path).ok().as_deref() == Some(json.as_bytes()) {
        return Ok(false);
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !parent.is_dir() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "{app_slug}: failed to create settings dir {}: {err}",
                    parent.display()
                )
            })?;
        }
    }
    atomic_write(path, json.as_bytes()).map_err(|err| {
        format!(
            "{app_slug}: failed to persist settings to {}: {err}",
            path.display()
        )
    })?;
    Ok(true)
}

/// Append a best-effort diagnostic line to `<config_dir>/<app_slug>.log` (and `stderr` in debug builds).
pub fn append_app_log(app_slug: &str, message: &str) {
    #[cfg(debug_assertions)]
    eprintln!("{message}");
    let path = config_dir(app_slug).join(format!("{app_slug}.log"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

pub type SettingsWriteFn = Box<dyn Fn(&Path, &str) -> Result<bool, String> + Send + Sync>;
pub type SettingsErrorLogger = Box<dyn Fn(&str) + Send + Sync>;

struct WriterState {
    pending: Option<(u64, String)>,
    submitted: u64,
    completed: u64,
    worker_alive: bool,
    shutdown: bool,
}

struct WriterShared {
    path: PathBuf,
    state: Mutex<WriterState>,
    condvar: Condvar,
    write: SettingsWriteFn,
    log_error: SettingsErrorLogger,
}

fn lock_writer_state(mutex: &Mutex<WriterState>) -> std::sync::MutexGuard<'_, WriterState> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn wait_writer_state<'a>(
    condvar: &Condvar,
    guard: std::sync::MutexGuard<'a, WriterState>,
) -> std::sync::MutexGuard<'a, WriterState> {
    condvar
        .wait(guard)
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn settings_writer_loop(shared: Arc<WriterShared>) {
    struct ExitGuard(Arc<WriterShared>);
    impl Drop for ExitGuard {
        fn drop(&mut self) {
            let mut state = lock_writer_state(&self.0.state);
            state.worker_alive = false;
            self.0.condvar.notify_all();
        }
    }
    let _exit_guard = ExitGuard(Arc::clone(&shared));
    loop {
        let (generation, json) = {
            let mut state = lock_writer_state(&shared.state);
            loop {
                if let Some(job) = state.pending.take() {
                    break job;
                }
                if state.shutdown {
                    return;
                }
                state = wait_writer_state(&shared.condvar, state);
            }
        };
        if let Err(message) = (shared.write)(&shared.path, &json) {
            (shared.log_error)(&message);
        }
        let mut state = lock_writer_state(&shared.state);
        state.completed = state.completed.max(generation);
        shared.condvar.notify_all();
    }
}

/// Background settings writer that coalesces rapid updates to the latest pending write.
pub struct SettingsWriter {
    shared: Arc<WriterShared>,
    worker: Option<JoinHandle<()>>,
}

impl SettingsWriter {
    /// Start a background writer targeting `path` using [`write_settings_bytes`].
    pub fn start(app_slug: &'static str, path: PathBuf, log_error: SettingsErrorLogger) -> Self {
        Self::start_with(
            path,
            log_error,
            Box::new(move |p, json| write_settings_bytes(app_slug, p, json)),
        )
    }

    /// Start a background writer for `app_slug`'s platform settings file and log file.
    pub fn start_for_app(app_slug: &'static str) -> Self {
        Self::start(
            app_slug,
            settings_path(app_slug),
            Box::new(move |msg| append_app_log(app_slug, msg)),
        )
    }

    /// Start a background writer with custom write and error-logging callbacks (useful in tests).
    pub fn start_with(path: PathBuf, log_error: SettingsErrorLogger, write: SettingsWriteFn) -> Self {
        let shared = Arc::new(WriterShared {
            path,
            state: Mutex::new(WriterState {
                pending: None,
                submitted: 0,
                completed: 0,
                worker_alive: true,
                shutdown: false,
            }),
            condvar: Condvar::new(),
            write,
            log_error,
        });
        let worker = std::thread::Builder::new()
            .name("settings-writer".to_string())
            .spawn({
                let shared = Arc::clone(&shared);
                move || settings_writer_loop(shared)
            })
            .ok();
        if worker.is_none() {
            lock_writer_state(&shared.state).worker_alive = false;
        }
        Self { shared, worker }
    }

    /// Queue `json` for writing, replacing any pending write that has not started yet.
    pub fn submit(&self, json: String) {
        let mut state = lock_writer_state(&self.shared.state);
        if !state.worker_alive {
            drop(state);
            if let Err(message) = (self.shared.write)(&self.shared.path, &json) {
                (self.shared.log_error)(&message);
            }
            return;
        }
        state.submitted += 1;
        let generation = state.submitted;
        state.pending = Some((generation, json));
        self.shared.condvar.notify_all();
    }

    /// Queue `json` and block until it has been written (or failed).
    pub fn submit_and_flush(&self, json: String) {
        self.submit(json);
        self.flush();
    }

    /// Block until every write submitted before this call has completed (or failed).
    pub fn flush(&self) {
        let mut state = lock_writer_state(&self.shared.state);
        let target = state.submitted;
        while state.completed < target && state.worker_alive {
            state = wait_writer_state(&self.shared.condvar, state);
        }
    }
}

impl Drop for SettingsWriter {
    fn drop(&mut self) {
        {
            let mut state = lock_writer_state(&self.shared.state);
            state.shutdown = true;
            self.shared.condvar.notify_all();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

static REGISTERED_WRITERS: OnceLock<Mutex<Vec<&'static SettingsWriter>>> = OnceLock::new();
static ATEXIT_REGISTERED: Once = Once::new();

extern "C" {
    fn atexit(callback: extern "C" fn()) -> i32;
}

extern "C" fn flush_all_registered_at_exit() {
    if let Some(list) = REGISTERED_WRITERS.get() {
        let writers: Vec<&'static SettingsWriter> = {
            let guard = list
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.clone()
        };
        for writer in writers {
            writer.flush();
        }
    }
}

fn register_static_writer(writer: &'static SettingsWriter) {
    let list = REGISTERED_WRITERS.get_or_init(|| Mutex::new(Vec::new()));
    list.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(writer);
    ATEXIT_REGISTERED.call_once(|| {
        // SAFETY: `flush_all_registered_at_exit` only locks the mutexes and waits for worker
        // threads owned by `'static` writers to finish pending writes; all remain valid at exit.
        let _ = unsafe { atexit(flush_all_registered_at_exit) };
    });
}

/// Lazily-initialized per-app static [`SettingsWriter`] that automatically flushes via `atexit`.
pub struct GlobalSettingsWriter {
    app_slug: &'static str,
    inner: OnceLock<SettingsWriter>,
}

impl GlobalSettingsWriter {
    /// Declare a static settings writer for `app_slug` (e.g. `"wooly-paint"`, `"wooly-docs"`).
    pub const fn new(app_slug: &'static str) -> Self {
        Self {
            app_slug,
            inner: OnceLock::new(),
        }
    }

    pub fn app_slug(&self) -> &'static str {
        self.app_slug
    }

    fn writer(&'static self) -> &'static SettingsWriter {
        let mut newly_created = false;
        let writer = self.inner.get_or_init(|| {
            newly_created = true;
            SettingsWriter::start_for_app(self.app_slug)
        });
        if newly_created {
            register_static_writer(writer);
        }
        writer
    }

    /// Submit serialized JSON for coalesced background persistence.
    pub fn submit(&'static self, json: String) {
        self.writer().submit(json);
    }

    /// Submit serialized JSON and wait until it completes.
    pub fn submit_sync(&'static self, json: String) {
        self.writer().submit_and_flush(json);
    }

    /// Block until every write submitted so far has completed (if initialized).
    pub fn flush(&'static self) {
        if let Some(writer) = self.inner.get() {
            writer.flush();
        }
    }

    /// Log a serialization or settings error to `<config_dir>/<app_slug>.log`.
    pub fn log_error(&self, message: &str) {
        append_app_log(self.app_slug, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Barrier;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn temp_settings_path(name: &str) -> (PathBuf, PathBuf) {
        let n = SETTINGS_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "wooly_settings_{name}_{}_{}_{n}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join(SETTINGS_FILE);
        (dir, path)
    }

    #[test]
    fn color_theme_storage_and_serde_roundtrip() {
        assert_eq!(ColorTheme::from_storage("light"), ColorTheme::Light);
        assert_eq!(ColorTheme::from_storage("dark"), ColorTheme::Dark);
        assert_eq!(ColorTheme::from_storage("default"), ColorTheme::System);
        assert_eq!(ColorTheme::from_storage("  dark  "), ColorTheme::Dark);
        assert_eq!(ColorTheme::from_storage(""), ColorTheme::System);
        assert_eq!(ColorTheme::from_storage("LIGHT"), ColorTheme::System);
        assert_eq!(ColorTheme::from_storage("unknown"), ColorTheme::System);
        assert_eq!(ColorTheme::Light.to_storage(), "light");
        assert_eq!(ColorTheme::Dark.to_storage(), "dark");
        assert_eq!(ColorTheme::System.to_storage(), "default");

        assert_eq!(
            serde_json::to_string(&ColorTheme::System).unwrap(),
            "\"default\""
        );
        assert_eq!(
            serde_json::from_str::<ColorTheme>("\"DARK\"").unwrap(),
            ColorTheme::Dark
        );
        assert_eq!(
            serde_json::from_str::<ColorTheme>("\"light\"").unwrap(),
            ColorTheme::Light
        );
        assert_eq!(
            serde_json::from_str::<ColorTheme>("\"anything\"").unwrap(),
            ColorTheme::System
        );
    }

    #[test]
    fn write_settings_bytes_atomic_skips_identical_and_rejects_dir() {
        let (dir, path) = temp_settings_path("atomic");
        assert!(write_settings_bytes("wooly-test", &path, "{\"a\":1}").unwrap());
        assert!(!write_settings_bytes("wooly-test", &path, "{\"a\":1}").unwrap());
        assert!(write_settings_bytes("wooly-test", &path, "{\"a\":2}").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        let entries: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(entries.len(), 1);
        let _ = fs::remove_dir_all(&dir);

        let (dir2, path2) = temp_settings_path("dir_dest");
        fs::create_dir_all(&path2).unwrap();
        assert!(write_settings_bytes("wooly-test", &path2, "{}").is_err());
        assert!(path2.is_dir());
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn sidebar_clamp_and_recent_helpers() {
        assert_eq!(clamp_sidebar_width(10.0, 236.0), SIDEBAR_MIN_W);
        assert_eq!(clamp_sidebar_width(999.0, 236.0), SIDEBAR_MAX_W);
        assert_eq!(clamp_sidebar_width(f32::NAN, 236.0), 236.0);
        assert_eq!(clamp_sidebar_width(250.0, 236.0), 250.0);

        let mut recent = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        record_recent_path(&mut recent, PathBuf::from("/b"), 2);
        assert_eq!(recent, vec![PathBuf::from("/b"), PathBuf::from("/a")]);
        record_recent_path(&mut recent, PathBuf::from("/c"), 2);
        assert_eq!(recent, vec![PathBuf::from("/c"), PathBuf::from("/b")]);

        let clean = sanitize_recent_paths(
            [
                PathBuf::from(""),
                PathBuf::from("/a"),
                PathBuf::from("/b"),
                PathBuf::from("/a"),
                PathBuf::from("/c"),
            ],
            2,
            false,
        );
        assert_eq!(clean, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }

    #[test]
    fn settings_writer_coalesces_rapid_submissions_and_flushes() {
        let (dir, path) = temp_settings_path("coalesce");
        let calls = Arc::new(AtomicUsize::new(0));
        let first_entered = Arc::new(Barrier::new(2));
        let release_first = Arc::new(Barrier::new(2));
        let blocked_once = Arc::new(AtomicBool::new(false));

        let writer = SettingsWriter::start_with(
            path.clone(),
            Box::new(|_| {}),
            Box::new({
                let calls = Arc::clone(&calls);
                let first_entered = Arc::clone(&first_entered);
                let release_first = Arc::clone(&release_first);
                let blocked_once = Arc::clone(&blocked_once);
                move |p, json| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    if !blocked_once.swap(true, Ordering::SeqCst) {
                        first_entered.wait();
                        release_first.wait();
                    }
                    write_settings_bytes("wooly-test", p, json)
                }
            }),
        );

        writer.submit("{\"v\":1}".to_string());
        first_entered.wait();
        for v in 2..=20 {
            writer.submit(format!("{{\"v\":{v}}}"));
        }
        release_first.wait();
        writer.flush();

        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"v\":20}");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(writer);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_writer_submit_does_not_block_caller() {
        let (dir, path) = temp_settings_path("nonblocking");
        let started = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let writer = SettingsWriter::start_with(
            path.clone(),
            Box::new(|_| {}),
            Box::new({
                let started = Arc::clone(&started);
                let release = Arc::clone(&release);
                move |p, json| {
                    started.wait();
                    release.wait();
                    write_settings_bytes("wooly-test", p, json)
                }
            }),
        );

        let t0 = Instant::now();
        writer.submit("{\"ok\":true}".to_string());
        assert!(t0.elapsed() < Duration::from_secs(1));
        started.wait();
        release.wait();
        writer.flush();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"ok\":true}");
        drop(writer);
        let _ = fs::remove_dir_all(&dir);
    }
}
