//! Linux capture sources on X11: monitors through RandR, windows through the
//! EWMH client list. Recording itself is ffmpeg's `x11grab` of the region.
//!
//! Wayland sessions are refused with a clear message: there, X11 only sees
//! XWayland clients and `x11grab` records a black screen. Wayland support

use super::Source;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, ImageFormat, MapState,
    Window,
};
use x11rb::rust_connection::RustConnection;

const WAYLAND_MSG: &str = "Screen recording on Wayland is not supported yet. Log in with an X11 \
     session (for example \"Ubuntu on Xorg\") to record, or import a video to edit it here.";

fn err(e: impl std::fmt::Display) -> String {
    format!("X11: {e}")
}

pub fn is_wayland() -> bool {
    if std::env::var_os("VITRINE_FORCE_X11").is_some() {
        return false;
    }
    match std::env::var("XDG_SESSION_TYPE") {
        Ok(t) if !t.is_empty() => t.eq_ignore_ascii_case("wayland"),
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

pub fn x_display() -> String {
    std::env::var("DISPLAY").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| ":0".into())
}

struct X {
    conn: RustConnection,
    root: Window,
    root_w: u32,
    root_h: u32,
}

impl X {
    fn open() -> Result<X, String> {
        if is_wayland() {
            return Err(WAYLAND_MSG.into());
        }
        let (conn, screen) = x11rb::connect(None)
            .map_err(|e| format!("Could not connect to the X server ({e})."))?;
        let s = &conn.setup().roots[screen];
        let (root, root_w, root_h) = (s.root, s.width_in_pixels as u32, s.height_in_pixels as u32);
        Ok(X { conn, root, root_w, root_h })
    }

    fn atom(&self, name: &str) -> Result<Atom, String> {
        Ok(self.conn.intern_atom(false, name.as_bytes()).map_err(err)?.reply().map_err(err)?.atom)
    }

    fn prop32(&self, win: Window, prop: Atom, ty: impl Into<Atom>) -> Vec<u32> {
        self.conn
            .get_property(false, win, prop, ty, 0, u32::MAX / 4)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    fn prop_text(&self, win: Window, prop: Atom) -> Option<String> {
        let r = self
            .conn
            .get_property(false, win, prop, AtomEnum::ANY, 0, 4096)
            .ok()?
            .reply()
            .ok()?;
        let s = String::from_utf8_lossy(&r.value).trim().to_string();
        (!s.is_empty()).then_some(s)
    }

    fn window_rect(&self, win: Window) -> Option<(i32, i32, u32, u32)> {
        let g = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let t = self.conn.translate_coordinates(win, self.root, 0, 0).ok()?.reply().ok()?;
        clip((t.dst_x as i32, t.dst_y as i32, g.width as u32, g.height as u32), self.root_w, self.root_h)
    }

    fn displays(&self) -> Vec<Source> {
        let mut out = Vec::new();
        if let Some(reply) = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok()) {
            for (i, m) in reply.monitors.iter().enumerate() {
                let name = self
                    .conn
                    .get_atom_name(m.name)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                    .unwrap_or_else(|| format!("monitor{i}"));
                out.push(display_source(&name, i + 1, m.primary, m.x as i32, m.y as i32, m.width as u32, m.height as u32));
            }
        }
        if out.is_empty() {
            out.push(display_source("screen", 1, true, 0, 0, self.root_w, self.root_h));
        }
        if !out.iter().any(|d| d.primary) {
            out[0].primary = true;
        }
        out
    }

    fn windows(&self) -> Result<Vec<Source>, String> {
        let stacking = self.prop32(self.root, self.atom("_NET_CLIENT_LIST_STACKING")?, AtomEnum::WINDOW);
        let mut clients = if stacking.is_empty() {
            self.prop32(self.root, self.atom("_NET_CLIENT_LIST")?, AtomEnum::WINDOW)
        } else {
            stacking
        };
        clients.reverse();

        let net_wm_name = self.atom("_NET_WM_NAME")?;
        let net_wm_pid = self.atom("_NET_WM_PID")?;
        let net_wm_state = self.atom("_NET_WM_STATE")?;
        let hidden = self.atom("_NET_WM_STATE_HIDDEN")?;
        let skip_taskbar = self.atom("_NET_WM_STATE_SKIP_TASKBAR")?;
        let wm_type = self.atom("_NET_WM_WINDOW_TYPE")?;
        let type_normal = self.atom("_NET_WM_WINDOW_TYPE_NORMAL")?;
        let type_dialog = self.atom("_NET_WM_WINDOW_TYPE_DIALOG")?;
        let me = std::process::id();

        let mut out = Vec::new();
        for win in clients {
            let mapped = self
                .conn
                .get_window_attributes(win)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.map_state == MapState::VIEWABLE);
            if !mapped {
                continue;
            }
            let states = self.prop32(win, net_wm_state, AtomEnum::ATOM);
            if states.contains(&hidden) || states.contains(&skip_taskbar) {
                continue;
            }
            let types = self.prop32(win, wm_type, AtomEnum::ATOM);
            if !types.is_empty() && !types.iter().any(|t| *t == type_normal || *t == type_dialog) {
                continue;
            }
            if self.prop32(win, net_wm_pid, AtomEnum::CARDINAL).first() == Some(&me) {
                continue;
            }
            let Some(title) = self
                .prop_text(win, net_wm_name)
                .or_else(|| self.prop_text(win, AtomEnum::WM_NAME.into()))
            else {
                continue;
            };
            let Some((x, y, w, h)) = self.window_rect(win) else { continue };
            if w < 64 || h < 64 {
                continue;
            }
            out.push(Source {
                id: format!("window:{win}"),
                name: title,
                kind: "window".into(),
                x,
                y,
                width: w,
                height: h,
                primary: false,
            });
        }
        Ok(out)
    }

    fn activate(&self, win: Window) -> Result<(), String> {
        let active = self.atom("_NET_ACTIVE_WINDOW")?;
        // Source indication 2 = pager: window managers honour it without
        // focus-stealing prevention.
        let ev = ClientMessageEvent::new(32, win, active, [2u32, 0, 0, 0, 0]);
        self.conn
            .send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev)
            .map_err(err)?;
        self.conn.flush().map_err(err)?;
        Ok(())
    }

    fn grab(&self, (x, y, w, h): (i32, i32, u32, u32)) -> Option<Vec<u8>> {
        let bpp = self
            .conn
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == 24)
            .map(|f| f.bits_per_pixel)?;
        if bpp != 32 || w == 0 || h == 0 {
            return None;
        }
        let r = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, self.root, x as i16, y as i16, w as u16, h as u16, !0)
            .ok()?
            .reply()
            .ok()?;
        (r.data.len() >= (w * h * 4) as usize).then_some(r.data)
    }

    fn icon(&self, win: Window) -> Option<(Vec<u8>, u32, u32)> {
        let data = self.prop32(win, self.atom("_NET_WM_ICON").ok()?, AtomEnum::CARDINAL);
        let mut sizes = Vec::new();
        let mut i = 0;
        while i + 2 <= data.len() {
            let (w, h) = (data[i], data[i + 1]);
            let n = (w as usize).saturating_mul(h as usize);
            if w == 0 || h == 0 || i + 2 + n > data.len() {
                break;
            }
            sizes.push((w, h, i + 2));
            i += 2 + n;
        }
        let pick = sizes
            .iter()
            .filter(|s| s.0 >= 32)
            .min_by_key(|s| s.0)
            .or_else(|| sizes.iter().max_by_key(|s| s.0))?;
        let (w, h, at) = *pick;
        let px = &data[at..at + (w * h) as usize];
        // ARGB in a native u32 is B, G, R, A in little-endian byte order.
        let bgra = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        Some((bgra, w, h))
    }
}

fn display_source(name: &str, n: usize, primary: bool, x: i32, y: i32, w: u32, h: u32) -> Source {
    Source {
        id: format!("display:{name}"),
        name: format!("Display {n}{} — {w}×{h}", if primary { " (primary)" } else { "" }),
        kind: "display".into(),
        x,
        y,
        width: w,
        height: h,
        primary,
    }
}

pub fn clip((x, y, w, h): (i32, i32, u32, u32), root_w: u32, root_h: u32) -> Option<(i32, i32, u32, u32)> {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w as i32).min(root_w as i32);
    let y1 = (y + h as i32).min(root_h as i32);
    (x1 > x0 && y1 > y0).then(|| (x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

fn window_id(src: &Source) -> Option<Result<Window, String>> {
    src.id
        .strip_prefix("window:")
        .map(|raw| raw.parse::<Window>().map_err(|_| "Bad window id".to_string()))
}

pub fn list_sources() -> Result<Vec<Source>, String> {
    let x = X::open()?;
    let mut displays = x.displays();
    displays.sort_by_key(|d| (!d.primary, d.x, d.y));
    displays.extend(x.windows()?);
    Ok(displays)
}

pub fn refresh(src: &Source) -> Result<Source, String> {
    let x = X::open()?;
    if let Some(win) = window_id(src) {
        let win = win?;
        if x.conn.get_geometry(win).ok().and_then(|c| c.reply().ok()).is_none() {
            return Err("That window was closed. Refresh the list.".into());
        }
        x.activate(win)?;
        std::thread::sleep(std::time::Duration::from_millis(250));
        let (rx, ry, w, h) = x
            .window_rect(win)
            .ok_or("That window is off screen. Move it onto a display and try again.")?;
        return Ok(Source { x: rx, y: ry, width: w, height: h, ..src.clone() });
    }
    x.displays()
        .into_iter()
        .find(|s| s.id == src.id)
        .ok_or_else(|| "That display is no longer connected. Refresh the list.".into())
}

/// X11 has no way to keep a window out of a screen grab.
pub fn set_capture_excluded(_: isize, _: bool) -> Result<(), String> {
    Ok(())
}

pub fn grab_bgra(src: &Source) -> Option<(Vec<u8>, u32, u32)> {
    let x = X::open().ok()?;
    let region = match window_id(src) {
        Some(win) => x.window_rect(win.ok()?)?,
        None => clip((src.x, src.y, src.width, src.height), x.root_w, x.root_h)?,
    };
    let px = x.grab(region)?;
    Some((px, region.2, region.3))
}

pub fn window_icon_bgra(src: &Source) -> Option<(Vec<u8>, u32, u32)> {
    let x = X::open().ok()?;
    x.icon(window_id(src)?.ok()?)
}

#[cfg(test)]
mod tests {
    use super::clip;

    #[test]
    fn clips_regions_to_the_root_window() {
        assert_eq!(clip((10, 20, 100, 50), 1920, 1080), Some((10, 20, 100, 50)));
        assert_eq!(clip((-30, -10, 100, 50), 1920, 1080), Some((0, 0, 70, 40)));
        assert_eq!(clip((1900, 1000, 100, 100), 1920, 1080), Some((1900, 1000, 20, 80)));
        assert_eq!(clip((2000, 0, 100, 100), 1920, 1080), None);
    }
}
