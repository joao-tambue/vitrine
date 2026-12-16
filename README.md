# Vitrine

Turn screen recordings into polished, device‑framed showcase videos.

Record a screen or window (or import any video), drop it into a phone, tablet,
laptop or browser frame, or keep it frameless with rounded corners and a soft
shadow, pick a background, aspect ratio and trim, and export an H.264 MP4.

Built with **Tauri 2** (Rust) + **React/TypeScript**, using **FFmpeg** for
recording and compositing.

> Vitrine is a clean‑room re‑implementation of the ideas in
> [XowCase](https://github.com/IldySilva/xowcase) (Flutter + Swift), studied
> from its behaviour. No code or assets were copied: the device frames are
> drawn in code, and you can bring your own PNG mockups.

## Features

- **Record** (Windows): any display or app window, via FFmpeg `gdigrab`. The
  window shrinks to a small always‑on‑top pill that is hidden from the
  recording itself (`WDA_EXCLUDEFROMCAPTURE`).
- **Import** any video FFmpeg can read (drag & drop works too). Formats the
  webview cannot play (MOV, MKV, HEVC, ProRes, 10‑bit…) get a quick H.264
  preview copy; exports always read the original file.
- **Device frames**: 11 built‑in vector frames (phones, tablets, laptops,
  browser windows; portrait and landscape), plus **your own PNG frames**, 
  point Vitrine at a folder and it detects each mockup's transparent screen
  and corner radius automatically.
- **Frameless** mode with corner radius and drop shadow.
- **Backgrounds** (solid, gradients, custom colour), **padding**, **aspect
  ratio** (Auto, 9:16, 4:5, 3:4, 1:1, 16:9), **quality** (720p / 1080p / 4K),
  **crop** presets (top/bottom half, middle) and custom crop.
- **Trim** timeline with draggable in/out handles. Shortcuts: `Space`
  play/pause, `←/→` frame step (`Shift` = 5 s), `I`/`O` set in/out.
- **Export** with live progress and cancel; WYSIWYG, the preview and FFmpeg
  use the same layout numbers.

## Requirements

- **FFmpeg + ffprobe** at runtime:
  - Windows: `winget install Gyan.FFmpeg`
  - macOS: `brew install ffmpeg` · Linux: `sudo apt install ffmpeg`

  Vitrine looks in `VITRINE_FFMPEG`/`VITRINE_FFPROBE`, next to the app
  executable, on `PATH`, and in common install folders (WinGet links, Scoop,
  Chocolatey, `C:\ffmpeg\bin`, Homebrew).
- To build: [Rust](https://rustup.rs), Node.js 20+, and the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/) (on Windows:
  Visual Studio Build Tools with “Desktop development with C++”, WebView2).

## Develop

```bash
npm install
npm run tauri dev       # run the app
npm test                # TypeScript unit tests (layout maths)
cd src-tauri && cargo test   # Rust unit tests (filter graph, frame detection, probing…)
npm run tauri build     # installers in src-tauri/target/release/bundle
```

## Device frames

Vitrine draws a few generic frames in code. For real devices, download the
frame library once:

```sh
npm run frames:fetch                  # about 100 frames, ~80 MB
npm run frames:fetch -- --only=pixel  # or just one group: iphone, ipad, mac, pixel
```

The frames land in the app's data folder (`%LOCALAPPDATA%\app.vitrine.desktop\frames`
on Windows) and the editor loads them on its own. They are never committed or
bundled:

- **iPhone, iPad, Mac**: Apple Design Resources product bezels (via the PNG
  exports in [blaineam/Monkr](https://github.com/blaineam/Monkr)). Apple only
  licenses these for mock-ups of software that runs on Apple operating systems.
- **Google Pixel**: Android Studio device art (AOSP), Apache License 2.0.

Any other PNG with a transparent screen works too: pick its folder under
"Add frames folder…" in the editor.

## How it works

```
React UI ──invoke──▶ Rust commands ──spawn──▶ ffmpeg / ffprobe
   │                    │
   │ layout.ts           ├─ tools.rs    find ffmpeg, pick H.264 encoder (libx264 → h264_mf / videotoolbox)
   │ (shared maths)      ├─ media.rs    ffprobe JSON, preview proxy, -progress parsing
   │ render.ts           ├─ export.rs   filter graph + encode, progress events, cancel
   │ (PNG layers)        ├─ capture.rs  Win32 monitors/windows, gdigrab recording
   │ frames.ts           └─ frames.rs   PNG frame scan: screen-hole flood fill + corner radius
```

**Export pipeline.** `layout.ts` computes integer output‑pixel geometry
(canvas, device, screen hole, crop, position). The UI renders three still
layers with Canvas 2D, background (+ shadow), the rounded screen mask, and
the device frame, and Rust runs one FFmpeg pass:

```
video → scale/crop to the hole → alphamerge(mask)
      → overlay into a transparent device canvas → frame on top
      → crop (device crop) → overlay on background → H.264 (yuv420p, +faststart)
```

**Frame detection.** For a PNG mockup, the screen is the transparent region
connected to the image centre (flood fill, ignoring regions that leak to the
border). The corner radius is estimated from the diagonal distance between
the hole's bounding‑box corner and the fill: `r = t / (1 − 1/√2)`. Results
are cached by file size + mtime.

## Releases

CI (`.github/workflows/ci.yml`) runs the type check, the TypeScript and Rust
tests, and a debug build on Windows and Ubuntu for every pull request and push
to `main`.

The version lives in `package.json` only (`tauri.conf.json` reads it, and
`npm version` copies it into `Cargo.toml`/`Cargo.lock`). To ship:

```bash
npm version 0.2.0       # bumps, commits "0.2.0" and tags v0.2.0
git push --follow-tags  # the tag starts .github/workflows/release.yml
```

The release workflow builds the Windows installer (`.exe`, NSIS) and the Linux
packages (`.deb`, `.rpm`, `.AppImage`, built on Ubuntu 22.04 so they run on
glibc 2.35+), attaches them with a `SHA256SUMS` file to a **draft** GitHub
Release, and stops. Review the draft, then press *Publish release*. Tags with a
suffix (`v0.2.0-beta.1`) become pre-releases.

## Roadmap

Windows, Linux and macOS packaging plan: [docs/PLANO_MULTIPLATAFORMA.md](docs/PLANO_MULTIPLATAFORMA.md).

## Notes & limits

- Screen recording works on Windows (gdigrab) and on Linux in X11 sessions
  (x11grab). On Linux Wayland and on macOS the app is import‑only for now; set
  `VITRINE_FORCE_X11=1` to try X11 capture under XWayland anyway. On X11 the
  recording pill cannot be hidden from a full‑screen capture.
- Window recording captures the window's on‑screen rectangle (the window is
  brought to the front), which avoids the black frames GPU‑composited apps
  produce with per‑window capture.
- No audio recording yet; imported videos keep their audio track.
