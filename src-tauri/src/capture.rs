//! Windows are recorded as their on-screen region: gdigrab's `title=` capture
//! gives black frames for GPU-composited apps (browsers, Electron, UWP).

use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::tools::{command, Tools};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    /// "display" or "window".
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// H.264 4:2:0 needs even sizes.
pub fn capture_region(src: &Source) -> (i32, i32, u32, u32) {
    (src.x, src.y, src.width & !1, src.height & !1)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn gdigrab_args(region: (i32, i32, u32, u32), fps: u32, encoder: &str, output: &Path) -> Vec<String> {
    let (x, y, w, h) = region;
    let mut a: Vec<String> = vec![
        "-hide_banner".into(), "-y".into(), "-f".into(), "gdigrab".into(),
        "-framerate".into(), fps.to_string(), "-draw_mouse".into(), "1".into(),
        "-offset_x".into(), x.to_string(), "-offset_y".into(), y.to_string(),
        "-video_size".into(), format!("{w}x{h}"), "-i".into(), "desktop".into(),
    ];
    a.extend(record_encoder_args(encoder));
    a.push(output.to_string_lossy().into_owned());
    a
}

#[cfg_attr(windows, allow(dead_code))]
/// `display` is the X server name, e.g. `:0`. Offsets are root-window pixels.
pub fn x11grab_args(
    display: &str,
    region: (i32, i32, u32, u32),
    fps: u32,
    encoder: &str,
    output: &Path,
) -> Vec<String> {
    let (x, y, w, h) = region;
    let mut a: Vec<String> = vec![
        "-hide_banner".into(), "-y".into(), "-f".into(), "x11grab".into(),
        "-framerate".into(), fps.to_string(), "-draw_mouse".into(), "1".into(),
        "-video_size".into(), format!("{w}x{h}"), "-i".into(), format!("{display}+{x},{y}"),
    ];
    a.extend(record_encoder_args(encoder));
    a.push(output.to_string_lossy().into_owned());
    a
}

fn record_encoder_args(encoder: &str) -> Vec<String> {
    match encoder {
        "h264_mf" => ["-c:v", "h264_mf", "-b:v", "20M", "-pix_fmt", "nv12"].map(String::from).to_vec(),
        _ => ["-c:v", "libx264", "-preset", "ultrafast", "-crf", "18", "-pix_fmt", "yuv420p"]
            .map(String::from)
            .to_vec(),
    }
}

struct Recording {
    child: Child,
    stdin: Option<ChildStdin>,
    output: PathBuf,
    started: Instant,
}

#[derive(Default)]
pub struct CaptureState {
    current: Mutex<Option<Recording>>,
}

impl CaptureState {
    pub fn is_recording(&self) -> bool {
        self.current.lock().unwrap().is_some()
    }

    pub fn start(&self, tools: &Tools, source: &Source, output: PathBuf, fps: u32) -> Result<(), String> {
        let mut guard = self.current.lock().unwrap();
        if guard.is_some() {
            return Err("A recording is already in progress.".into());
        }
        let fresh = platform::refresh(source)?;
        if let Some(dir) = output.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let region = capture_region(&fresh);
        if region.2 < 16 || region.3 < 16 {
            return Err("That source is too small to record.".into());
        }

        let mut cmd = command(tools.ffmpeg()?);
        #[cfg(windows)]
        cmd.args(gdigrab_args(region, fps, tools.encoder(), &output))
            // Make ffmpeg DPI-aware so offsets and sizes are physical pixels
            // on scaled (125%/150%…) displays, matching Win32 coordinates.
            .env("__COMPAT_LAYER", "HighDpiAware");
        #[cfg(not(windows))]
        cmd.args(x11grab_args(&platform::x_display(), region, fps, tools.encoder(), &output));
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("Could not start ffmpeg: {e}"))?;

        std::thread::sleep(Duration::from_millis(400));
        if let Ok(Some(status)) = child.try_wait() {
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                use std::io::Read;
                let _ = e.read_to_string(&mut err);
            }
            let tail: Vec<&str> = err.lines().rev().take(4).collect();
            return Err(format!(
                "Recording failed to start ({status}): {}",
                tail.into_iter().rev().collect::<Vec<_>>().join(" ")
            ));
        }
        // Keep draining stderr so ffmpeg never blocks on it.
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                use std::io::Read;
                let mut sink = Vec::new();
                let _ = std::io::BufReader::new(err).read_to_end(&mut sink);
            });
        }

        let stdin = child.stdin.take();
        *guard = Some(Recording { child, stdin, output, started: Instant::now() });
        Ok(())
    }

    /// `q` lets ffmpeg finalise the MP4; kill only if it does not exit.
    pub fn stop(&self) -> Result<(PathBuf, f64), String> {
        let mut rec = self
            .current
            .lock()
            .unwrap()
            .take()
            .ok_or("Nothing is being recorded.")?;
        let elapsed = rec.started.elapsed().as_secs_f64();
        if let Some(mut stdin) = rec.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match rec.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
                _ => {
                    let _ = rec.child.kill();
                    let _ = rec.child.wait();
                    break;
                }
            }
        }
        let ok = std::fs::metadata(&rec.output).map(|m| m.len() > 0).unwrap_or(false);
        if !ok {
            return Err("The recording produced no video.".into());
        }
        Ok((rec.output, elapsed))
    }
}

pub use platform::{list_sources, set_capture_excluded};
#[cfg(target_os = "linux")]
pub use platform::{grab_bgra, window_icon_bgra};

#[cfg(windows)]
mod platform {
    use super::Source;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow,
        SetWindowDisplayAffinity, ShowWindow, GWL_EXSTYLE, GW_OWNER, MONITORINFOF_PRIMARY,
        SW_RESTORE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_TOOLWINDOW,
    };

    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    unsafe extern "system" fn monitor_cb(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let out = unsafe { &mut *(data as *mut Vec<Source>) };
        let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO) } != 0 {
            let r = info.monitorInfo.rcMonitor;
            let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            let device = from_wide(&info.szDevice);
            let n = out.iter().filter(|s| s.kind == "display").count() + 1;
            out.push(Source {
                id: format!("display:{device}"),
                name: format!(
                    "Display {n}{} — {}×{}",
                    if primary { " (primary)" } else { "" },
                    r.right - r.left,
                    r.bottom - r.top
                ),
                kind: "display".into(),
                x: r.left,
                y: r.top,
                width: (r.right - r.left) as u32,
                height: (r.bottom - r.top) as u32,
                primary,
            });
        }
        TRUE
    }

    fn window_rect(hwnd: HWND) -> Option<RECT> {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut r as *mut _ as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
        };
        (hr == 0 && r.right > r.left && r.bottom > r.top).then_some(r)
    }

    fn is_app_window(hwnd: HWND) -> bool {
        unsafe {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return false;
            }
            if !GetWindow(hwnd, GW_OWNER).is_null() {
                return false;
            }
            if (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW != 0 {
                return false;
            }
            let mut cloaked: u32 = 0;
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut _ as *mut c_void,
                4,
            );
            if cloaked != 0 {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            pid != std::process::id()
        }
    }

    unsafe extern "system" fn window_cb(hwnd: HWND, data: LPARAM) -> BOOL {
        let out = unsafe { &mut *(data as *mut Vec<Source>) };
        if !is_app_window(hwnd) {
            return TRUE;
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return TRUE;
        }
        let mut buf = vec![0u16; len as usize + 1];
        unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let title = from_wide(&buf);
        // Shell surfaces that are technically visible top-level windows.
        if matches!(title.as_str(), "Program Manager" | "Windows Input Experience") {
            return TRUE;
        }
        if let Some(r) = window_rect(hwnd) {
            if r.right - r.left >= 64 && r.bottom - r.top >= 64 {
                out.push(Source {
                    id: format!("window:{}", hwnd as isize),
                    name: title,
                    kind: "window".into(),
                    x: r.left,
                    y: r.top,
                    width: (r.right - r.left) as u32,
                    height: (r.bottom - r.top) as u32,
                    primary: false,
                });
            }
        }
        TRUE
    }

    pub fn list_sources() -> Result<Vec<Source>, String> {
        let mut displays: Vec<Source> = Vec::new();
        let mut windows: Vec<Source> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(monitor_cb),
                &mut displays as *mut _ as LPARAM,
            );
            EnumWindows(Some(window_cb), &mut windows as *mut _ as LPARAM);
        }
        displays.sort_by_key(|d| (!d.primary, d.x, d.y));
        displays.extend(windows);
        Ok(displays)
    }

    pub fn refresh(src: &Source) -> Result<Source, String> {
        if let Some(raw) = src.id.strip_prefix("window:") {
            let hwnd = raw.parse::<isize>().map_err(|_| "Bad window id")? as HWND;
            if unsafe { IsWindow(hwnd) } == 0 {
                return Err("That window was closed. Refresh the list.".into());
            }
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
            let r = window_rect(hwnd).ok_or("Could not read the window position.")?;
            return Ok(Source {
                x: r.left,
                y: r.top,
                width: (r.right - r.left) as u32,
                height: (r.bottom - r.top) as u32,
                ..src.clone()
            });
        }
        list_sources()?
            .into_iter()
            .find(|s| s.id == src.id)
            .ok_or_else(|| "That display is no longer connected. Refresh the list.".into())
    }

    /// Keeps the recording pill out of the video. Windows 10 2004+.
    pub fn set_capture_excluded(hwnd: isize, excluded: bool) -> Result<(), String> {
        let affinity = if excluded { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let ok = unsafe { SetWindowDisplayAffinity(hwnd as HWND, affinity) };
        if ok == 0 {
            Err("This version of Windows cannot hide the window from capture.".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "capture_x11.rs"]
mod platform;

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Source;

    const MSG: &str = "Screen recording is not available on this system yet. Import a video instead.";

    pub fn list_sources() -> Result<Vec<Source>, String> {
        Ok(Vec::new())
    }

    pub fn refresh(_: &Source) -> Result<Source, String> {
        Err(MSG.into())
    }

    pub fn set_capture_excluded(_: isize, _: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn x_display() -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_is_even_and_keeps_negative_offsets() {
        let s = Source {
            id: "display:x".into(), name: "Left".into(), kind: "display".into(),
            x: -1920, y: -11, width: 1921, height: 1081, primary: false,
        };
        assert_eq!(capture_region(&s), (-1920, -11, 1920, 1080));
    }

    #[test]
    fn gdigrab_command_line() {
        let a = gdigrab_args((10, 20, 1280, 720), 30, "libx264", Path::new("out.mp4"));
        let s = a.join(" ");
        assert!(s.contains("-f gdigrab -framerate 30"));
        assert!(s.contains("-offset_x 10 -offset_y 20 -video_size 1280x720 -i desktop"));
        assert!(s.contains("-preset ultrafast"));
        assert_eq!(a.last().unwrap(), "out.mp4");
    }

    #[test]
    fn x11grab_command_line() {
        let a = x11grab_args(":1", (1920, 0, 2560, 1440), 30, "libx264", Path::new("out.mp4"));
        let s = a.join(" ");
        assert!(s.contains("-f x11grab -framerate 30 -draw_mouse 1"));
        assert!(s.contains("-video_size 2560x1440 -i :1+1920,0"));
        assert_eq!(a.last().unwrap(), "out.mp4");
    }
}
