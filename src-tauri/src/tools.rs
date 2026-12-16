//! Locating and launching the external FFmpeg tools.
//!
//! Vitrine never links FFmpeg: it shells out to `ffmpeg` / `ffprobe`, which
//! keeps the app small and lets users bring whatever build they trust.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[cfg(windows)]
const EXE_SUFFIX: &str = ".exe";
#[cfg(not(windows))]
const EXE_SUFFIX: &str = "";

/// A `Command` that never flashes a console window on Windows.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    /// H.264 encoder Vitrine will use for exports (best available).
    pub h264_encoder: Option<String>,
    pub ffmpeg_version: Option<String>,
    /// Shown in the UI when FFmpeg is missing.
    pub install_hint: String,
}

impl Tools {
    pub fn ffmpeg(&self) -> Result<&Path, String> {
        self.ffmpeg
            .as_deref()
            .ok_or_else(|| format!("FFmpeg was not found. {}", self.install_hint))
    }

    pub fn ffprobe(&self) -> Result<&Path, String> {
        self.ffprobe
            .as_deref()
            .ok_or_else(|| format!("ffprobe was not found. {}", self.install_hint))
    }

    pub fn encoder(&self) -> &str {
        self.h264_encoder.as_deref().unwrap_or("libx264")
    }
}

pub fn install_hint() -> String {
    if cfg!(target_os = "windows") {
        "Install it with `winget install Gyan.FFmpeg` (or put ffmpeg.exe and ffprobe.exe \
         next to Vitrine.exe), then restart Vitrine."
            .into()
    } else if cfg!(target_os = "macos") {
        "Install it with `brew install ffmpeg`, then restart Vitrine.".into()
    } else {
        "Install it with your package manager (e.g. `sudo apt install ffmpeg`).".into()
    }
}

/// Finds `ffmpeg`/`ffprobe` and probes which H.264 encoder works.
pub fn discover(resource_dir: Option<&Path>) -> Tools {
    let ffmpeg = locate("ffmpeg", resource_dir);
    let ffprobe = locate("ffprobe", resource_dir);
    let (h264_encoder, ffmpeg_version) = match &ffmpeg {
        Some(bin) => (pick_h264_encoder(bin), read_version(bin)),
        None => (None, None),
    };
    Tools {
        ffmpeg,
        ffprobe,
        h264_encoder,
        ffmpeg_version,
        install_hint: install_hint(),
    }
}

/// Search order: `VITRINE_<TOOL>` env override, a copy bundled with the app,
/// the PATH, then well-known install folders (GUI apps on macOS do not
/// inherit the shell PATH, and winget links may be missing from a PATH that
/// predates the install).
pub fn locate(tool: &str, resource_dir: Option<&Path>) -> Option<PathBuf> {
    let file = format!("{tool}{EXE_SUFFIX}");
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(p) = env::var(format!("VITRINE_{}", tool.to_uppercase())) {
        candidates.push(PathBuf::from(p));
    }
    if let Some(dir) = resource_dir {
        candidates.push(dir.join("ffmpeg").join(&file));
        candidates.push(dir.join(&file));
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&file));
            candidates.push(dir.join("ffmpeg").join("bin").join(&file));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        candidates.extend(env::split_paths(&path).map(|d| d.join(&file)));
    }
    candidates.extend(well_known_dirs().into_iter().map(|d| d.join(&file)));

    candidates.into_iter().find(|c| c.is_file())
}

fn well_known_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft").join("WinGet").join("Links"));
        }
        dirs.push(PathBuf::from(r"C:\ffmpeg\bin"));
        if let Some(pf) = env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(pf).join("ffmpeg").join("bin"));
        }
        if let Some(home) = env::var_os("USERPROFILE") {
            dirs.push(PathBuf::from(&home).join("scoop").join("shims"));
        }
        dirs.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin"));
    } else {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
        dirs.push("/usr/bin".into());
    }
    dirs
}

fn read_version(ffmpeg: &Path) -> Option<String> {
    let out = command(ffmpeg).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .next()
        .map(|l| l.trim_start_matches("ffmpeg version ").split(' ').next().unwrap_or("").to_string())
}

/// Hardware encoders are only listed if the build has them; they can still
/// fail at runtime (no GPU / driver), so each is test-encoded on a tiny clip.
fn pick_h264_encoder(ffmpeg: &Path) -> Option<String> {
    let listed = command(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let preference: &[&str] = if cfg!(target_os = "macos") {
        &["h264_videotoolbox", "libx264"]
    } else {
        // Software x264 gives the most predictable quality; MF is the
        // always-present Windows fallback for builds without x264.
        &["libx264", "h264_mf"]
    };

    preference
        .iter()
        .find(|enc| encoder_listed(&listed, enc) && encoder_works(ffmpeg, enc))
        .map(|s| s.to_string())
}

fn encoder_listed(listing: &str, encoder: &str) -> bool {
    listing
        .lines()
        .any(|l| l.split_whitespace().nth(1) == Some(encoder))
}

fn encoder_works(ffmpeg: &Path, encoder: &str) -> bool {
    command(ffmpeg)
        .args([
            "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i",
            "color=c=black:s=256x256:d=0.1", "-pix_fmt", "yuv420p", "-c:v", encoder, "-f", "null", "-",
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_encoder_listing() {
        let listing = "Encoders:\n V....D libx264              libx264 H.264\n V....D h264_mf  H264 via MediaFoundation\n";
        assert!(encoder_listed(listing, "libx264"));
        assert!(encoder_listed(listing, "h264_mf"));
        assert!(!encoder_listed(listing, "h264_nvenc"));
        // Must match the name column exactly, not a substring.
        assert!(!encoder_listed(listing, "h264"));
    }
}
