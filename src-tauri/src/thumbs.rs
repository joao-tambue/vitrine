//! Live previews of the capture sources for the source picker: a scaled-down
//! JPEG of each display or window, plus the window's app icon.

use base64::Engine;
use image::ImageEncoder;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Thumbnail {
    pub image: Option<String>,
    pub icon: Option<String>,
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn encode_jpeg(bgra: &[u8], w: u32, h: u32) -> Option<String> {
    if bgra.chunks_exact(4).all(|p| p[0] < 6 && p[1] < 6 && p[2] < 6) {
        return None;
    }
    let rgb: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78)
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(data_url("image/jpeg", &out))
}

fn encode_png_rgba(bgra: &[u8], w: u32, h: u32) -> Option<String> {
    let mut rgba: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    if rgba.chunks_exact(4).all(|p| p[3] == 0) {
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(data_url("image/png", &out))
}

pub fn fit(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let scale = (max_w as f64 / w.max(h) as f64).min(1.0);
    (((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1))
}

pub use platform::thumbnail;

#[cfg(windows)]
mod platform {
    use super::{encode_jpeg, encode_png_rgba, fit, Thumbnail};
    use crate::capture::Source;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
        GetDC, GetDIBits, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC,
        SRCCOPY,
    };
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DrawIconEx, GetClassLongPtrW, GetWindowRect, IsIconic, IsWindow, SendMessageTimeoutW,
        DI_NORMAL, GCLP_HICON, GCLP_HICONSM, ICON_BIG, ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
    };

    /// Renders the full window content, including GPU-composited apps.
    const PW_RENDERFULLCONTENT: u32 = 2;

    fn bitmap_info(w: u32, h: u32) -> BITMAPINFO {
        let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { std::mem::zeroed() }
        };
        bi
    }

    struct Canvas {
        dc: HDC,
        bmp: HBITMAP,
        old: *mut c_void,
        w: u32,
        h: u32,
    }

    impl Canvas {
        fn new(screen: HDC, w: u32, h: u32) -> Option<Canvas> {
            unsafe {
                let dc = CreateCompatibleDC(screen);
                if dc.is_null() {
                    return None;
                }
                let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
                if bmp.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old = SelectObject(dc, bmp);
                Some(Canvas { dc, bmp, old, w, h })
            }
        }

        fn pixels(&self) -> Option<Vec<u8>> {
            let mut buf = vec![0u8; (self.w * self.h * 4) as usize];
            let mut bi = bitmap_info(self.w, self.h);
            unsafe { SelectObject(self.dc, self.old) };
            let lines = unsafe {
                GetDIBits(self.dc, self.bmp, 0, self.h, buf.as_mut_ptr() as *mut c_void, &mut bi, DIB_RGB_COLORS)
            };
            unsafe { SelectObject(self.dc, self.bmp) };
            (lines == self.h as i32).then_some(buf)
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                DeleteDC(self.dc);
            }
        }
    }

    struct ScreenDc(HDC);
    impl Drop for ScreenDc {
        fn drop(&mut self) {
            unsafe { ReleaseDC(std::ptr::null_mut(), self.0) };
        }
    }

    fn shrink(screen: HDC, src: HDC, sx: i32, sy: i32, sw: u32, sh: u32, max_w: u32) -> Option<String> {
        let (w, h) = fit(sw, sh, max_w);
        let dst = Canvas::new(screen, w, h)?;
        unsafe {
            SetStretchBltMode(dst.dc, HALFTONE);
            SetBrushOrgEx(dst.dc, 0, 0, std::ptr::null_mut());
            StretchBlt(dst.dc, 0, 0, w as i32, h as i32, src, sx, sy, sw as i32, sh as i32, SRCCOPY);
        }
        encode_jpeg(&dst.pixels()?, w, h)
    }

    fn display_image(src: &Source, max_w: u32) -> Option<String> {
        let screen = ScreenDc(unsafe { GetDC(std::ptr::null_mut()) });
        let full = Canvas::new(screen.0, src.width, src.height)?;
        let ok = unsafe {
            BitBlt(
                full.dc, 0, 0, src.width as i32, src.height as i32,
                screen.0, src.x, src.y, SRCCOPY | CAPTUREBLT,
            )
        };
        if ok == 0 {
            return None;
        }
        shrink(screen.0, full.dc, 0, 0, src.width, src.height, max_w)
    }

    fn window_image(hwnd: HWND, max_w: u32) -> Option<String> {
        if unsafe { IsIconic(hwnd) } != 0 {
            return None;
        }
        let mut outer: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut outer) } == 0 {
            return None;
        }
        let mut frame: RECT = unsafe { std::mem::zeroed() };
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut frame as *mut _ as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
        };
        if hr != 0 {
            frame = outer;
        }
        let (ow, oh) = ((outer.right - outer.left) as u32, (outer.bottom - outer.top) as u32);
        if ow < 16 || oh < 16 {
            return None;
        }
        let screen = ScreenDc(unsafe { GetDC(std::ptr::null_mut()) });
        let full = Canvas::new(screen.0, ow, oh)?;
        if unsafe { PrintWindow(hwnd, full.dc, PW_RENDERFULLCONTENT) } == 0 {
            return None;
        }
        // Drop the invisible resize borders around the visible frame.
        let cx = (frame.left - outer.left).max(0);
        let cy = (frame.top - outer.top).max(0);
        let cw = ((frame.right - frame.left) as u32).min(ow - cx as u32);
        let ch = ((frame.bottom - frame.top) as u32).min(oh - cy as u32);
        shrink(screen.0, full.dc, cx, cy, cw, ch, max_w)
    }

    fn window_icon(hwnd: HWND) -> Option<String> {
        const SIZE: u32 = 32;
        let mut icon: usize = 0;
        for kind in [ICON_BIG, ICON_SMALL2] {
            unsafe {
                SendMessageTimeoutW(hwnd, WM_GETICON, kind as usize, 0, SMTO_ABORTIFHUNG, 100, &mut icon);
            }
            if icon != 0 {
                break;
            }
        }
        if icon == 0 {
            icon = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
        }
        if icon == 0 {
            icon = unsafe { GetClassLongPtrW(hwnd, GCLP_HICONSM) };
        }
        if icon == 0 {
            return None;
        }

        let screen = ScreenDc(unsafe { GetDC(std::ptr::null_mut()) });
        let bi = bitmap_info(SIZE, SIZE);
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(screen.0);
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            let drawn = DrawIconEx(dc, 0, 0, icon as _, SIZE as i32, SIZE as i32, 0, std::ptr::null_mut(), DI_NORMAL);
            let px = std::slice::from_raw_parts(bits as *const u8, (SIZE * SIZE * 4) as usize).to_vec();
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            if drawn == 0 {
                return None;
            }
            encode_png_rgba(&px, SIZE, SIZE)
        }
    }

    pub fn thumbnail(src: &Source, max_w: u32) -> Result<Thumbnail, String> {
        if let Some(raw) = src.id.strip_prefix("window:") {
            let hwnd = raw.parse::<isize>().map_err(|_| "Bad window id")? as HWND;
            if unsafe { IsWindow(hwnd) } == 0 {
                return Err("That window was closed.".into());
            }
            return Ok(Thumbnail { image: window_image(hwnd, max_w), icon: window_icon(hwnd) });
        }
        Ok(Thumbnail { image: display_image(src, max_w), icon: None })
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{encode_jpeg, encode_png_rgba, fit, Thumbnail};
    use crate::capture::{grab_bgra, window_icon_bgra, Source};

    fn shrink(bgra: Vec<u8>, w: u32, h: u32, max_w: u32) -> Option<(Vec<u8>, u32, u32)> {
        let (tw, th) = fit(w, h, max_w);
        if (tw, th) == (w, h) {
            return Some((bgra, w, h));
        }
        // Channel order does not matter for resampling.
        let img = image::RgbaImage::from_raw(w, h, bgra)?;
        let small = image::imageops::thumbnail(&img, tw, th);
        Some((small.into_raw(), tw, th))
    }

    pub fn thumbnail(src: &Source, max_w: u32) -> Result<Thumbnail, String> {
        let image = grab_bgra(src)
            .and_then(|(mut px, w, h)| {
                px.truncate((w * h * 4) as usize);
                shrink(px, w, h, max_w)
            })
            .and_then(|(px, w, h)| encode_jpeg(&px, w, h));
        let icon = if src.kind == "window" {
            window_icon_bgra(src).and_then(|(px, w, h)| encode_png_rgba(&px, w, h))
        } else {
            None
        };
        Ok(Thumbnail { image, icon })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Thumbnail;
    use crate::capture::Source;

    pub fn thumbnail(_: &Source, _: u32) -> Result<Thumbnail, String> {
        Ok(Thumbnail { image: None, icon: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_aspect_and_never_upscales() {
        assert_eq!(fit(1920, 1080, 480), (480, 270));
        assert_eq!(fit(1080, 1920, 480), (270, 480));
        assert_eq!(fit(300, 200, 480), (300, 200));
        assert_eq!(fit(0, 10, 480), (0, 0));
    }

    #[test]
    fn blank_pictures_are_dropped() {
        assert!(encode_jpeg(&[0u8; 4 * 4 * 4], 4, 4).is_none());
        let grey = [128u8; 4 * 4 * 4];
        assert!(encode_jpeg(&grey, 4, 4).unwrap().starts_with("data:image/jpeg;base64,"));
    }
}
