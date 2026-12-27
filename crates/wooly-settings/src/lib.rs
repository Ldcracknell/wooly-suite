//! Shared settings persistence, atomic file writes, and appearance preferences for the Wooly app suite.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// Maximum size of `<config_dir>/<app_slug>.log` before it is truncated on the next write (1 MiB).
const MAX_APP_LOG_BYTES: u64 = 1024 * 1024;

static SETTINGS_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static GLOBAL_WRITES_DISABLED: AtomicBool = AtomicBool::new(false);

/// Globally disable or re-enable disk persistence performed via [`GlobalSettingsWriter`].
///
/// Intended for consumer test harnesses that need to suppress writes to user config directories
/// in addition to `#[cfg(not(test))]` guards.
pub fn set_global_writes_disabled(disabled: bool) {
    GLOBAL_WRITES_DISABLED.store(disabled, Ordering::SeqCst);
}

/// Appearance preference stored as `"default"`, `"light"`, or `"dark"`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorTheme {
    #[default]
    System,
    Light,
    Dark,
}

impl ColorTheme {
    /// Parse a stored appearance string (`"light"`, `"dark"`, or `"default"` / anything else → `System`),
    /// matching ASCII case-insensitively after trimming surrounding whitespace.
    pub fn from_storage(s: &str) -> Self {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("light") {
            Self::Light
        } else if trimmed.eq_ignore_ascii_case("dark") {
            Self::Dark
        } else {
            Self::System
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
        Ok(Self::from_storage(&s))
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
    if path.exists() && !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "destination is not a regular file",
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(SETTINGS_FILE);
    let pid = std::process::id();
    let (tmp, file) = {
        const MAX_ATTEMPTS: usize = 64;
        let mut attempts = 0usize;
        loop {
            let n = SETTINGS_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(format!(".{file_name}.wooly-tmp-{pid}-{n}"));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => break (candidate, file),
                Err(err)
                    if err.kind() == std::io::ErrorKind::AlreadyExists
                        && attempts + 1 < MAX_ATTEMPTS =>
                {
                    attempts += 1;
                }
                Err(err) => return Err(err),
            }
        }
    };
    let result = (|mut file: std::fs::File| -> std::io::Result<()> {
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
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
    })(file);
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

fn append_log_line_to_path(path: &Path, message: &str) {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    let truncate = std::fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_APP_LOG_BYTES);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut file) = opts.open(path) {
        use std::io::Write;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{ts}] {message}");
    }
}

/// Append a best-effort diagnostic line prefixed with a Unix epoch second timestamp
/// to `<config_dir>/<app_slug>.log` (and `stderr` in debug builds).
///
/// If the log file exceeds 1 MiB (`1024 * 1024` bytes), it is truncated before writing.
pub fn append_app_log(app_slug: &str, message: &str) {
    #[cfg(debug_assertions)]
    eprintln!("{message}");
    let path = config_dir(app_slug).join(format!("{app_slug}.log"));
    append_log_line_to_path(&path, message);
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
    ///
    /// Applications should call `flush()` explicitly in `eframe::App::on_exit` so pending writes
    /// finish cleanly before process teardown.
    pub fn flush(&self) {
        let mut state = lock_writer_state(&self.shared.state);
        let target = state.submitted;
        while state.completed < target && state.worker_alive {
            state = wait_writer_state(&self.shared.condvar, state);
        }
    }

    /// Block until every write submitted before this call has completed (or failed),
    /// or until `timeout` elapses.
    ///
    /// Returns `true` if all submitted writes finished before the deadline (or the worker exited),
    /// or `false` if waiting timed out.
    pub fn flush_timeout(&self, timeout: Duration) -> bool {
        let deadline = Instant::now().checked_add(timeout);
        let mut state = lock_writer_state(&self.shared.state);
        let target = state.submitted;
        while state.completed < target && state.worker_alive {
            let remaining = match deadline {
                Some(deadline) => match deadline.checked_duration_since(Instant::now()) {
                    Some(rem) if !rem.is_zero() => rem,
                    _ => return false,
                },
                None => {
                    state = wait_writer_state(&self.shared.condvar, state);
                    continue;
                }
            };
            let (next_state, wait_result) = self
                .shared
                .condvar
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = next_state;
            if wait_result.timed_out() && state.completed < target && state.worker_alive {
                return false;
            }
        }
        true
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
            let _ = writer.flush_timeout(Duration::from_secs(2));
        }
    }
}

fn register_static_writer(writer: &'static SettingsWriter) {
    let list = REGISTERED_WRITERS.get_or_init(|| Mutex::new(Vec::new()));
    list.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(writer);
    ATEXIT_REGISTERED.call_once(|| {
        // SAFETY: `flush_all_registered_at_exit` only locks the mutexes and performs a bounded
        // wait for worker threads owned by `'static` writers to finish pending writes; all remain
        // valid at exit.
        let _ = unsafe { atexit(flush_all_registered_at_exit) };
    });
}

/// Lazily-initialized per-app static [`SettingsWriter`] with a bounded best-effort `atexit` flush.
///
/// Applications should still call [`GlobalSettingsWriter::flush`] explicitly inside
/// `eframe::App::on_exit` so pending settings writes complete deterministically before CRT
/// teardown (especially on Windows, where OS teardown may already have terminated worker threads).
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
    ///
    /// No-op while global writes are disabled via [`set_global_writes_disabled`].
    pub fn submit(&'static self, json: String) {
        if GLOBAL_WRITES_DISABLED.load(Ordering::SeqCst) {
            return;
        }
        self.writer().submit(json);
    }

    /// Submit serialized JSON and wait until it completes.
    ///
    /// No-op while global writes are disabled via [`set_global_writes_disabled`].
    pub fn submit_sync(&'static self, json: String) {
        if GLOBAL_WRITES_DISABLED.load(Ordering::SeqCst) {
            return;
        }
        self.writer().submit_and_flush(json);
    }

    /// Block until every write submitted so far has completed (if initialized).
    ///
    /// Applications should call `flush()` explicitly in `eframe::App::on_exit`.
    /// No-op while global writes are disabled via [`set_global_writes_disabled`].
    pub fn flush(&'static self) {
        if GLOBAL_WRITES_DISABLED.load(Ordering::SeqCst) {
            return;
        }
        if let Some(writer) = self.inner.get() {
            writer.flush();
        }
    }

    /// Block until every write submitted so far has completed (if initialized),
    /// or until `timeout` elapses.
    ///
    /// Returns `true` if all submitted writes finished before the deadline (or if the writer
    /// was not initialized or global writes are disabled), or `false` on timeout.
    pub fn flush_timeout(&'static self, timeout: Duration) -> bool {
        if GLOBAL_WRITES_DISABLED.load(Ordering::SeqCst) {
            return true;
        }
        match self.inner.get() {
            Some(writer) => writer.flush_timeout(timeout),
            None => true,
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
    use std::sync::atomic::AtomicUsize;
    use std::sync::Barrier;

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
        assert_eq!(ColorTheme::from_storage("LIGHT"), ColorTheme::Light);
        assert_eq!(ColorTheme::from_storage("DARK"), ColorTheme::Dark);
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
    fn color_theme_from_storage_matches_deserialize_case_insensitively() {
        let cases = [
            ("light", ColorTheme::Light),
            ("LIGHT", ColorTheme::Light),
            ("Light", ColorTheme::Light),
            ("  LiGhT \t\n", ColorTheme::Light),
            ("dark", ColorTheme::Dark),
            ("DARK", ColorTheme::Dark),
            ("Dark", ColorTheme::Dark),
            ("\t dArK  ", ColorTheme::Dark),
            ("default", ColorTheme::System),
            ("DEFAULT", ColorTheme::System),
            ("system", ColorTheme::System),
            ("", ColorTheme::System),
            ("   ", ColorTheme::System),
            ("unknown", ColorTheme::System),
        ];
        for (raw, expected) in cases {
            let from_storage = ColorTheme::from_storage(raw);
            let json = serde_json::to_string(raw).unwrap();
            let deserialized: ColorTheme = serde_json::from_str(&json).unwrap();
            assert_eq!(from_storage, expected, "from_storage mismatch for {raw:?}");
            assert_eq!(
                deserialized, from_storage,
                "Deserialize mismatch for {raw:?}"
            );
        }
    }

    #[test]
    fn atomic_write_creates_replaces_and_rejects_directories() {
        let (dir, path) = temp_settings_path("atomic_direct");
        fs::create_dir_all(&dir).unwrap();

        // Creates a fresh file.
        atomic_write(&path, b"first payload").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first payload");
        assert_eq!(fs::read_dir(&dir).unwrap().flatten().count(), 1);

        // Replaces an existing file atomically without leaving temp files behind.
        atomic_write(&path, b"second payload").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second payload");
        assert_eq!(fs::read_dir(&dir).unwrap().flatten().count(), 1);

        // Rejects directory destinations without removing or corrupting them.
        let subdir = dir.join("nested_dir");
        fs::create_dir_all(&subdir).unwrap();
        let err = atomic_write(&subdir, b"nope").unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(subdir.is_dir());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_log_line_prefixes_timestamp_and_truncates_oversized_file() {
        let (dir, _) = temp_settings_path("app_log");
        let log_path = dir.join("wooly-test.log");

        append_log_line_to_path(&log_path, "first message");
        let content = fs::read_to_string(&log_path).unwrap();
        let line = content.trim_end_matches('\n');
        let rest = line.strip_prefix('[').expect("timestamp opening bracket");
        let (ts_str, msg) = rest.split_once("] ").expect("timestamp closing bracket");
        assert!(!ts_str.is_empty() && ts_str.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(msg, "first message");

        // Oversized log (> 1 MiB) gets truncated before the next write.
        let oversized = vec![b'x'; (MAX_APP_LOG_BYTES as usize) + 64];
        fs::write(&log_path, &oversized).unwrap();
        assert!(fs::metadata(&log_path).unwrap().len() > MAX_APP_LOG_BYTES);

        append_log_line_to_path(&log_path, "after cap");
        let rotated = fs::read_to_string(&log_path).unwrap();
        assert!(rotated.len() < 128);
        assert!(rotated.ends_with("] after cap\n"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_writer_flush_timeout_expires_then_succeeds() {
        let (dir, path) = temp_settings_path("flush_timeout");
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let writer = SettingsWriter::start_with(
            path.clone(),
            Box::new(|_| {}),
            Box::new({
                let entered = Arc::clone(&entered);
                let release = Arc::clone(&release);
                move |p, json| {
                    entered.wait();
                    release.wait();
                    write_settings_bytes("wooly-test", p, json)
                }
            }),
        );

        assert!(writer.flush_timeout(Duration::ZERO));

        writer.submit("{\"timed\":true}".to_string());
        entered.wait();

        assert!(!writer.flush_timeout(Duration::ZERO));
        assert!(!writer.flush_timeout(Duration::from_millis(40)));

        release.wait();
        assert!(writer.flush_timeout(Duration::from_secs(2)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"timed\":true}");
        assert!(writer.flush_timeout(Duration::ZERO));

        drop(writer);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn global_settings_writer_respects_disabled_flag() {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                set_global_writes_disabled(false);
            }
        }
        static DISABLED_TEST_WRITER: GlobalSettingsWriter =
            GlobalSettingsWriter::new("wooly-settings-disabled-test");

        let _guard = ResetGuard;
        set_global_writes_disabled(true);
        DISABLED_TEST_WRITER.submit("{\"ignored\":1}".to_string());
        DISABLED_TEST_WRITER.submit_sync("{\"ignored\":2}".to_string());
        DISABLED_TEST_WRITER.flush();
        assert!(DISABLED_TEST_WRITER.flush_timeout(Duration::from_millis(10)));
        assert!(DISABLED_TEST_WRITER.inner.get().is_none());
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
