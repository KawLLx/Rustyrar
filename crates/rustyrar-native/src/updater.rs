use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const REPO_API_LATEST: &str = "https://api.github.com/repos/Sujalx77/Rustyrar/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/Sujalx77/Rustyrar/";
/// Asset that holds the SHA-256 of every file in the release.
const CHECKSUMS_ASSET: &str = "sha256sums.txt";

/// Finds the SHA-256 line of one file in a `sha256sum` list. The line looks like
/// `hash  RustyRAR-v1.0.0-windows-x64-setup.exe`.
fn find_checksum(checksums: &str, file_name: &str) -> Option<String> {
    let wanted = file_name.to_ascii_lowercase();
    checksums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name.eq_ignore_ascii_case(&wanted) && hash.len() == 64 {
            Some(hash.to_ascii_lowercase())
        } else {
            None
        }
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub notes: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub installer_size: Option<u64>,
    /// Link to the SHA-256 list of the release, when the release has one.
    pub checksums_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

#[cfg(windows)]
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let ps_script = format!(
        "[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); \
         $ProgressPreference='SilentlyContinue'; \
         $r=Invoke-WebRequest -Uri '{REPO_API_LATEST}' -Headers @{{'User-Agent'='RustyRAR';'Accept'='application/vnd.github+json'}} -UseBasicParsing -TimeoutSec 12; \
         [Console]::Out.Write($r.Content)"
    );

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to launch update check: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("update check failed: {}", stderr.trim()));
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    let json: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("invalid release metadata: {e}"))?;

    let tag = json["tag_name"]
        .as_str()
        .ok_or_else(|| "release tag missing".to_owned())?;
    let latest_version = tag.trim_start_matches('v').trim_start_matches('V').to_owned();
    let release_url = json["html_url"]
        .as_str()
        .unwrap_or("https://github.com/Sujalx77/Rustyrar/releases")
        .to_owned();
    let notes = json["body"].as_str().unwrap_or("").trim().to_owned();

    let mut installer_url = None;
    let mut installer_name = None;
    let mut installer_size = None;
    let mut checksums_url = None;
    if let Some(assets) = json["assets"].as_array() {
        for a in assets {
            if let Some(name) = a["name"].as_str() {
                let lower = name.to_lowercase();
                if lower == CHECKSUMS_ASSET {
                    checksums_url = a["browser_download_url"].as_str().map(str::to_owned);
                } else if lower.ends_with("-setup.exe") && lower.contains("windows") {
                    if let Some(url) = a["browser_download_url"].as_str() {
                        installer_url = Some(url.to_owned());
                        installer_name = Some(name.to_owned());
                        installer_size = a["size"].as_u64();
                    }
                }
            }
        }
    }

    let current = current_version().to_owned();
    let update_available = is_newer(&latest_version, &current);

    Ok(UpdateInfo {
        current_version: current,
        latest_version,
        update_available,
        release_url,
        notes,
        installer_url,
        installer_name,
        installer_size,
        checksums_url,
    })
}

#[cfg(not(windows))]
pub fn check_for_update() -> Result<UpdateInfo, String> {
    Ok(UpdateInfo {
        current_version: current_version().to_owned(),
        latest_version: current_version().to_owned(),
        update_available: false,
        release_url: "https://github.com/Sujalx77/Rustyrar/releases".to_owned(),
        notes: String::new(),
        installer_url: None,
        installer_name: None,
        installer_size: None,
        checksums_url: None,
    })
}

/// Runs a PowerShell script without a window and returns its stdout.
#[cfg(windows)]
fn run_powershell(script: &str) -> Result<String, String> {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to start PowerShell: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(stderr.trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Folder that holds a downloaded update until the user runs it. It is a normal
/// folder on disk, not Temp: antivirus programs treat an executable in Temp that
/// runs by itself as malware.
#[cfg(windows)]
fn update_folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("RustyRAR").join("updates"))
        .unwrap_or_else(std::env::temp_dir)
}

/// Downloads the installer, checks its SHA-256 against the release list, and
/// starts it with its normal window. This function does not hide the installer
/// and does not delete it, so antivirus programs see a normal program start.
#[cfg(windows)]
pub fn download_and_launch_installer(
    installer_url: &str,
    installer_name: &str,
    checksums_url: Option<&str>,
) -> Result<PathBuf, String> {
    if !installer_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("refusing to download update from untrusted URL".to_owned());
    }
    if let Some(url) = checksums_url {
        if !url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
            return Err("refusing to read checksums from an untrusted URL".to_owned());
        }
    }
    let safe_name = PathBuf::from(installer_name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().ends_with(".exe"))
        .ok_or_else(|| "invalid installer filename".to_owned())?;

    let folder = update_folder();
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("cannot make the update folder: {e}"))?;
    let dest = folder.join(&safe_name);

    // A missing or stale file from an older try must not be started.
    let _ = std::fs::remove_file(&dest);

    let dest_str = dest.to_string_lossy().replace('\'', "''");
    let url_esc = installer_url.replace('\'', "''");
    let dl_script = format!(
        "$ProgressPreference='SilentlyContinue'; \
         Invoke-WebRequest -Uri '{url_esc}' -OutFile '{dest_str}' -UseBasicParsing -TimeoutSec 300"
    );
    run_powershell(&dl_script).map_err(|e| format!("update download failed: {e}"))?;
    if !dest.is_file() {
        return Err("update download failed: the file is missing".to_owned());
    }

    // Check the file against the published SHA-256 before it runs.
    if let Some(url) = checksums_url {
        let url_esc = url.replace('\'', "''");
        let fetch = format!(
            "$ProgressPreference='SilentlyContinue'; \
             $r = Invoke-WebRequest -Uri '{url_esc}' -UseBasicParsing -TimeoutSec 60; \
             [Console]::Out.Write($r.Content)"
        );
        let list = run_powershell(&fetch).map_err(|e| format!("cannot read checksums: {e}"))?;
        let Some(expected) = find_checksum(&list, &safe_name) else {
            return Err("the release has no checksum for this file".to_owned());
        };
        let actual = run_powershell(&format!(
            "(Get-FileHash -LiteralPath '{dest_str}' -Algorithm SHA256).Hash"
        ))
        .map_err(|e| format!("cannot hash the update: {e}"))?
        .trim()
        .to_ascii_lowercase();
        if actual != expected {
            let _ = std::fs::remove_file(&dest);
            return Err("the update file does not match the published checksum".to_owned());
        }
    }

    // Start the installer with its normal windows. The user sees every step.
    Command::new(&dest)
        .spawn()
        .map_err(|e| format!("cannot start the installer: {e}"))?;
    Ok(dest)
}

#[cfg(not(windows))]
pub fn download_and_launch_installer(
    _url: &str,
    _name: &str,
    _checksums: Option<&str>,
) -> Result<PathBuf, String> {
    Err("one-click update is currently supported on Windows only".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_line_is_found_by_name() {
        let list = "aaaabbbbccccddddeeeeffff0000111122223333444455556666777788889999  other.exe\n\
                   0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  RustyRAR-v0.3.13-windows-x64-setup.exe\n";
        assert_eq!(
            find_checksum(list, "RustyRAR-v0.3.13-windows-x64-setup.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(find_checksum(list, "missing.exe"), None);
    }

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }
}
