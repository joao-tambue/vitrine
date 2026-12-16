use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FrameInfo {
    pub path: PathBuf,
    pub name: String,
    pub category: String,
    pub frame_w: u32,
    pub frame_h: u32,
    pub hole: Hole,
    #[serde(default)]
    pub thumb: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hole {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub radius: f64,
}

const ALPHA_THRESHOLD: u8 = 16;

pub fn detect_hole(alpha: &[u8], w: u32, h: u32) -> Option<Hole> {
    let (wu, hu) = (w as usize, h as usize);
    if wu < 8 || hu < 8 || alpha.len() != wu * hu {
        return None;
    }
    let clear = |i: usize| alpha[i] <= ALPHA_THRESHOLD;

    // Seed at the centre, or the nearest clear pixel on a small cross around it
    // (some mockups draw a camera dot or notch right at the centre line).
    let (cx, cy) = (wu / 2, hu / 2);
    let seed = (0..(wu.min(hu) / 8)).find_map(|d| {
        [(cx, cy + d), (cx, cy.saturating_sub(d)), (cx + d, cy), (cx.saturating_sub(d), cy)]
            .into_iter()
            .find(|&(x, y)| x < wu && y < hu && clear(y * wu + x))
    })?;

    let mut seen = vec![false; wu * hu];
    let mut queue = VecDeque::from([seed]);
    seen[seed.1 * wu + seed.0] = true;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (seed.0, seed.1, seed.0, seed.1);
    let mut touches_edge = false;

    while let Some((x, y)) = queue.pop_front() {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        if x == 0 || y == 0 || x == wu - 1 || y == hu - 1 {
            touches_edge = true;
        }
        let mut visit = |nx: usize, ny: usize| {
            let i = ny * wu + nx;
            if !seen[i] && clear(i) {
                seen[i] = true;
                queue.push_back((nx, ny));
            }
        };
        if x > 0 { visit(x - 1, y); }
        if x + 1 < wu { visit(x + 1, y); }
        if y > 0 { visit(x, y - 1); }
        if y + 1 < hu { visit(x, y + 1); }
    }

    // A fill that leaks to the border is the background around the device,
    // not an enclosed screen.
    if touches_edge {
        return None;
    }
    let (hw, hh) = (max_x - min_x + 1, max_y - min_y + 1);
    if hw * hh < (wu * hu) / 20 {
        return None;
    }

    // Walk diagonally in from the top-left corner of the hole's bounding box
    // until we hit the fill: for a circular corner of radius r that distance
    // is t = r(1 - 1/√2).
    let max_t = hw.min(hh) / 2;
    let t = (0..max_t)
        .find(|&t| seen[(min_y + t) * wu + (min_x + t)])
        .unwrap_or(0);
    let radius = t as f64 / (1.0 - std::f64::consts::FRAC_1_SQRT_2);

    Some(Hole {
        x: min_x as u32,
        y: min_y as u32,
        w: hw as u32,
        h: hh as u32,
        radius: (radius * 10.0).round() / 10.0,
    })
}

pub fn analyze_png(path: &Path) -> Result<Option<(u32, u32, Hole)>, String> {
    let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let alpha: Vec<u8> = rgba.pixels().map(|p| p.0[3]).collect();
    Ok(detect_hole(&alpha, w, h).map(|hole| (w, h, hole)))
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    entries: HashMap<String, CacheEntry>,
}

#[derive(Serialize, Deserialize)]
struct CacheEntry {
    stamp: String,
    info: Option<FrameInfo>,
}

fn stamp(path: &Path) -> String {
    std::fs::metadata(path)
        .map(|m| {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            format!("{}:{mtime}", m.len())
        })
        .unwrap_or_default()
}

/// 32 CSS px at up to 3x.
const THUMB_SIZE: u32 = 96;

fn thumb_path(thumbs: &Path, key: &str, stamp: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (key, stamp).hash(&mut h);
    thumbs.join(format!("{:016x}.png", h.finish()))
}

fn write_thumb(png: &Path, out: &Path) -> Option<PathBuf> {
    if out.is_file() {
        return Some(out.to_path_buf());
    }
    let img = image::open(png).ok()?;
    std::fs::create_dir_all(out.parent()?).ok()?;
    img.thumbnail(THUMB_SIZE, THUMB_SIZE).save(out).ok()?;
    Some(out.to_path_buf())
}

fn collect_pngs(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            collect_pngs(&path, depth - 1, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            out.push(path);
        }
    }
}

pub fn thumbs_dir(cache_file: &Path) -> PathBuf {
    cache_file.parent().unwrap_or(Path::new(".")).join("frame-thumbs")
}

pub fn scan(dir: &Path, cache_file: &Path) -> Result<Vec<FrameInfo>, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder.", dir.display()));
    }
    let mut cache: Cache = std::fs::read_to_string(cache_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut pngs = Vec::new();
    collect_pngs(dir, 2, &mut pngs);
    pngs.sort();

    let mut frames = Vec::new();
    for png in pngs {
        let key = png.to_string_lossy().into_owned();
        let st = stamp(&png);
        let info = match cache.entries.get(&key) {
            Some(e) if e.stamp == st => e.info.clone(),
            _ => {
                let info = analyze_png(&png).ok().flatten().map(|(fw, fh, hole)| FrameInfo {
                    name: png.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    category: png
                        .parent()
                        .filter(|p| *p != dir)
                        .and_then(|p| p.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Custom".into()),
                    path: png.clone(),
                    frame_w: fw,
                    frame_h: fh,
                    hole,
                    thumb: None,
                });
                cache.entries.insert(key.clone(), CacheEntry { stamp: st.clone(), info: info.clone() });
                info
            }
        };
        if let Some(mut info) = info {
            if info.thumb.as_ref().is_none_or(|t| !t.is_file()) {
                info.thumb = write_thumb(&png, &thumb_path(&thumbs_dir(cache_file), &key, &st));
                if let Some(e) = cache.entries.get_mut(&key) {
                    e.info = Some(info.clone());
                }
            }
            frames.push(info);
        }
    }

    if let Some(parent) = cache_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(cache_file, serde_json::to_string(&cache).unwrap_or_default());
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(w: u32, h: u32, sx: u32, sy: u32, sw: u32, sh: u32, r: f64) -> Vec<u8> {
        let mut a = vec![255u8; (w * h) as usize];
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                let fx = (x as f64 + 0.5).clamp(sx as f64 + r, (sx + sw) as f64 - r);
                let fy = (y as f64 + 0.5).clamp(sy as f64 + r, (sy + sh) as f64 - r);
                let d = ((x as f64 + 0.5 - fx).powi(2) + (y as f64 + 0.5 - fy).powi(2)).sqrt();
                if d <= r {
                    a[(y * w + x) as usize] = 0;
                }
            }
        }
        a
    }

    #[test]
    fn finds_screen_bounds() {
        let a = device(400, 800, 30, 40, 340, 720, 0.0);
        let hole = detect_hole(&a, 400, 800).unwrap();
        assert_eq!((hole.x, hole.y, hole.w, hole.h), (30, 40, 340, 720));
        assert!(hole.radius < 3.0);
    }

    #[test]
    fn estimates_corner_radius() {
        let a = device(400, 800, 30, 40, 340, 720, 60.0);
        let hole = detect_hole(&a, 400, 800).unwrap();
        assert_eq!((hole.x, hole.y, hole.w, hole.h), (30, 40, 340, 720));
        assert!((hole.radius - 60.0).abs() < 5.0, "radius {}", hole.radius);
    }

    #[test]
    fn rejects_open_backgrounds() {
        let a = vec![0u8; 100 * 100];
        assert!(detect_hole(&a, 100, 100).is_none());
        let a = vec![255u8; 100 * 100];
        assert!(detect_hole(&a, 100, 100).is_none());
    }

    #[test]
    fn steps_around_an_opaque_centre_dot() {
        let mut a = device(400, 400, 20, 20, 360, 360, 0.0);
        a[(200 * 400 + 200) as usize] = 255;
        let hole = detect_hole(&a, 400, 400).unwrap();
        assert_eq!((hole.w, hole.h), (360, 360));
    }
}

#[cfg(test)]
mod library_check {
    /// `VITRINE_FRAMES_DIR=<folder> cargo test library_check -- --ignored --nocapture`
    #[test]
    #[ignore = "needs VITRINE_FRAMES_DIR pointing at a frame folder"]
    fn scans_a_real_library() {
        let dir = std::path::PathBuf::from(std::env::var("VITRINE_FRAMES_DIR").expect("set VITRINE_FRAMES_DIR"));
        let mut pngs = Vec::new();
        super::collect_pngs(&dir, 2, &mut pngs);
        let mut missed = Vec::new();
        for png in &pngs {
            match super::analyze_png(png) {
                Ok(Some((w, h, hole))) => println!(
                    "ok   {:<60} {w}x{h} hole {}x{} at {},{} r{}",
                    png.strip_prefix(&dir).unwrap().display(), hole.w, hole.h, hole.x, hole.y, hole.radius
                ),
                other => {
                    println!("MISS {} {:?}", png.display(), other.err());
                    missed.push(png.clone());
                }
            }
        }
        println!("{} frames, {} without a detectable screen", pngs.len(), missed.len());
    }
}
