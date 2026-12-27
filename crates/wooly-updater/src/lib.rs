//! Shared GitHub Releases self-updater (Linux x86_64 tarball, Windows x86_64 zip) with SHA-256 verification.

use anyhow::{bail, Context, Result};
#[cfg(any(target_os = "linux", test))]
use flate2::read::GzDecoder;
pub use semver::Version;
use serde::Deserialize;
use std::borrow::Cow;
use std::ffi::OsString;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
use std::io::Cursor;
use std::io::Read;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(any(unix, windows))]
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;
#[cfg(any(target_os = "linux", test))]
use tar::Archive;

const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_METADATA_TIMEOUT: Duration = Duration::from_secs(30);
const HTTP_ASSET_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_METADATA_BYTES: u64 = 2 * 1024 * 1024;
const MAX_UPDATE_DOWNLOAD_BYTES: u64 = 150 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 64 * 1024;
const MAX_REDIRECTS: usize = 5;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
const MAX_EXTRACTED_BINARY_BYTES: u64 = 300 * 1024 * 1024;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
const COPY_BUFFER_BYTES: usize = 64 * 1024;
#[cfg(any(windows, test))]
const WINDOWS_WAIT_RETRIES: u32 = 60;

/// Per-application identity and GitHub release coordinates for the self-updater.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateConfig {
    /// App slug used for config/state log directories and temp filenames (e.g. `"wooly-paint"`).
    pub app_slug: String,
    /// Binary stem on Unix (`"wooly-paint"`) — `.exe` is appended automatically on Windows.
    pub bin_name: String,
    /// GitHub `owner/repo` slug (e.g. `"Ldcracknell/wooly-paint"`).
    pub repo_slug: String,
    /// Semver of the currently running executable.
    pub current_version: Version,
}

impl UpdateConfig {
    pub fn new(
        app_slug: impl Into<String>,
        bin_name: impl Into<String>,
        repo_slug: impl Into<String>,
        current_version: Version,
    ) -> Self {
        Self {
            app_slug: app_slug.into(),
            bin_name: bin_name.into(),
            repo_slug: repo_slug.into(),
            current_version,
        }
    }

    /// HTTP `User-Agent` header sent to GitHub API and release asset downloads.
    pub fn user_agent(&self) -> String {
        format!("{}/{}", self.app_slug, self.current_version)
    }

    /// Expected executable filename inside a Windows release `.zip`.
    pub fn windows_bin_name(&self) -> String {
        if self.bin_name.to_ascii_lowercase().ends_with(".exe") {
            self.bin_name.clone()
        } else {
            format!("{}.exe", self.bin_name)
        }
    }

    /// Filename inside `%TEMP%` used to record a failed Windows self-update replacement.
    pub fn windows_update_log_name(&self) -> String {
        format!("{}-update.log", self.app_slug)
    }
}

/// Parse an application's `CARGO_PKG_VERSION` string into a [`Version`].
pub fn parse_packaged_version(version: &str) -> Version {
    Version::parse(version).expect("CARGO_PKG_VERSION must be valid semver")
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Latest release info when a newer semver is published than this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: Version,
    pub tag_name: String,
    pub release_page_url: String,
    pub download_url: String,
    pub asset_name: String,
    pub checksum_url: Option<String>,
}

/// Outcome of comparing this build to GitHub's latest release.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateCheckResult {
    UpdateAvailable(UpdateInfo),
    /// A newer release exists, but automatic self-update is unsupported on this platform
    /// or no matching self-update asset is published for this target.
    ManualUpdateAvailable {
        version: Version,
        tag_name: String,
        release_page_url: String,
    },
    /// This build matches or is newer than the latest GitHub release tag.
    UpToDate {
        /// Installed package semver (`config.current_version`).
        version: Version,
    },
}

/// Result of staging a downloaded update. The UI thread should persist settings and exit
/// (or spawn a relaunch helper, then exit) rather than having the updater kill the process.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateApplyResult {
    /// New binary is in place. Caller should save settings, spawn a relaunch helper, and exit.
    ReadyToRelaunch { exe: PathBuf, args: Vec<OsString> },
    /// Windows helper is waiting for this process to exit before replacing the locked `.exe`.
    ExitForWindowsReplace,
}

fn parse_release_version(tag: &str) -> Result<Version> {
    let s = tag.strip_prefix('v').unwrap_or(tag);
    Version::parse(s).with_context(|| format!("invalid release tag {tag:?}"))
}

fn pick_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        assets.iter().find(|a| {
            a.name.ends_with(".tar.gz")
                && a.name.contains("linux-arch")
                && a.name.contains("x86_64")
        })
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        assets.iter().find(|a| {
            a.name.ends_with(".zip") && a.name.contains("windows") && a.name.contains("x86_64")
        })
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        let _ = assets;
        None
    }
}

fn asset_matches_version(asset_name: &str, version: &Version) -> bool {
    asset_name.contains(&format!("-{version}-"))
}

#[cfg(any(all(target_os = "linux", target_arch = "x86_64"), test))]
fn os_release_is_arch_like(text: &str) -> bool {
    let mut id = "";
    let mut id_like = "";
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("ID=") {
            id = value.trim().trim_matches('"');
        } else if let Some(value) = line.strip_prefix("ID_LIKE=") {
            id_like = value.trim().trim_matches('"');
        }
    }
    id.eq_ignore_ascii_case("arch")
        || id_like
            .split_whitespace()
            .any(|part| part.eq_ignore_ascii_case("arch"))
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn linux_asset_compatible() -> bool {
    std::fs::read_to_string("/etc/os-release")
        .map(|text| os_release_is_arch_like(&text))
        .unwrap_or(false)
}

fn platform_supports_self_update() -> bool {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        linux_asset_compatible()
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        true
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        false
    }
}

fn pick_checksum_asset<'a>(assets: &'a [GhAsset], asset_name: &str) -> Option<&'a GhAsset> {
    let sidecar = format!("{asset_name}.sha256");
    let mut fallback = None;
    for asset in assets {
        if asset.name.eq_ignore_ascii_case(&sidecar) {
            return Some(asset);
        }
        if fallback.is_none()
            && (asset.name.eq_ignore_ascii_case("sha256sums.txt")
                || asset.name.eq_ignore_ascii_case("sha256sums"))
        {
            fallback = Some(asset);
        }
    }
    fallback
}

fn classify_release(
    config: &UpdateConfig,
    release: GhRelease,
    can_self_update: bool,
) -> Result<UpdateCheckResult> {
    let remote_ver = parse_release_version(&release.tag_name)?;
    let current = config.current_version.clone();
    if remote_ver <= current {
        return Ok(UpdateCheckResult::UpToDate { version: current });
    }

    let asset = if can_self_update {
        pick_asset(&release.assets)
    } else {
        None
    };

    let Some(asset) = asset else {
        return Ok(UpdateCheckResult::ManualUpdateAvailable {
            version: remote_ver,
            tag_name: release.tag_name,
            release_page_url: release.html_url,
        });
    };

    if !asset_matches_version(&asset.name, &remote_ver) {
        bail!(
            "release {} asset {:?} does not match the release version",
            release.tag_name,
            asset.name
        );
    }
    if !allowed_external_url(&asset.browser_download_url) {
        bail!(
            "release {} asset {:?} has non-HTTPS download URL: {:?}",
            release.tag_name,
            asset.name,
            asset.browser_download_url
        );
    }
    let checksum_url = pick_checksum_asset(&release.assets, &asset.name)
        .map(|a| a.browser_download_url.clone())
        .with_context(|| {
            format!(
                "release {} has no SHA-256 checksum asset for {}",
                release.tag_name, asset.name
            )
        })?;
    if !allowed_external_url(&checksum_url) {
        bail!(
            "release {} checksum asset for {} has non-HTTPS download URL: {:?}",
            release.tag_name,
            asset.name,
            checksum_url
        );
    }

    Ok(UpdateCheckResult::UpdateAvailable(UpdateInfo {
        version: remote_ver,
        tag_name: release.tag_name,
        release_page_url: release.html_url,
        download_url: asset.browser_download_url.clone(),
        asset_name: asset.name.clone(),
        checksum_url: Some(checksum_url),
    }))
}

/// `GET /repos/{repo_slug}/releases/latest` and compare the published semver against
/// `config.current_version`. Returns [`UpdateCheckResult::ManualUpdateAvailable`] when a
/// newer release exists but self-update is unsupported on this platform or no matching
/// release asset is available.
pub fn check_for_update(config: &UpdateConfig) -> Result<Option<UpdateCheckResult>> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        config.repo_slug
    );
    let mut response = http_agent()
        .get(&url)
        .header("User-Agent", &config.user_agent())
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .config()
        .timeout_global(Some(HTTP_METADATA_TIMEOUT))
        .build()
        .call()
        .context("GitHub API request failed")?;
    let content_length = content_length_header(&response);
    if let Some(n) = content_length {
        if n > MAX_METADATA_BYTES {
            bail!(
                "GitHub release metadata Content-Length {n} exceeds size cap of {MAX_METADATA_BYTES} bytes"
            );
        }
    }
    let body = read_with_size_cap(
        response.body_mut().as_reader(),
        MAX_METADATA_BYTES,
        content_length,
    )
    .context("read GitHub release JSON")?;
    let release: GhRelease = serde_json::from_slice(&body).context("parse GitHub release JSON")?;

    Ok(Some(classify_release(
        config,
        release,
        platform_supports_self_update(),
    )?))
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(MAX_REDIRECTS as u32)
                .timeout_connect(Some(HTTP_CONNECT_TIMEOUT))
                .timeout_global(Some(HTTP_ASSET_TIMEOUT))
                .user_agent(concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION")))
                .build(),
        )
    });
    &AGENT
}

fn content_length_header<T>(response: &ureq::http::Response<T>) -> Option<u64> {
    response
        .headers()
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
}

fn read_with_size_cap(mut reader: impl Read, cap: u64, hint: Option<u64>) -> Result<Vec<u8>> {
    let capacity = hint.unwrap_or(0).min(cap).min(usize::MAX as u64) as usize;
    let mut buf = Vec::with_capacity(capacity);
    let mut limited = reader.by_ref().take(cap.saturating_add(1));
    limited
        .read_to_end(&mut buf)
        .context("read release asset")?;
    if buf.len() as u64 > cap {
        bail!("release asset exceeds download size cap of {cap} bytes");
    }
    Ok(buf)
}

#[derive(Clone, Copy)]
enum HttpsPolicy {
    /// Enforce `https://` on the initial URL and every redirect target.
    EnforceAll,
    /// Allow loopback `http://` for unit tests (still blocks `https://` -> `http://` downgrades).
    #[cfg(test)]
    AllowHttpForTest,
    /// Allow loopback `http://` on the initial URL, but require `https://` on all redirects.
    #[cfg(test)]
    EnforceRedirectsForTest,
}

impl HttpsPolicy {
    fn require_https_initial(self) -> bool {
        matches!(self, Self::EnforceAll)
    }

    fn require_https_redirects(self) -> bool {
        match self {
            Self::EnforceAll => true,
            #[cfg(test)]
            Self::EnforceRedirectsForTest => true,
            #[cfg(test)]
            Self::AllowHttpForTest => false,
        }
    }
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn has_uri_scheme(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if b == b':' {
            return Some(&s[..i]);
        }
        if !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
            return None;
        }
    }
    None
}

fn normalize_url_path(path: &str) -> String {
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut segments: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut out = String::from("/");
    out.push_str(&segments.join("/"));
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}

fn resolve_redirect_url(current_url: &str, location: &str, require_https: bool) -> Result<String> {
    let location = location.trim();
    if location.is_empty() || location.bytes().any(|b| b.is_ascii_control()) {
        bail!("redirect response has invalid Location header");
    }
    let location = location.split('#').next().unwrap_or(location);
    if location.is_empty() {
        bail!("redirect response has empty Location target");
    }

    let base: ureq::http::Uri = current_url
        .parse()
        .with_context(|| format!("invalid current download URL {current_url:?}"))?;
    let base_scheme = base
        .scheme_str()
        .context("current download URL missing scheme")?;
    let base_authority = base
        .authority()
        .context("current download URL missing authority")?
        .as_str();
    let enforce_https = require_https || base_scheme.eq_ignore_ascii_case("https");

    let resolved = if let Some(scheme) = has_uri_scheme(location) {
        let rest = &location[scheme.len()..];
        if !rest.starts_with("://") {
            bail!("refusing unsupported redirect URL: {location:?}");
        }
        let lower_scheme = scheme.to_ascii_lowercase();
        if enforce_https {
            if lower_scheme != "https" {
                bail!("refusing non-HTTPS redirect target: {location:?}");
            }
        } else if lower_scheme != "https" && lower_scheme != "http" {
            bail!("refusing unsupported redirect scheme in {location:?}");
        }
        format!("{lower_scheme}{rest}")
    } else if location.starts_with("//") {
        format!("{base_scheme}:{location}")
    } else if location.starts_with('/') {
        format!("{base_scheme}://{base_authority}{location}")
    } else if location.starts_with('?') {
        format!("{base_scheme}://{base_authority}{}{location}", base.path())
    } else {
        let base_path = base.path();
        let dir_prefix = match base_path.rfind('/') {
            Some(idx) => &base_path[..=idx],
            None => "/",
        };
        let (rel_path, query) = match location.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (location, None),
        };
        let merged = normalize_url_path(&format!("{dir_prefix}{rel_path}"));
        match query {
            Some(q) => format!("{base_scheme}://{base_authority}{merged}?{q}"),
            None => format!("{base_scheme}://{base_authority}{merged}"),
        }
    };

    let parsed: ureq::http::Uri = resolved
        .parse()
        .with_context(|| format!("invalid redirect target URL {resolved:?}"))?;
    if parsed.scheme_str().is_none() || parsed.authority().is_none_or(|a| a.host().is_empty()) {
        bail!("redirect target URL missing host: {resolved:?}");
    }
    if enforce_https && !allowed_external_url(&resolved) {
        bail!("refusing non-HTTPS redirect target: {resolved:?}");
    }
    Ok(resolved)
}

fn download_bytes(url: &str, user_agent: &str) -> Result<Vec<u8>> {
    download_bytes_https(url, user_agent, MAX_UPDATE_DOWNLOAD_BYTES, HTTP_ASSET_TIMEOUT)
}

fn download_bytes_https(
    url: &str,
    user_agent: &str,
    cap: u64,
    timeout: Duration,
) -> Result<Vec<u8>> {
    download_bytes_with_policy(
        http_agent(),
        url,
        user_agent,
        cap,
        timeout,
        HttpsPolicy::EnforceAll,
    )
}

#[cfg(test)]
fn download_bytes_capped_with_agent(
    agent: &ureq::Agent,
    url: &str,
    user_agent: &str,
    cap: u64,
    timeout: Duration,
) -> Result<Vec<u8>> {
    download_bytes_with_policy(
        agent,
        url,
        user_agent,
        cap,
        timeout,
        HttpsPolicy::AllowHttpForTest,
    )
}

fn download_bytes_with_policy(
    agent: &ureq::Agent,
    url: &str,
    user_agent: &str,
    cap: u64,
    timeout: Duration,
    policy: HttpsPolicy,
) -> Result<Vec<u8>> {
    if policy.require_https_initial() && !allowed_external_url(url) {
        bail!("refusing non-HTTPS download URL: {url:?}");
    }
    let deadline = std::time::Instant::now() + timeout;
    let mut current_url = url.to_string();

    for redirect_count in 0..=MAX_REDIRECTS {
        let remaining = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|d| !d.is_zero())
            .context("download timed out")?;
        let mut response = agent
            .get(&current_url)
            .header("User-Agent", user_agent)
            .header("Accept", "application/octet-stream")
            .config()
            .max_redirects(0)
            .timeout_global(Some(remaining))
            .build()
            .call()
            .context("download release asset")?;

        let status = response.status().as_u16();
        if is_redirect_status(status) {
            if redirect_count >= MAX_REDIRECTS {
                bail!("download exceeded maximum of {MAX_REDIRECTS} redirects");
            }
            let location = response
                .headers()
                .get("Location")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .context("redirect response missing Location header")?;
            current_url =
                resolve_redirect_url(&current_url, location, policy.require_https_redirects())?;
            drop(response);
            continue;
        }

        if !(200..300).contains(&status) {
            bail!("unexpected HTTP status {status} downloading release asset");
        }

        let content_length = content_length_header(&response);
        if let Some(n) = content_length {
            if n > cap {
                bail!("release asset Content-Length {n} exceeds download size cap of {cap} bytes");
            }
        }
        return read_with_size_cap(response.body_mut().as_reader(), cap, content_length);
    }

    bail!("download exceeded maximum of {MAX_REDIRECTS} redirects")
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let digest = ring::digest::digest(&ring::digest::SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
fn sha256_hex(data: &[u8]) -> String {
    hex_lower(&sha256_bytes(data))
}

fn parse_sha256_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, chunk) in s.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let hi = (chunk[0] as char).to_digit(16)?;
        let lo = (chunk[1] as char).to_digit(16)?;
        out[i] = ((hi << 4) | lo) as u8;
    }
    Some(out)
}

fn normalize_slashes(s: &str) -> Cow<'_, str> {
    if s.contains('\\') {
        Cow::Owned(s.replace('\\', "/"))
    } else {
        Cow::Borrowed(s)
    }
}

fn parse_expected_sha256(text: &str, asset_name: &str) -> Result<[u8; 32]> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let first = lines.next();
    let second = lines.next();
    if let Some(line) = first {
        if second.is_none() {
            if let Some(digest) = parse_sha256_hex(line) {
                return Ok(digest);
            }
        }
    }
    let want = normalize_slashes(asset_name);
    let want_base = Path::new(&*want)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(asset_name);
    for line in first.into_iter().chain(second).chain(lines) {
        let Some((digest, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let Some(digest) = parse_sha256_hex(digest) else {
            continue;
        };
        let name = rest
            .trim_start()
            .strip_prefix('*')
            .unwrap_or(rest.trim_start());
        if name == asset_name {
            return Ok(digest);
        }
        let norm = normalize_slashes(name);
        let base = Path::new(&*norm)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(name);
        if base == want_base {
            return Ok(digest);
        }
    }
    bail!("no SHA-256 entry found for {asset_name}");
}

fn verify_download_sha256(bytes: &[u8], checksum_text: &str, asset_name: &str) -> Result<()> {
    let expected = parse_expected_sha256(checksum_text, asset_name)?;
    let actual = sha256_bytes(bytes);
    if actual != expected {
        bail!(
            "SHA-256 mismatch for {asset_name}: expected {}, got {}",
            hex_lower(&expected),
            hex_lower(&actual)
        );
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn archive_path_is_safe_binary(path: &str, expected_name: &str) -> bool {
    if path.is_empty() || path.contains('\0') {
        return false;
    }
    let normalized = normalize_slashes(path);
    if normalized.split('/').any(|part| part == "..") {
        return false;
    }
    Path::new(&*normalized)
        .file_name()
        .and_then(|n| n.to_str())
        == Some(expected_name)
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn write_extracted_capped(
    mut reader: impl Read,
    out: &mut std::fs::File,
    cap: u64,
) -> Result<()> {
    let mut buf = vec![0u8; COPY_BUFFER_BYTES];
    let mut written: u64 = 0;
    let limit = cap.saturating_add(1);
    loop {
        let remaining = limit - written;
        if remaining == 0 {
            break;
        }
        let want = remaining.min(buf.len() as u64) as usize;
        let n = reader
            .read(&mut buf[..want])
            .context("write extracted binary")?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).context("write extracted binary")?;
        written += n as u64;
    }
    if written > cap {
        bail!("extracted binary exceeds size cap of {cap} bytes");
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn copy_capped(mut reader: impl Read, dest: &Path, cap: u64) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let _ = std::fs::remove_file(dest);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .context("create extracted binary")?;
    if let Err(err) = write_extracted_capped(&mut reader, &mut out, cap) {
        drop(out);
        let _ = std::fs::remove_file(dest);
        return Err(err);
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn extract_linux_binary(tgz: &[u8], bin_name: &str, dest: &Path) -> Result<()> {
    extract_linux_binary_capped(tgz, bin_name, dest, MAX_EXTRACTED_BINARY_BYTES)
}

#[cfg(any(target_os = "linux", test))]
fn extract_linux_binary_capped(
    tgz: &[u8],
    bin_name: &str,
    dest: &Path,
    cap: u64,
) -> Result<()> {
    let dec = GzDecoder::new(Cursor::new(tgz));
    let mut archive = Archive::new(dec);
    for entry in archive.entries().context("read tarball")? {
        let mut entry = entry.context("tar entry")?;
        let path = entry.path().context("tar path")?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path_str = path.to_string_lossy();
        if !archive_path_is_safe_binary(&path_str, bin_name) {
            continue;
        }
        if entry.size() > cap {
            bail!("{bin_name} binary in release tarball exceeds size cap of {cap} bytes");
        }
        copy_capped(&mut entry, dest, cap)
            .with_context(|| format!("unpack {bin_name} binary"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(dest, mode).context("chmod +x")?;
        }
        return Ok(());
    }
    bail!("no {bin_name} binary found in release tarball");
}

#[cfg(any(target_os = "windows", test))]
fn extract_windows_exe(zip_bytes: &[u8], exe_name: &str, dest: &Path) -> Result<()> {
    extract_windows_exe_capped(zip_bytes, exe_name, dest, MAX_EXTRACTED_BINARY_BYTES)
}

#[cfg(any(target_os = "windows", test))]
fn extract_windows_exe_capped(
    zip_bytes: &[u8],
    exe_name: &str,
    dest: &Path,
    cap: u64,
) -> Result<()> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader).context("open release zip")?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).context("zip entry")?;
        let is_target = {
            let name = file.name();
            !name.ends_with('/') && archive_path_is_safe_binary(name, exe_name)
        };
        if !is_target {
            continue;
        }
        if file.size() > cap {
            bail!("{exe_name} in release zip exceeds size cap of {cap} bytes");
        }
        copy_capped(&mut file, dest, cap).context("write exe")?;
        return Ok(());
    }
    bail!("no {exe_name} found in release zip");
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn staged_binary_path(bin_name: &str, current_exe: &Path) -> Result<PathBuf> {
    let parent = current_exe
        .parent()
        .context("current executable has no parent directory")?;
    Ok(parent.join(format!(".{bin_name}.update-{}", std::process::id())))
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn activate_staged_binary(bin_name: &str, staged: &Path, current_exe: &Path) -> Result<()> {
    let parent = current_exe
        .parent()
        .context("current executable has no parent directory")?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))
        .context("chmod staged binary")?;
    let backup = parent.join(format!(".{bin_name}.prev"));
    let _ = std::fs::remove_file(&backup);
    if current_exe.exists() {
        let backup_result = std::fs::hard_link(current_exe, &backup)
            .or_else(|_| std::fs::copy(current_exe, &backup).map(|_| ()));
        if let Err(err) = backup_result {
            let _ = std::fs::remove_file(staged);
            return Err(err).context("backup current binary");
        }
    }
    // On Unix, rename atomically replaces the existing file; never move the old binary away first.
    if let Err(err) = std::fs::rename(staged, current_exe) {
        let _ = std::fs::remove_file(staged);
        if current_exe.exists() {
            let _ = std::fs::remove_file(&backup);
        }
        return Err(err).context("activate new binary");
    }
    if let Ok(dir) = std::fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[cfg(all(unix, test))]
fn replace_running_binary(bin_name: &str, new_binary: &Path, current_exe: &Path) -> Result<()> {
    let staged = staged_binary_path(bin_name, current_exe)?;
    let _ = std::fs::remove_file(&staged);
    {
        let mut src = std::fs::File::open(new_binary).context("open new binary")?;
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
            .context("stage new binary")?;
        std::io::copy(&mut src, &mut dst).context("stage new binary")?;
        dst.sync_all().context("sync staged binary")?;
    }
    activate_staged_binary(bin_name, &staged, current_exe)
}

#[cfg(target_os = "linux")]
fn sync_staged_binary(staged: &Path) -> Result<()> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(staged)
        .context("open staged binary")?;
    file.sync_all().context("sync staged binary")?;
    Ok(())
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn ensure_install_dir_writable(current_exe: &Path) -> Result<()> {
    let parent = current_exe
        .parent()
        .context("current executable has no parent directory")?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    for attempt in 0..32u32 {
        let probe = parent.join(format!(".wooly-update-probe-{pid}-{nanos}-{attempt}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&probe);
                return Ok(());
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                bail!(
                    "Cannot self-update: install directory {} is not writable (update via your package manager or download manually).",
                    parent.display()
                );
            }
            Err(err) => {
                return Err(err).with_context(|| {
                    format!(
                        "Cannot self-update: install directory {} is not writable (update via your package manager or download manually).",
                        parent.display()
                    )
                });
            }
        }
    }
    bail!(
        "Cannot self-update: could not probe install directory {} for write access",
        parent.display()
    );
}

#[cfg(target_os = "linux")]
fn stage_and_activate_linux_binary(
    bin_name: &str,
    archive: Vec<u8>,
    current_exe: &Path,
) -> Result<()> {
    let staged = staged_binary_path(bin_name, current_exe)?;
    let _ = std::fs::remove_file(&staged);
    let staged_result = extract_linux_binary(&archive, bin_name, &staged)
        .and_then(|()| sync_staged_binary(&staged));
    drop(archive);
    if let Err(err) = staged_result {
        let _ = std::fs::remove_file(&staged);
        return Err(err);
    }
    activate_staged_binary(bin_name, &staged, current_exe)
}

#[cfg(any(windows, test))]
fn escape_windows_bat_path(path: &str) -> Result<String> {
    if path.is_empty()
        || path.contains('"')
        || path.contains('\n')
        || path.contains('\r')
        || path.contains('\0')
    {
        bail!("refusing updater path with unsafe characters");
    }
    // `%` is expanded even inside quotes; doubling keeps the literal character.
    Ok(path.replace('%', "%%"))
}

#[cfg(any(windows, test))]
fn windows_updater_script(
    log_name: &str,
    new_exe: &str,
    current_exe: &str,
    pid: u32,
    tmp_dir: &str,
) -> Result<String> {
    let log_s = escape_windows_bat_path(log_name)?;
    let new_s = escape_windows_bat_path(new_exe)?;
    let cur_s = escape_windows_bat_path(current_exe)?;
    let tmp_s = escape_windows_bat_path(tmp_dir)?;
    Ok(format!(
        "@echo off\r\n\
         setlocal DisableDelayedExpansion\r\n\
         set /a tries=0\r\n\
         :waitloop\r\n\
         tasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul\r\n\
         if errorlevel 1 goto replace\r\n\
         set /a tries+=1\r\n\
         if %tries% GEQ {WINDOWS_WAIT_RETRIES} goto replace\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         goto waitloop\r\n\
         :replace\r\n\
         copy /Y \"{new_s}\" \"{cur_s}\" >nul 2>&1\r\n\
         if not errorlevel 1 goto ok\r\n\
         echo %DATE% %TIME% Update failed: could not replace \"{cur_s}\" with \"{new_s}\" > \"%TEMP%\\{log_s}\"\r\n\
         start \"\" \"{cur_s}\"\r\n\
         rmdir /s /q \"{tmp_s}\" 2>nul & del \"%~f0\" & exit /b 1\r\n\
         :ok\r\n\
         start \"\" \"{cur_s}\"\r\n\
         rmdir /s /q \"{tmp_s}\" 2>nul & del \"%~f0\"\r\n"
    ))
}

#[cfg(unix)]
fn relaunch_log_path(app_slug: &str) -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .map(|home| PathBuf::from(home).join(".local/state"))
        })
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(app_slug);
    let _ = std::fs::create_dir_all(&dir);
    dir.join("relaunch.log")
}

#[cfg(unix)]
const RELAUNCH_DELAY_SECS: &str = "0.5";

#[cfg(unix)]
fn relaunch_helper_script(sleep_secs: &str) -> String {
    format!(r#"sleep {sleep_secs} 2>/dev/null || sleep 1; log="$1"; shift; exec "$@" >"$log" 2>&1"#)
}

#[cfg(unix)]
fn spawn_relaunch_helper_to_sleep(
    exe: &Path,
    args: &[OsString],
    log: &Path,
    sleep_secs: &str,
) -> Result<()> {
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(relaunch_helper_script(sleep_secs))
        .arg("_")
        .arg(log)
        .arg(exe);
    for arg in args {
        cmd.arg(arg);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("spawn relaunch helper")?;
    Ok(())
}

#[cfg(unix)]
fn spawn_relaunch_helper_to(exe: &Path, args: &[OsString], log: &Path) -> Result<()> {
    spawn_relaunch_helper_to_sleep(exe, args, log, RELAUNCH_DELAY_SECS)
}

/// Spawn a detached helper that waits briefly, then execs the updated binary.
/// Used after the UI has saved settings and is ready to exit.
pub fn spawn_relaunch_helper(config: &UpdateConfig, exe: &Path, args: &[OsString]) -> Result<()> {
    #[cfg(unix)]
    {
        spawn_relaunch_helper_to(exe, args, &relaunch_log_path(&config.app_slug))
    }
    #[cfg(windows)]
    {
        let _ = config;
        Command::new(exe)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("spawn relaunch")?;
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (config, exe, args);
        bail!("relaunch is only supported on Linux and Windows");
    }
}

#[cfg(any(windows, test))]
fn write_unique_windows_updater_bat(
    dir: &Path,
    app_slug: &str,
    pid: u32,
    nanos: u128,
    script: &str,
) -> Result<PathBuf> {
    for attempt in 0..32u32 {
        let bat = dir.join(format!("{app_slug}-self-update-{pid}-{nanos}-{attempt}.bat"));
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&bat)
        {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err).context("write updater script"),
        };
        if let Err(err) = std::io::Write::write_all(&mut file, script.as_bytes()) {
            drop(file);
            let _ = std::fs::remove_file(&bat);
            return Err(err).context("write updater script");
        }
        return Ok(bat);
    }
    bail!("could not create a unique updater script")
}

#[cfg(windows)]
fn spawn_windows_updater(
    config: &UpdateConfig,
    new_exe: &Path,
    current_exe: &Path,
    tmp_dir: &Path,
) -> Result<()> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let pid = std::process::id();
    let script = windows_updater_script(
        &config.windows_update_log_name(),
        &new_exe.to_string_lossy(),
        &current_exe.to_string_lossy(),
        pid,
        &tmp_dir.to_string_lossy(),
    )?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let bat = write_unique_windows_updater_bat(
        &std::env::temp_dir(),
        &config.app_slug,
        pid,
        nanos,
        &script,
    )?;
    if let Err(err) = Command::new(std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()))
        .arg("/C")
        .arg(&bat)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        let _ = std::fs::remove_file(&bat);
        return Err(err).context("spawn updater");
    }
    Ok(())
}

#[cfg(any(target_os = "windows", test))]
struct TempDirGuard {
    path: PathBuf,
    cleanup: bool,
}

#[cfg(any(target_os = "windows", test))]
impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            cleanup: true,
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(windows)]
    fn disarm(&mut self) {
        self.cleanup = false;
    }
}

#[cfg(any(target_os = "windows", test))]
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn create_private_temp_dir(app_slug: &str) -> Result<TempDirGuard> {
    let base = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..32u32 {
        let candidate = base.join(format!(
            "{app_slug}-update-{}-{nanos}-{attempt}",
            std::process::id()
        ));
        #[cfg(unix)]
        let created = {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&candidate)
        };
        #[cfg(not(unix))]
        let created = std::fs::create_dir(&candidate);
        match created {
            Ok(()) => return Ok(TempDirGuard::new(candidate)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("create update temp dir {}", candidate.display()))
            }
        }
    }
    bail!("could not create a unique update temp directory");
}

/// Download the selected release asset, extract the app binary, and stage/apply the update.
/// Does **not** exit the process: the UI thread should persist settings and then relaunch.
pub fn download_and_apply(config: &UpdateConfig, info: &UpdateInfo) -> Result<UpdateApplyResult> {
    let checksum_url = info.checksum_url.as_deref().context(
        "release has no SHA-256 checksum asset; refusing to install an unverified update",
    )?;
    if !allowed_external_url(&info.download_url) {
        bail!(
            "refusing non-HTTPS release download URL: {:?}",
            info.download_url
        );
    }
    if !allowed_external_url(checksum_url) {
        bail!("refusing non-HTTPS release checksum URL: {checksum_url:?}");
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    bail!("self-update is only supported on Linux and Windows x86_64");

    let current = std::env::current_exe().context("current_exe")?;
    #[cfg(target_os = "linux")]
    ensure_install_dir_writable(&current)?;

    let ua = config.user_agent();
    let bytes = download_bytes(&info.download_url, &ua)?;
    let checksum_bytes =
        download_bytes_https(checksum_url, &ua, MAX_CHECKSUM_BYTES, HTTP_METADATA_TIMEOUT)
            .context("download release checksum")?;
    let checksum_text =
        std::str::from_utf8(&checksum_bytes).context("parse release checksum as UTF-8")?;
    verify_download_sha256(&bytes, checksum_text, &info.asset_name)?;

    #[cfg(target_os = "linux")]
    {
        stage_and_activate_linux_binary(&config.bin_name, bytes, &current)?;
        Ok(UpdateApplyResult::ReadyToRelaunch {
            exe: current,
            args: std::env::args_os().skip(1).collect(),
        })
    }

    #[cfg(target_os = "windows")]
    {
        let mut tmp_dir = create_private_temp_dir(&config.app_slug)?;
        let exe_name = config.windows_bin_name();
        let extracted = tmp_dir.path().join(&exe_name);
        extract_windows_exe(&bytes, &exe_name, &extracted)?;
        drop(bytes);
        spawn_windows_updater(config, &extracted, &current, tmp_dir.path())?;
        tmp_dir.disarm();
        Ok(UpdateApplyResult::ExitForWindowsReplace)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (bytes, checksum_text, current);
        unreachable!("unsupported platform returned above")
    }
}

/// Read and delete any failure log written by the Windows self-updater helper on a previous boot.
pub fn take_windows_update_failure_log(config: &UpdateConfig) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let path = std::env::temp_dir().join(config.windows_update_log_name());
        let text = std::fs::read_to_string(&path).ok()?;
        let _ = std::fs::remove_file(&path);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = config;
        None
    }
}

/// Allow only non-empty `https://` URLs before passing to the OS browser launcher.
pub fn allowed_external_url(url: &str) -> bool {
    url.starts_with("https://") && url.len() > "https://".len()
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn reap_child(spawn: std::io::Result<std::process::Child>) {
    if let Ok(mut child) = spawn {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Open an external `https://` URL in the platform's default browser without leaving zombie children.
pub fn open_https_url(url: &str) {
    if !allowed_external_url(url) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        reap_child(Command::new("xdg-open").arg(url).spawn());
    }
    #[cfg(target_os = "macos")]
    {
        reap_child(Command::new("open").arg(url).spawn());
    }
    #[cfg(target_os = "windows")]
    {
        reap_child(
            Command::new("rundll32.exe")
                .args(["url.dll,FileProtocolHandler", url])
                .spawn(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;
    use tar::{Builder, EntryType, Header};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn sample_config() -> UpdateConfig {
        UpdateConfig::new(
            "wooly-paint",
            "wooly-paint",
            "Ldcracknell/wooly-paint",
            Version::new(2, 4, 0),
        )
    }

    #[test]
    fn config_formats_app_specific_names() {
        let docs = UpdateConfig::new(
            "wooly-docs",
            "wooly-docs",
            "Ldcracknell/wooly-docs",
            Version::new(0, 1, 0),
        );
        assert_eq!(docs.user_agent(), "wooly-docs/0.1.0");
        assert_eq!(docs.windows_bin_name(), "wooly-docs.exe");
        assert_eq!(docs.windows_update_log_name(), "wooly-docs-update.log");
    }

    #[test]
    fn parse_release_version_accepts_valid_and_rejects_invalid() {
        assert_eq!(
            parse_release_version("v1.2.3").unwrap(),
            Version::new(1, 2, 3)
        );
        assert_eq!(
            parse_release_version("1.2.3").unwrap(),
            Version::new(1, 2, 3)
        );
        assert_eq!(
            parse_release_version("v2.0.0-alpha.1").unwrap(),
            Version::parse("2.0.0-alpha.1").unwrap()
        );
        assert!(parse_release_version("").is_err());
        assert!(parse_release_version("v1.2").is_err());
        assert!(parse_release_version("not-a-version").is_err());
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn pick_asset_linux_x86_64() {
        let assets = vec![
            GhAsset {
                name: "other.tar.gz".to_string(),
                browser_download_url: "url1".to_string(),
            },
            GhAsset {
                name: "wooly-docs-1.2.3-linux-arch-x86_64.tar.gz".to_string(),
                browser_download_url: "url2".to_string(),
            },
        ];
        assert_eq!(
            pick_asset(&assets).map(|a| a.name.as_str()),
            Some("wooly-docs-1.2.3-linux-arch-x86_64.tar.gz")
        );
        assert!(pick_asset(&assets[..1]).is_none());
    }

    fn make_tgz(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
        let mut tar_buf = Vec::new();
        {
            let mut builder = Builder::new(&mut tar_buf);
            for (path, etype, data) in entries {
                let mut header = Header::new_gnu();
                header.set_entry_type(*etype);
                header.set_size(if *etype == EntryType::Directory {
                    0
                } else {
                    data.len() as u64
                });
                header.set_mode(if *etype == EntryType::Directory {
                    0o755
                } else {
                    0o644
                });
                header.set_cksum();
                if *etype == EntryType::Directory {
                    builder
                        .append_data(&mut header, *path, std::io::empty())
                        .unwrap();
                } else {
                    builder.append_data(&mut header, *path, *data).unwrap();
                }
            }
            builder.finish().unwrap();
        }
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&tar_buf).unwrap();
        gz.finish().unwrap()
    }

    fn wait_until(timeout: Duration, mut predicate: impl FnMut() -> bool) -> bool {
        let start = std::time::Instant::now();
        loop {
            if predicate() {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = Vec::new();
        {
            let mut writer = ZipWriter::new(Cursor::new(&mut buffer));
            for (name, data) in entries {
                if name.ends_with('/') {
                    writer
                        .add_directory(*name, SimpleFileOptions::default())
                        .unwrap();
                } else {
                    writer
                        .start_file(*name, SimpleFileOptions::default())
                        .unwrap();
                    writer.write_all(data).unwrap();
                }
            }
            writer.finish().unwrap();
        }
        buffer
    }

    fn missing_dest(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("wooly_updater_{name}_{}", std::process::id()))
            .join("wooly-docs")
    }

    #[test]
    fn extract_linux_binary_nested_skips_dirs_and_symlinks() {
        let temp_dir = create_private_temp_dir("wooly-docs").unwrap();
        let payload = b"FAKE_ELF_BINARY_DATA";
        let tgz = make_tgz(&[
            ("dir/wooly-docs", EntryType::Directory, b""),
            ("pkg/wooly-docs", EntryType::Symlink, b""),
            ("wooly-docs-1.0.0/wooly-docs", EntryType::Regular, payload),
        ]);
        let dest = temp_dir.path().join("wooly-docs");
        extract_linux_binary(&tgz, "wooly-docs", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), payload);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::metadata(&dest).unwrap().permissions();
            assert_eq!(perms.mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn extract_linux_and_windows_reject_missing_and_traversal() {
        assert!(!archive_path_is_safe_binary("../wooly-docs", "wooly-docs"));
        assert!(!archive_path_is_safe_binary("..\\wooly-docs", "wooly-docs"));
        assert!(!archive_path_is_safe_binary(
            "pkg/../../wooly-docs.exe",
            "wooly-docs.exe"
        ));
        assert!(archive_path_is_safe_binary("pkg/wooly-docs", "wooly-docs"));

        let tgz = make_tgz(&[("pkg/not-wooly-docs", EntryType::Regular, b"OTHER")]);
        let dest = missing_dest("linux_reject");
        let err = extract_linux_binary(&tgz, "wooly-docs", &dest).unwrap_err();
        assert!(err.to_string().contains("no wooly-docs binary"));
        assert!(!dest.exists());

        let zip = make_zip(&[
            ("bundle/wooly-docs.exe/", b""),
            ("bundle/notwooly-docs.exe", b"FAKE"),
            ("../wooly-docs.exe", b"TRAVERSAL"),
        ]);
        let dest = missing_dest("win_reject");
        let err = extract_windows_exe(&zip, "wooly-docs.exe", &dest).unwrap_err();
        assert!(err.to_string().contains("no wooly-docs.exe"));
        assert!(!dest.exists());
    }

    #[test]
    fn extract_windows_exe_nested_file() {
        let temp_dir = create_private_temp_dir("wooly-docs").unwrap();
        let exe_content = b"WOOLY_DOCS_EXE_DATA";
        let buffer = make_zip(&[("bundle/", b""), ("bundle/wooly-docs.exe", exe_content)]);
        let dest = temp_dir.path().join("wooly-docs.exe");
        extract_windows_exe(&buffer, "wooly-docs.exe", &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), exe_content);
    }

    #[cfg(unix)]
    #[test]
    fn replace_running_binary_existing_and_fresh() {
        use std::os::unix::fs::PermissionsExt;
        for existing in [true, false] {
            let temp_dir = create_private_temp_dir("wooly-paint").unwrap();
            let current_exe = temp_dir.path().join("wooly-paint");
            let new_binary = temp_dir.path().join("new-wooly-paint");
            let staged = staged_binary_path("wooly-paint", &current_exe).unwrap();
            let backup = temp_dir.path().join(".wooly-paint.prev");

            if existing {
                std::fs::write(&current_exe, b"existing").unwrap();
                std::fs::set_permissions(&current_exe, std::fs::Permissions::from_mode(0o644))
                    .unwrap();
            }
            std::fs::write(&new_binary, b"new_content").unwrap();

            replace_running_binary("wooly-paint", &new_binary, &current_exe).unwrap();
            if existing {
                assert_eq!(std::fs::read(&backup).unwrap(), b"existing");
            } else {
                assert!(!backup.exists());
            }
            assert!(!staged.exists());
            assert_eq!(std::fs::read(&current_exe).unwrap(), b"new_content");
            assert_eq!(
                std::fs::metadata(&current_exe)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            );
        }
    }

    #[test]
    fn windows_bat_escapes_percent_uses_app_log_and_cleans_tmp_before_self_delete() {
        let tmp_dir = r"C:\Temp\wooly-docs-update-1-2";
        let script = windows_updater_script(
            "wooly-docs-update.log",
            r"C:\Temp\100%done\wooly-docs.exe",
            r"C:\Apps\wooly & docs\wooly-docs.exe",
            4242,
            tmp_dir,
        )
        .unwrap();
        assert!(script.contains(r"C:\Temp\100%%done\wooly-docs.exe"));
        assert!(script.contains("PID eq 4242"));
        assert!(script.contains("wooly-docs-update.log"));

        let expected_cleanup = format!("rmdir /s /q \"{tmp_dir}\" 2>nul & del \"%~f0\"");
        let (err_branch, ok_branch) = script.split_once(":ok\r\n").expect("has :ok label");
        for branch in [err_branch, ok_branch] {
            let line = branch
                .lines()
                .find(|l| l.contains(&expected_cleanup))
                .expect("branch chains rmdir before del on one line");
            let rmdir_idx = line.find("rmdir /s /q").unwrap();
            let del_idx = line.find("del \"%~f0\"").unwrap();
            assert!(rmdir_idx < del_idx);
        }

        assert!(windows_updater_script("a.log", "bad\"path.exe", "ok.exe", 1, "tmp").is_err());
    }

    #[test]
    fn write_unique_windows_updater_bat_retries_on_collision() {
        let temp_dir = create_private_temp_dir("wooly-paint").unwrap();
        std::fs::write(
            temp_dir.path().join("wooly-paint-self-update-77-999-0.bat"),
            b"existing0",
        )
        .unwrap();
        std::fs::write(
            temp_dir.path().join("wooly-paint-self-update-77-999-1.bat"),
            b"existing1",
        )
        .unwrap();
        let bat =
            write_unique_windows_updater_bat(temp_dir.path(), "wooly-paint", 77, 999, "@echo off")
                .unwrap();
        assert_eq!(
            bat.file_name().and_then(|n| n.to_str()),
            Some("wooly-paint-self-update-77-999-2.bat")
        );
        assert_eq!(std::fs::read_to_string(&bat).unwrap(), "@echo off");
    }

    #[test]
    fn sha256_verification_and_checksum_parsing() {
        const SHA256_EMPTY: &str =
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256_hex(b""), SHA256_EMPTY);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let payload = b"wooly-release-bytes";
        let asset = "wooly-docs-1.0.0-linux-arch-x86_64.tar.gz";
        let digest = sha256_hex(payload);
        let sums = format!(
            "# comment\n0000000000000000000000000000000000000000000000000000000000000000  other.zip\n\
             {} *{asset}\n",
            digest.to_ascii_uppercase()
        );
        assert!(verify_download_sha256(payload, &sums, asset).is_ok());
        assert!(verify_download_sha256(b"tampered", &sums, asset).is_err());
        assert!(verify_download_sha256(payload, &digest, "any.tar.gz").is_ok());
        assert!(parse_expected_sha256(&sums, "missing.zip").is_err());
    }

    #[test]
    fn download_size_caps_and_http_enforcement() {
        use std::net::TcpListener;

        let err = read_with_size_cap(Cursor::new(vec![7u8; 32]), 16, None).unwrap_err();
        assert!(err.to_string().contains("download size cap"));
        let ok = read_with_size_cap(Cursor::new(vec![1u8; 16]), 16, Some(16)).unwrap();
        assert_eq!(ok.len(), 16);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let body = b"hello-wooly-updater";
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(&response);
            }
        });
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(5)))
                .build(),
        );
        let got = download_bytes_capped_with_agent(
            &agent,
            &format!("http://{addr}/asset"),
            "wooly-test/0.1.0",
            1024,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(got, body);
        handle.join().unwrap();
    }

    #[test]
    fn download_and_apply_requires_checksum_and_https_urls() {
        let cfg = sample_config();
        let base_info = UpdateInfo {
            version: Version::new(9, 9, 9),
            tag_name: "v9.9.9".into(),
            release_page_url: "https://example.com".into(),
            download_url: "https://example.invalid/pkg.tar.gz".into(),
            asset_name: "wooly-paint-9.9.9-linux-arch-x86_64.tar.gz".into(),
            checksum_url: Some("https://example.invalid/pkg.tar.gz.sha256".into()),
        };

        let missing_checksum = UpdateInfo {
            checksum_url: None,
            ..base_info.clone()
        };
        let err = download_and_apply(&cfg, &missing_checksum).unwrap_err();
        assert!(err.to_string().contains("no SHA-256 checksum"));

        let http_download = UpdateInfo {
            download_url: "http://example.invalid/pkg.tar.gz".into(),
            ..base_info.clone()
        };
        let err = download_and_apply(&cfg, &http_download).unwrap_err();
        assert!(err.to_string().contains("non-HTTPS release download URL"));

        let http_checksum = UpdateInfo {
            checksum_url: Some("http://example.invalid/pkg.tar.gz.sha256".into()),
            ..base_info
        };
        let err = download_and_apply(&cfg, &http_checksum).unwrap_err();
        assert!(err.to_string().contains("non-HTTPS release checksum URL"));
    }

    #[test]
    fn resolve_redirect_url_enforces_https_and_resolves_relative_locations() {
        let base = "https://github.com/Ldcracknell/wooly-paint/releases/download/v2.5.0/asset.tar.gz";

        assert_eq!(
            resolve_redirect_url(
                base,
                "https://objects.githubusercontent.com/dl/asset.tar.gz?sig=1",
                true
            )
            .unwrap(),
            "https://objects.githubusercontent.com/dl/asset.tar.gz?sig=1"
        );
        assert_eq!(
            resolve_redirect_url(base, "//cdn.example.com/pkg/asset.tar.gz", true).unwrap(),
            "https://cdn.example.com/pkg/asset.tar.gz"
        );
        assert_eq!(
            resolve_redirect_url(base, "/releases/v2.5.0/asset.tar.gz?token=abc", true).unwrap(),
            "https://github.com/releases/v2.5.0/asset.tar.gz?token=abc"
        );
        assert_eq!(
            resolve_redirect_url(base, "../v2.5.1/other.tar.gz?x=1", true).unwrap(),
            "https://github.com/Ldcracknell/wooly-paint/releases/download/v2.5.1/other.tar.gz?x=1"
        );
        assert_eq!(
            resolve_redirect_url(base, "?mirror=eu", true).unwrap(),
            "https://github.com/Ldcracknell/wooly-paint/releases/download/v2.5.0/asset.tar.gz?mirror=eu"
        );

        let err = resolve_redirect_url(base, "http://downgrade.example/asset.tar.gz", true)
            .unwrap_err();
        assert!(err.to_string().contains("non-HTTPS"));
        assert!(resolve_redirect_url(base, "HTTP://downgrade.example/asset.tar.gz", true).is_err());
        assert!(
            resolve_redirect_url(base, "http://downgrade.example/asset.tar.gz", false).is_err()
        );
        assert!(resolve_redirect_url(base, "file:///etc/passwd", true).is_err());
        assert!(resolve_redirect_url(base, "ftp://example.com/a", true).is_err());
        assert!(resolve_redirect_url(base, "", true).is_err());
    }

    #[test]
    fn redirect_loop_rejects_downgrade_and_enforces_max_redirects() {
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(5)))
                .build(),
        );

        // 1. Initial non-HTTPS URL rejected by EnforceAll policy.
        let err = download_bytes_with_policy(
            &agent,
            "http://127.0.0.1:9/asset",
            "wooly-test/0.1.0",
            1024,
            Duration::from_secs(5),
            HttpsPolicy::EnforceAll,
        )
        .unwrap_err();
        assert!(err.to_string().contains("non-HTTPS"));

        // 2. Redirect to http:// rejected when HTTPS redirects are enforced; never hits target.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = Arc::clone(&hits);
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                hits_srv.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{addr}/downgraded\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let err = download_bytes_with_policy(
            &agent,
            &format!("http://{addr}/start"),
            "wooly-test/0.1.0",
            1024,
            Duration::from_secs(5),
            HttpsPolicy::EnforceRedirectsForTest,
        )
        .unwrap_err();
        assert!(err.to_string().contains("non-HTTPS"));
        handle.join().unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // 3. Relative redirect followed cleanly to final 200 response.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for step in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let resp = if step == 0 {
                        "HTTP/1.1 307 Temporary Redirect\r\nLocation: /final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_string()
                    } else {
                        "HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nreached"
                            .to_string()
                    };
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });
        let body = download_bytes_capped_with_agent(
            &agent,
            &format!("http://{addr}/start"),
            "wooly-test/0.1.0",
            1024,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(body, b"reached");
        handle.join().unwrap();

        // 4. Infinite redirect loop stops after MAX_REDIRECTS hops.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hops = Arc::new(AtomicUsize::new(0));
        let hops_srv = Arc::clone(&hops);
        let handle = std::thread::spawn(move || {
            for _ in 0..=(MAX_REDIRECTS + 1) {
                if let Ok((mut stream, _)) = listener.accept() {
                    let n = hops_srv.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: /hop{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        n + 1
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    if n >= MAX_REDIRECTS {
                        break;
                    }
                }
            }
        });
        let err = download_bytes_capped_with_agent(
            &agent,
            &format!("http://{addr}/hop0"),
            "wooly-test/0.1.0",
            1024,
            Duration::from_secs(5),
        )
        .unwrap_err();
        assert!(err.to_string().contains("maximum of 5 redirects"));
        handle.join().unwrap();
        assert_eq!(hops.load(Ordering::SeqCst), MAX_REDIRECTS + 1);
    }

    #[test]
    fn classify_release_handles_up_to_date_manual_and_self_update_cases() {
        let cfg = sample_config();
        let release_url = "https://github.com/Ldcracknell/wooly-paint/releases/tag/v2.5.0";

        // Equal or older version -> UpToDate regardless of can_self_update.
        for (tag, can_self) in [("v2.4.0", true), ("v2.3.9", false)] {
            let rel = GhRelease {
                tag_name: tag.into(),
                html_url: release_url.into(),
                assets: vec![],
            };
            assert_eq!(
                classify_release(&cfg, rel, can_self).unwrap(),
                UpdateCheckResult::UpToDate {
                    version: Version::new(2, 4, 0),
                }
            );
        }

        // Newer version when platform does not support self-update -> ManualUpdateAvailable.
        let manual_rel = GhRelease {
            tag_name: "v2.5.0".into(),
            html_url: release_url.into(),
            assets: vec![
                GhAsset {
                    name: "wooly-paint-2.5.0-linux-arch-x86_64.tar.gz".into(),
                    browser_download_url: "https://github.com/org/repo/releases/download/v2.5.0/wooly-paint-2.5.0-linux-arch-x86_64.tar.gz".into(),
                },
                GhAsset {
                    name: "wooly-paint-2.5.0-linux-arch-x86_64.tar.gz.sha256".into(),
                    browser_download_url: "https://github.com/org/repo/releases/download/v2.5.0/wooly-paint-2.5.0-linux-arch-x86_64.tar.gz.sha256".into(),
                },
            ],
        };
        assert_eq!(
            classify_release(&cfg, manual_rel, false).unwrap(),
            UpdateCheckResult::ManualUpdateAvailable {
                version: Version::new(2, 5, 0),
                tag_name: "v2.5.0".into(),
                release_page_url: release_url.into(),
            }
        );

        // Newer version when self-update is supported but no matching asset exists -> ManualUpdateAvailable.
        let no_asset_rel = GhRelease {
            tag_name: "v2.5.0".into(),
            html_url: release_url.into(),
            assets: vec![GhAsset {
                name: "wooly-paint-2.5.0-macos-arm64.dmg".into(),
                browser_download_url: "https://github.com/org/repo/releases/download/v2.5.0/wooly-paint-2.5.0-macos-arm64.dmg".into(),
            }],
        };
        assert_eq!(
            classify_release(&cfg, no_asset_rel, true).unwrap(),
            UpdateCheckResult::ManualUpdateAvailable {
                version: Version::new(2, 5, 0),
                tag_name: "v2.5.0".into(),
                release_page_url: release_url.into(),
            }
        );

        #[cfg(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "windows", target_arch = "x86_64")
        ))]
        {
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            let make_asset_name = |ver: &str| format!("wooly-paint-{ver}-linux-arch-x86_64.tar.gz");
            #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
            let make_asset_name = |ver: &str| format!("wooly-paint-{ver}-windows-x86_64.zip");

            let asset_name = make_asset_name("2.5.0");
            let download_url = format!(
                "https://github.com/Ldcracknell/wooly-paint/releases/download/v2.5.0/{asset_name}"
            );
            let checksum_url = format!("{download_url}.sha256");

            // Happy path -> UpdateAvailable.
            let ok_rel = GhRelease {
                tag_name: "v2.5.0".into(),
                html_url: release_url.into(),
                assets: vec![
                    GhAsset {
                        name: asset_name.clone(),
                        browser_download_url: download_url.clone(),
                    },
                    GhAsset {
                        name: format!("{asset_name}.sha256"),
                        browser_download_url: checksum_url.clone(),
                    },
                ],
            };
            assert_eq!(
                classify_release(&cfg, ok_rel, true).unwrap(),
                UpdateCheckResult::UpdateAvailable(UpdateInfo {
                    version: Version::new(2, 5, 0),
                    tag_name: "v2.5.0".into(),
                    release_page_url: release_url.into(),
                    download_url: download_url.clone(),
                    asset_name: asset_name.clone(),
                    checksum_url: Some(checksum_url.clone()),
                })
            );

            // Mismatched version in asset filename -> Err.
            let bad_ver_name = make_asset_name("2.4.9");
            let mismatch_rel = GhRelease {
                tag_name: "v2.5.0".into(),
                html_url: release_url.into(),
                assets: vec![
                    GhAsset {
                        name: bad_ver_name.clone(),
                        browser_download_url: download_url.clone(),
                    },
                    GhAsset {
                        name: format!("{bad_ver_name}.sha256"),
                        browser_download_url: checksum_url.clone(),
                    },
                ],
            };
            let err = classify_release(&cfg, mismatch_rel, true).unwrap_err();
            assert!(err.to_string().contains("does not match the release version"));

            // Missing checksum asset -> Err.
            let no_checksum_rel = GhRelease {
                tag_name: "v2.5.0".into(),
                html_url: release_url.into(),
                assets: vec![GhAsset {
                    name: asset_name.clone(),
                    browser_download_url: download_url.clone(),
                }],
            };
            let err = classify_release(&cfg, no_checksum_rel, true).unwrap_err();
            assert!(err.to_string().contains("no SHA-256 checksum asset"));

            // Non-HTTPS download URL -> Err.
            let http_asset_rel = GhRelease {
                tag_name: "v2.5.0".into(),
                html_url: release_url.into(),
                assets: vec![
                    GhAsset {
                        name: asset_name.clone(),
                        browser_download_url: format!("http://example.invalid/{asset_name}"),
                    },
                    GhAsset {
                        name: format!("{asset_name}.sha256"),
                        browser_download_url: checksum_url.clone(),
                    },
                ],
            };
            let err = classify_release(&cfg, http_asset_rel, true).unwrap_err();
            assert!(err.to_string().contains("non-HTTPS download URL"));

            // Non-HTTPS checksum URL -> Err.
            let http_checksum_rel = GhRelease {
                tag_name: "v2.5.0".into(),
                html_url: release_url.into(),
                assets: vec![
                    GhAsset {
                        name: asset_name.clone(),
                        browser_download_url: download_url,
                    },
                    GhAsset {
                        name: format!("{asset_name}.sha256"),
                        browser_download_url: format!("http://example.invalid/{asset_name}.sha256"),
                    },
                ],
            };
            let err = classify_release(&cfg, http_checksum_rel, true).unwrap_err();
            assert!(err.to_string().contains("non-HTTPS download URL"));
        }
    }

    #[test]
    fn allowed_external_url_enforces_https() {
        assert!(allowed_external_url("https://github.com/Ldcracknell/wooly-suite"));
        assert!(!allowed_external_url("https://"));
        assert!(!allowed_external_url("http://example.com"));
        assert!(!allowed_external_url("file:///etc/passwd"));
        assert!(!allowed_external_url(""));
    }

    #[test]
    fn os_release_detection_and_asset_version() {
        assert!(os_release_is_arch_like("NAME=\"Arch Linux\"\nID=arch\n"));
        assert!(os_release_is_arch_like("ID=endeavouros\nID_LIKE=\"arch\"\n"));
        assert!(!os_release_is_arch_like("ID=ubuntu\nID_LIKE=debian\n"));
        let v = Version::new(2, 2, 0);
        assert!(asset_matches_version(
            "wooly-paint-2.2.0-linux-arch-x86_64.tar.gz",
            &v
        ));
        assert!(!asset_matches_version(
            "wooly-paint-2.1.0-linux-arch-x86_64.tar.gz",
            &v
        ));
    }

    #[cfg(unix)]
    #[test]
    fn spawn_relaunch_helper_execs_truncates_and_logs_stderr() {
        use std::os::unix::fs::PermissionsExt;
        let helper = relaunch_helper_script("0.5");
        assert!(helper.contains("sleep 0.5 2>/dev/null || sleep 1"));
        assert!(helper.contains(r#">"$log" 2>&1"#));

        let temp_dir = create_private_temp_dir("wooly-docs").unwrap();
        let marker = temp_dir.path().join("relaunched");
        let script = temp_dir.path().join("wooly-docs");
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho ok > '{}'\necho boom >&2\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = temp_dir.path().join("relaunch.log");
        std::fs::write(&log, "stale-previous-log\n").unwrap();
        spawn_relaunch_helper_to_sleep(&script, &[], &log, "0").unwrap();
        assert!(wait_until(Duration::from_secs(3), || {
            marker.exists()
                && std::fs::read_to_string(&log)
                    .unwrap_or_default()
                    .contains("boom")
        }));
        assert_eq!(std::fs::read_to_string(&marker).unwrap().trim(), "ok");
        assert!(!std::fs::read_to_string(&log)
            .unwrap()
            .contains("stale-previous-log"));
    }

    #[cfg(unix)]
    #[test]
    fn ensure_install_dir_writable_accepts_writable_and_rejects_readonly() {
        use std::os::unix::fs::PermissionsExt;
        let temp_dir = create_private_temp_dir("wooly-paint").unwrap();
        let exe = temp_dir.path().join("wooly-paint");
        ensure_install_dir_writable(&exe).unwrap();

        let ro_dir = temp_dir.path().join("readonly");
        std::fs::create_dir(&ro_dir).unwrap();
        std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let ro_exe = ro_dir.join("wooly-paint");
        let probe_res = ensure_install_dir_writable(&ro_exe);
        let root_bypassed = std::fs::File::create(ro_dir.join("root-check")).is_ok();
        // Restore permissions so TempDirGuard can clean up cleanly.
        let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));

        if !root_bypassed {
            let err = probe_res.unwrap_err();
            assert!(err.to_string().contains("not writable"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_apply_stages_activates_and_cleans_up_on_error() {
        let temp_dir = create_private_temp_dir("wooly-docs").unwrap();
        let current = temp_dir.path().join("wooly-docs");
        std::fs::write(&current, b"old-binary").unwrap();
        let tgz = make_tgz(&[("pkg/wooly-docs", EntryType::Regular, b"NEW_LINUX_BINARY")]);
        stage_and_activate_linux_binary("wooly-docs", tgz, &current).unwrap();
        assert_eq!(std::fs::read(&current).unwrap(), b"NEW_LINUX_BINARY");
        assert_eq!(
            std::fs::read(temp_dir.path().join(".wooly-docs.prev")).unwrap(),
            b"old-binary"
        );

        let bad = make_tgz(&[("pkg/other", EntryType::Regular, b"nope")]);
        assert!(stage_and_activate_linux_binary("wooly-docs", bad, &current).is_err());
        assert_eq!(std::fs::read(&current).unwrap(), b"NEW_LINUX_BINARY");
    }
}
