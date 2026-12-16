mod capture;
mod export;
mod frames;
mod media;
mod thumbs;
mod tools;

use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use capture::{CaptureState, Source};
use export::{ExportJob, ExportState};
use frames::FrameInfo;
use media::VideoInfo;
use tools::Tools;

struct AppState {
    tools: RwLock<Tools>,
    export: ExportState,
    capture: CaptureState,
}

type CmdResult<T> = Result<T, String>;

fn cache_dir(app: &AppHandle) -> CmdResult<PathBuf> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn videos_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .video_dir()
        .or_else(|_| app.path().download_dir())
        .or_else(|_| app.path().home_dir())
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("Vitrine")
}

fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn allow_asset(app: &AppHandle, path: &Path) -> CmdResult<()> {
    app.asset_protocol_scope().allow_file(path).map_err(|e| e.to_string())
}

fn tools(state: &State<'_, AppState>) -> Tools {
    state.tools.read().unwrap().clone()
}

#[tauri::command]
async fn get_tools(app: AppHandle, state: State<'_, AppState>, refresh: bool) -> CmdResult<Tools> {
    if refresh {
        let res = app.path().resource_dir().ok();
        let found = tauri::async_runtime::spawn_blocking(move || tools::discover(res.as_deref()))
            .await
            .map_err(|e| e.to_string())?;
        *state.tools.write().unwrap() = found;
    }
    Ok(tools(&state))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenedVideo {
    path: PathBuf,
    preview_path: PathBuf,
    info: VideoInfo,
    proxied: bool,
}

#[tauri::command]
async fn open_video(app: AppHandle, state: State<'_, AppState>, path: PathBuf) -> CmdResult<OpenedVideo> {
    let tools = tools(&state);
    let cache = cache_dir(&app)?;
    let app2 = app.clone();
    let opened = tauri::async_runtime::spawn_blocking(move || -> CmdResult<OpenedVideo> {
        let info = media::probe(&tools, &path)?;
        if media::webview_can_play(&path, &info) {
            return Ok(OpenedVideo { preview_path: path.clone(), path, info, proxied: false });
        }
        let proxy = media::proxy_path(&cache, &path);
        if !proxy.is_file() {
            let tmp = proxy.with_extension("part.mp4");
            media::make_preview_proxy(&tools, &path, &tmp, info.duration, |p| {
                let _ = app2.emit("prepare-progress", p);
            })?;
            std::fs::rename(&tmp, &proxy).map_err(|e| e.to_string())?;
        }
        Ok(OpenedVideo { preview_path: proxy, path, info, proxied: true })
    })
    .await
    .map_err(|e| e.to_string())??;
    allow_asset(&app, &opened.preview_path)?;
    Ok(opened)
}

#[tauri::command]
fn write_render_layer(app: AppHandle, request: tauri::ipc::Request<'_>) -> CmdResult<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw bytes.".into());
    };
    let name = request
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("layer.png");
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    let dir = cache_dir(&app)?.join("render");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(if safe.is_empty() { "layer.png".into() } else { safe });
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[tauri::command]
async fn export_video(app: AppHandle, state: State<'_, AppState>, job: ExportJob) -> CmdResult<PathBuf> {
    let tools = tools(&state);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        export::run(&tools, &state.export, &job, |p| {
            let _ = handle.emit("export-progress", p);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel_export(state: State<'_, AppState>) -> bool {
    state.export.cancel()
}

#[tauri::command]
fn default_export_path(app: AppHandle) -> PathBuf {
    videos_dir(&app).join(format!("Vitrine-{}.mp4", stamp()))
}

#[tauri::command]
async fn list_sources() -> CmdResult<Vec<Source>> {
    tauri::async_runtime::spawn_blocking(capture::list_sources)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn source_thumbnail(source: Source, max_size: Option<u32>) -> CmdResult<thumbs::Thumbnail> {
    let max = max_size.unwrap_or(480).clamp(64, 1280);
    tauri::async_runtime::spawn_blocking(move || thumbs::thumbnail(&source, max))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn start_recording(app: AppHandle, state: State<'_, AppState>, source: Source, fps: u32) -> CmdResult<PathBuf> {
    let tools = tools(&state);
    let output = videos_dir(&app).join("Recordings").join(format!("recording-{}.mp4", stamp()));
    let handle = app.clone();
    let out = output.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.state::<AppState>().capture.start(&tools, &source, out, fps.clamp(10, 60))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(output)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Recorded {
    path: PathBuf,
    seconds: f64,
}

#[tauri::command]
async fn stop_recording(app: AppHandle) -> CmdResult<Recorded> {
    let handle = app.clone();
    let (path, seconds) = tauri::async_runtime::spawn_blocking(move || handle.state::<AppState>().capture.stop())
        .await
        .map_err(|e| e.to_string())??;
    Ok(Recorded { path, seconds })
}

#[tauri::command]
fn set_capture_excluded(window: WebviewWindow, excluded: bool) -> CmdResult<()> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        capture::set_capture_excluded(hwnd.0 as isize, excluded)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, excluded);
        Ok(())
    }
}

#[tauri::command]
fn frame_library_dir(app: AppHandle) -> CmdResult<Option<PathBuf>> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("frames");
    Ok(dir.is_dir().then_some(dir))
}

#[tauri::command]
async fn scan_frames(app: AppHandle, dir: PathBuf) -> CmdResult<Vec<FrameInfo>> {
    let cache_file = cache_dir(&app)?.join("frames-cache.json");
    let scan_dir = dir.clone();
    let thumbs = frames::thumbs_dir(&cache_file);
    let found = tauri::async_runtime::spawn_blocking(move || frames::scan(&scan_dir, &cache_file))
        .await
        .map_err(|e| e.to_string())??;
    app.asset_protocol_scope()
        .allow_directory(&dir, true)
        .map_err(|e| e.to_string())?;
    if thumbs.is_dir() {
        app.asset_protocol_scope()
            .allow_directory(&thumbs, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(found)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let res = app.path().resource_dir().ok();
            app.manage(AppState {
                tools: RwLock::new(tools::discover(res.as_deref())),
                export: ExportState::default(),
                capture: CaptureState::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tools,
            open_video,
            write_render_layer,
            export_video,
            cancel_export,
            default_export_path,
            list_sources,
            source_thumbnail,
            start_recording,
            stop_recording,
            set_capture_excluded,
            scan_frames,
            frame_library_dir,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Vitrine")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<AppState>() {
                    if state.capture.is_recording() {
                        let _ = state.capture.stop();
                    }
                    state.export.cancel();
                }
            }
        });
}
