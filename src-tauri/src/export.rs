//! Composites the final video with FFmpeg.
//!
//! The frontend computes the layout (the same numbers that drive the live
//! preview) and renders three still layers as PNG: the background (with the
//! drop shadow baked in), the screen mask (rounded corners) and, for device
//! mockups, the device frame. FFmpeg only has to scale, mask and stack them.
//!
//! ```text
//! video ─scale/crop→ hole size ─alphamerge(mask)→ screen
//!   [device] transparent canvas ← screen @ hole, ← frame on top
//! device ─crop(visible)→ overlay onto background @ pos → H.264
//! ```

use std::path::PathBuf;
use std::process::{ChildStdin, Stdio};
use std::sync::Mutex;

use serde::Deserialize;

use crate::media::wait_with_progress;
use crate::tools::{command, Tools};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportJob {
    pub source: PathBuf,
    pub output: PathBuf,
    pub trim_start: f64,
    pub trim_end: f64,
    pub fps: f64,
    pub has_audio: bool,
    pub bitrate_kbps: u32,
    pub background_png: PathBuf,
    pub mask_png: PathBuf,
    pub frame_png: Option<PathBuf>,
    pub layout: ExportLayout,
}

/// Integer pixel geometry of the output, all in output-canvas pixels.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportLayout {
    pub canvas_w: u32,
    pub canvas_h: u32,
    /// The device (frame image, or the video itself when frameless).
    pub device_w: u32,
    pub device_h: u32,
    /// Where the video sits inside the device.
    pub hole_x: u32,
    pub hole_y: u32,
    pub hole_w: u32,
    pub hole_h: u32,
    /// The part of the device that stays visible ("Device crop").
    pub crop_x: u32,
    pub crop_y: u32,
    pub crop_w: u32,
    pub crop_h: u32,
    /// Top-left of the visible part on the canvas.
    pub pos_x: i32,
    pub pos_y: i32,
}

impl ExportLayout {
    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            self.canvas_w, self.canvas_h, self.device_w, self.device_h,
            self.hole_w, self.hole_h, self.crop_w, self.crop_h,
        ];
        if positive.iter().any(|&v| v < 2) {
            return Err("Layout has an empty area.".into());
        }
        if self.canvas_w % 2 != 0 || self.canvas_h % 2 != 0 {
            return Err("Output size must be even for H.264.".into());
        }
        if self.canvas_w > 8192 || self.canvas_h > 8192 {
            return Err("Output is larger than 8192px.".into());
        }
        if self.hole_x + self.hole_w > self.device_w || self.hole_y + self.hole_h > self.device_h {
            return Err("Screen area falls outside the device.".into());
        }
        if self.crop_x + self.crop_w > self.device_w || self.crop_y + self.crop_h > self.device_h {
            return Err("Crop falls outside the device.".into());
        }
        Ok(())
    }
}

pub fn build_filter_graph(layout: &ExportLayout, fps: f64, framed: bool) -> String {
    let l = layout;
    let fps = format_fps(fps);
    let mut g = Vec::new();
    g.push(format!(
        "[0:v]scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},setsar=1,format=rgba[vid]",
        w = l.hole_w,
        h = l.hole_h
    ));
    g.push(format!("[2:v]scale={}:{},format=gray[mask]", l.hole_w, l.hole_h));
    g.push("[vid][mask]alphamerge[screen]".into());
    if framed {
        g.push(format!(
            "color=c=black@0.0:s={}x{}:r={fps},format=rgba[base]",
            l.device_w, l.device_h
        ));
        g.push(format!(
            "[base][screen]overlay={}:{}:shortest=1:format=auto[inset]",
            l.hole_x, l.hole_y
        ));
        g.push(format!("[3:v]scale={}:{},format=rgba[bezel]", l.device_w, l.device_h));
        g.push("[inset][bezel]overlay=0:0:format=auto[device]".into());
    } else {
        g.push("[screen]null[device]".into());
    }
    g.push(format!(
        "[device]crop={}:{}:{}:{}[visible]",
        l.crop_w, l.crop_h, l.crop_x, l.crop_y
    ));
    g.push(format!("[1:v]scale={}:{},format=rgba[bg]", l.canvas_w, l.canvas_h));
    g.push(format!(
        "[bg][visible]overlay={}:{}:shortest=1:format=auto,format=yuv420p[out]",
        l.pos_x, l.pos_y
    ));
    g.join(";")
}

fn format_fps(fps: f64) -> String {
    let fps = if fps.is_finite() && fps > 1.0 { fps.min(60.0) } else { 30.0 };
    format!("{}", (fps * 1000.0).round() / 1000.0)
}

pub fn encoder_args(encoder: &str, bitrate_kbps: u32) -> Vec<String> {
    let b = bitrate_kbps.max(500);
    let v: Vec<String> = match encoder {
        "h264_videotoolbox" => vec![
            "-c:v".into(), encoder.into(), "-b:v".into(), format!("{b}k"),
            "-allow_sw".into(), "1".into(), "-pix_fmt".into(), "yuv420p".into(),
        ],
        "h264_mf" => vec![
            "-c:v".into(), encoder.into(), "-b:v".into(), format!("{b}k"),
            "-pix_fmt".into(), "nv12".into(),
        ],
        // libx264: constant quality, capped by the chosen bitrate.
        _ => vec![
            "-c:v".into(), "libx264".into(), "-preset".into(), "medium".into(),
            "-crf".into(), "18".into(), "-maxrate".into(), format!("{b}k"),
            "-bufsize".into(), format!("{}k", b * 2), "-pix_fmt".into(), "yuv420p".into(),
        ],
    };
    v
}

pub fn build_args(job: &ExportJob, encoder: &str) -> Vec<String> {
    let dur = (job.trim_end - job.trim_start).max(0.1);
    let dur_s = format!("{dur:.3}");
    let fps = format_fps(job.fps);
    let path = |p: &PathBuf| p.to_string_lossy().into_owned();

    let mut a: Vec<String> = vec![
        "-hide_banner".into(), "-y".into(), "-nostats".into(), "-progress".into(), "pipe:1".into(),
        "-ss".into(), format!("{:.3}", job.trim_start.max(0.0)), "-t".into(), dur_s.clone(),
        "-i".into(), path(&job.source),
    ];
    let mut still = |file: &PathBuf| {
        a.extend([
            "-loop".into(), "1".into(), "-framerate".into(), fps.clone(), "-t".into(),
            dur_s.clone(), "-i".into(), path(file),
        ]);
    };
    still(&job.background_png);
    still(&job.mask_png);
    if let Some(frame) = &job.frame_png {
        still(frame);
    }

    a.extend([
        "-filter_complex".into(),
        build_filter_graph(&job.layout, job.fps, job.frame_png.is_some()),
        "-map".into(), "[out]".into(),
    ]);
    if job.has_audio {
        a.extend(["-map".into(), "0:a:0?".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
    }
    a.extend(encoder_args(encoder, job.bitrate_kbps));
    a.extend(["-r".into(), fps, "-movflags".into(), "+faststart".into(), path(&job.output)]);
    a
}

/// The running export, so the UI can cancel it. FFmpeg stops cleanly when it
/// reads `q` on stdin, which works the same on every OS.
#[derive(Default)]
pub struct ExportState {
    running: Mutex<Option<(ChildStdin, bool)>>,
}

impl ExportState {
    pub fn cancel(&self) -> bool {
        use std::io::Write;
        let mut guard = self.running.lock().unwrap();
        if let Some((stdin, cancelled)) = guard.as_mut() {
            *cancelled = true;
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
            return true;
        }
        false
    }
}

pub fn run(
    tools: &Tools,
    state: &ExportState,
    job: &ExportJob,
    on_progress: impl FnMut(f64),
) -> Result<PathBuf, String> {
    job.layout.validate()?;
    if job.trim_end <= job.trim_start {
        return Err("The trimmed clip is empty.".into());
    }
    if let Some(dir) = job.output.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create output folder: {e}"))?;
    }

    let mut child = command(tools.ffmpeg()?)
        .args(build_args(job, tools.encoder()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start ffmpeg: {e}"))?;

    {
        let mut guard = state.running.lock().unwrap();
        if guard.is_some() {
            let _ = child.kill();
            return Err("Another export is already running.".into());
        }
        *guard = child.stdin.take().map(|s| (s, false));
    }

    let result = wait_with_progress(child, job.trim_end - job.trim_start, on_progress);
    let cancelled = state.running.lock().unwrap().take().map(|(_, c)| c).unwrap_or(false);

    if cancelled {
        let _ = std::fs::remove_file(&job.output);
        return Err("Export cancelled.".into());
    }
    match result {
        Ok(()) => Ok(job.output.clone()),
        Err(e) => {
            let _ = std::fs::remove_file(&job.output);
            Err(format!("FFmpeg failed:\n{e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> ExportLayout {
        ExportLayout {
            canvas_w: 1080, canvas_h: 1920,
            device_w: 800, device_h: 1600,
            hole_x: 50, hole_y: 60, hole_w: 700, hole_h: 1480,
            crop_x: 0, crop_y: 0, crop_w: 800, crop_h: 1600,
            pos_x: 140, pos_y: 160,
        }
    }

    #[test]
    fn framed_graph_stacks_screen_under_bezel() {
        let g = build_filter_graph(&layout(), 30.0, true);
        assert!(g.contains("[0:v]scale=700:1480:force_original_aspect_ratio=increase"));
        assert!(g.contains("[base][screen]overlay=50:60"));
        assert!(g.contains("[3:v]scale=800:1600"));
        assert!(g.contains("[device]crop=800:1600:0:0[visible]"));
        assert!(g.ends_with("[bg][visible]overlay=140:160:shortest=1:format=auto,format=yuv420p[out]"));
    }

    #[test]
    fn frameless_graph_skips_bezel_input() {
        let g = build_filter_graph(&layout(), 30.0, false);
        assert!(!g.contains("[3:v]"));
        assert!(g.contains("[screen]null[device]"));
    }

    #[test]
    fn args_keep_paths_with_spaces_intact() {
        let job = ExportJob {
            source: r"C:\Users\Nome Com Espaço\clip.mov".into(),
            output: r"C:\Users\Nome Com Espaço\out.mp4".into(),
            trim_start: 1.5, trim_end: 4.0, fps: 59.94, has_audio: true, bitrate_kbps: 10_000,
            background_png: "bg.png".into(), mask_png: "mask.png".into(), frame_png: None,
            layout: layout(),
        };
        let args = build_args(&job, "libx264");
        assert!(args.contains(&r"C:\Users\Nome Com Espaço\clip.mov".to_string()));
        assert_eq!(args.last().unwrap(), r"C:\Users\Nome Com Espaço\out.mp4");
        let ss = args.iter().position(|a| a == "-ss").unwrap();
        assert_eq!(args[ss + 1], "1.500");
        assert_eq!(args[ss + 3], "2.500");
        assert!(args.windows(2).any(|w| w[0] == "-map" && w[1] == "0:a:0?"));
        assert!(args.windows(2).any(|w| w[0] == "-maxrate" && w[1] == "10000k"));
    }

    #[test]
    fn validation_rejects_odd_or_overflowing_layouts() {
        let mut l = layout();
        l.canvas_w = 1081;
        assert!(l.validate().is_err());
        let mut l = layout();
        l.crop_x = 100;
        assert!(l.validate().is_err());
        assert!(layout().validate().is_ok());
    }

    #[test]
    fn fps_is_clamped() {
        assert_eq!(format_fps(120.0), "60");
        assert_eq!(format_fps(0.0), "30");
        assert_eq!(format_fps(29.97002997), "29.97");
    }

    /// Full pipeline against a real ffmpeg: `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs ffmpeg + ffprobe installed"]
    fn exports_a_framed_clip_end_to_end() {
        use image::{GrayImage, Luma, Rgba, RgbaImage};

        let tools = crate::tools::discover(None);
        let ffmpeg = tools.ffmpeg().expect("ffmpeg").to_path_buf();
        let dir = std::env::temp_dir().join(format!("vitrine-e2e-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source clip.mp4");
        let ok = command(&ffmpeg)
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=3",
                   "-f", "lavfi", "-i", "sine=d=3", "-shortest", "-pix_fmt", "yuv420p"])
            .arg(&source)
            .status()
            .unwrap();
        assert!(ok.success());

        let l = layout();
        let bg = dir.join("bg.png");
        RgbaImage::from_pixel(l.canvas_w, l.canvas_h, Rgba([160, 140, 210, 255])).save(&bg).unwrap();
        let mask = dir.join("mask.png");
        GrayImage::from_pixel(l.hole_w, l.hole_h, Luma([255])).save(&mask).unwrap();
        let frame = dir.join("frame.png");
        let mut f = RgbaImage::from_pixel(l.device_w, l.device_h, Rgba([30, 30, 34, 255]));
        for y in l.hole_y..l.hole_y + l.hole_h {
            for x in l.hole_x..l.hole_x + l.hole_w {
                f.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        f.save(&frame).unwrap();

        let job = ExportJob {
            source: source.clone(),
            output: dir.join("out.mp4"),
            trim_start: 0.5,
            trim_end: 2.5,
            fps: 30.0,
            has_audio: true,
            bitrate_kbps: 6000,
            background_png: bg,
            mask_png: mask,
            frame_png: Some(frame),
            layout: l,
        };
        let mut last = 0.0;
        let out = run(&tools, &ExportState::default(), &job, |p| last = p).expect("export");
        assert_eq!(last, 1.0);

        let info = crate::media::probe(&tools, &out).unwrap();
        assert_eq!((info.width, info.height), (l.canvas_w, l.canvas_h));
        assert!((info.duration - 2.0).abs() < 0.15, "duration {}", info.duration);
        assert!(info.has_audio);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picks_encoder_specific_flags() {
        assert!(encoder_args("h264_mf", 5000).contains(&"nv12".to_string()));
        assert!(encoder_args("h264_videotoolbox", 5000).contains(&"-allow_sw".to_string()));
        assert!(encoder_args("libx264", 5000).contains(&"-crf".to_string()));
    }
}
