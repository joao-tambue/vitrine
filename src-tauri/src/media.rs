//! Probing videos and preparing a preview copy the webview can play.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

use serde::{Deserialize, Serialize};

use crate::tools::{command, Tools};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    /// Display size (rotation already applied).
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: f64,
    pub codec: String,
    pub pix_fmt: String,
    pub has_audio: bool,
}

pub fn probe(tools: &Tools, path: &Path) -> Result<VideoInfo, String> {
    let out = command(tools.ffprobe()?)
        .args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"])
        .arg(path)
        .output()
        .map_err(|e| format!("Could not run ffprobe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "This file could not be read as a video: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_probe(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_probe(json: &str) -> Result<VideoInfo, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Unexpected ffprobe output: {e}"))?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .ok_or("The file has no video stream.")?;

    let mut width = video["width"].as_u64().unwrap_or(0) as u32;
    let mut height = video["height"].as_u64().unwrap_or(0) as u32;
    if width == 0 || height == 0 {
        return Err("The video stream has no dimensions.".into());
    }
    if rotation(video).rem_euclid(180) == 90 {
        std::mem::swap(&mut width, &mut height);
    }

    let duration = video["duration"]
        .as_str()
        .or_else(|| v["format"]["duration"].as_str())
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let fps = video["avg_frame_rate"]
        .as_str()
        .and_then(parse_rate)
        .or_else(|| video["r_frame_rate"].as_str().and_then(parse_rate))
        .unwrap_or(30.0);

    Ok(VideoInfo {
        width,
        height,
        duration,
        fps,
        codec: video["codec_name"].as_str().unwrap_or("").to_string(),
        pix_fmt: video["pix_fmt"].as_str().unwrap_or("").to_string(),
        has_audio: streams.iter().any(|s| s["codec_type"] == "audio"),
    })
}

fn rotation(stream: &serde_json::Value) -> i64 {
    if let Some(r) = stream["tags"]["rotate"].as_str().and_then(|r| r.parse::<i64>().ok()) {
        return r;
    }
    stream["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find_map(|sd| sd["rotation"].as_f64()))
        .map(|r| r.round() as i64)
        .unwrap_or(0)
}

fn parse_rate(rate: &str) -> Option<f64> {
    let (n, d) = rate.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d > 0.0 && n > 0.0).then(|| n / d)
}

/// Chromium (WebView2/WebKit) plays H.264/VP9/AV1 8-bit in MP4/WebM. Anything
/// else (MOV, MKV, HEVC, ProRes, 10-bit…) gets a preview proxy; exports
/// always read the original file.
pub fn webview_can_play(path: &Path, info: &VideoInfo) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let container_ok = matches!(ext.as_str(), "mp4" | "m4v" | "webm");
    let codec_ok = matches!(info.codec.as_str(), "h264" | "vp8" | "vp9" | "av1");
    let pix_ok = matches!(info.pix_fmt.as_str(), "yuv420p" | "yuvj420p" | "");
    container_ok && codec_ok && pix_ok
}

/// Transcodes a lightweight H.264 copy for previewing, reporting progress.
pub fn make_preview_proxy(
    tools: &Tools,
    input: &Path,
    output: &Path,
    duration: f64,
    on_progress: impl FnMut(f64),
) -> Result<(), String> {
    let child = command(tools.ffmpeg()?)
        .args(["-hide_banner", "-y", "-nostats", "-progress", "pipe:1", "-i"])
        .arg(input)
        .args([
            "-map", "0:v:0", "-map", "0:a:0?",
            // Cap the long side at 1920 to keep the proxy quick to make.
            "-vf", "scale='if(gt(iw,ih),min(1920,iw),-2)':'if(gt(iw,ih),-2,min(1920,ih))'",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p",
            "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart",
        ])
        .arg(output)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start ffmpeg: {e}"))?;
    wait_with_progress(child, duration, on_progress)
}

/// Reads `-progress pipe:1` output until ffmpeg exits. Returns ffmpeg's last
/// stderr lines on failure.
pub fn wait_with_progress(
    mut child: Child,
    duration: f64,
    mut on_progress: impl FnMut(f64),
) -> Result<(), String> {
    // Drain stderr on its own thread so ffmpeg never blocks on a full pipe.
    let stderr = child.stderr.take();
    let stderr_reader = std::thread::spawn(move || {
        let mut tail: Vec<String> = Vec::new();
        if let Some(err) = stderr {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                tail.push(line);
                if tail.len() > 12 {
                    tail.remove(0);
                }
            }
        }
        tail.join("\n")
    });

    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(p) = parse_progress_line(&line, duration) {
                on_progress(p);
            }
        }
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    let tail = stderr_reader.join().unwrap_or_default();
    if status.success() {
        on_progress(1.0);
        Ok(())
    } else {
        Err(if tail.trim().is_empty() {
            format!("ffmpeg stopped ({status})")
        } else {
            tail
        })
    }
}

/// `out_time_us=12345678` (microseconds; `out_time_ms` is also µs) → 0..1.
pub fn parse_progress_line(line: &str, duration: f64) -> Option<f64> {
    let (key, value) = line.trim().split_once('=')?;
    if key == "progress" && value == "end" {
        return Some(1.0);
    }
    if key != "out_time_us" && key != "out_time_ms" {
        return None;
    }
    let micros = value.parse::<f64>().ok()?;
    if duration <= 0.0 || micros < 0.0 {
        return None;
    }
    Some((micros / 1_000_000.0 / duration).clamp(0.0, 1.0))
}

pub fn proxy_path(cache_dir: &Path, input: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    input.hash(&mut h);
    if let Ok(meta) = std::fs::metadata(input) {
        meta.len().hash(&mut h);
        if let Ok(m) = meta.modified() {
            m.hash(&mut h);
        }
    }
    cache_dir.join(format!("preview-{:016x}.mp4", h.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBE: &str = r#"{
      "streams": [
        {"codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080,
         "pix_fmt": "yuv420p", "avg_frame_rate": "30000/1001", "duration": "12.5",
         "disposition": {"attached_pic": 0}},
        {"codec_type": "audio", "codec_name": "aac"}
      ],
      "format": {"duration": "12.6"}
    }"#;

    #[test]
    fn parses_ffprobe_json() {
        let info = parse_probe(PROBE).unwrap();
        assert_eq!((info.width, info.height), (1920, 1080));
        assert!((info.fps - 29.97).abs() < 0.01);
        assert_eq!(info.duration, 12.5);
        assert!(info.has_audio);
    }

    #[test]
    fn applies_rotation_from_side_data() {
        let json = r#"{"streams":[{"codec_type":"video","codec_name":"h264","width":1920,
          "height":1080,"avg_frame_rate":"30/1","side_data_list":[{"rotation":-90}]}],
          "format":{"duration":"3"}}"#;
        let info = parse_probe(json).unwrap();
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!(info.duration, 3.0);
        assert!(!info.has_audio);
    }

    #[test]
    fn rejects_audio_only_files() {
        let json = r#"{"streams":[{"codec_type":"audio"}],"format":{}}"#;
        assert!(parse_probe(json).is_err());
    }

    #[test]
    fn decides_when_a_proxy_is_needed() {
        let mut info = parse_probe(PROBE).unwrap();
        assert!(webview_can_play(Path::new("a.mp4"), &info));
        assert!(!webview_can_play(Path::new("a.mov"), &info));
        info.codec = "hevc".into();
        assert!(!webview_can_play(Path::new("a.mp4"), &info));
    }

    #[test]
    fn parses_progress_lines() {
        assert_eq!(parse_progress_line("out_time_us=5000000", 10.0), Some(0.5));
        assert_eq!(parse_progress_line("out_time_ms=20000000", 10.0), Some(1.0));
        assert_eq!(parse_progress_line("progress=end", 10.0), Some(1.0));
        assert_eq!(parse_progress_line("out_time_us=N/A", 10.0), None);
        assert_eq!(parse_progress_line("frame=12", 10.0), None);
    }
}
