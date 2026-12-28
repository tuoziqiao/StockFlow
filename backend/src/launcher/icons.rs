use std::ptr::null_mut;
use tray_icon::menu::{ContextMenu, Menu, MenuItem};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Glyph {
    Check,
    Globe,
    Copy,
    Folder,
    Settings,
    Key,
    Play,
    Stop,
    Restart,
    Power,
}

// Sample each pixel on a 4x4 grid to keep small strokes smooth on the native menu.
fn raster(size: u32, color: [u8; 3], contains: impl Fn(f32, f32) -> bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for col in 0..size {
            let mut coverage = 0u16;
            for sample in 0..16 {
                let coord = |pixel: u32, offset: u32| {
                    (pixel as f32 + (offset as f32 + 0.5) / 4.0) * 16.0 / size as f32 - 8.0
                };
                coverage += u16::from(contains(coord(col, sample % 4), coord(row, sample / 4)));
            }
            pixels.extend(color);
            pixels.push((coverage * 255 / 16) as u8);
        }
    }
    pixels
}

impl Glyph {
    fn pixels(self, size: u32) -> Vec<u8> {
        use Glyph::*;
        let color = match self {
            Check | Play => [14, 134, 86],
            Globe => [20, 100, 198],
            Power => [222, 49, 49],
            Stop => [197, 115, 22],
            _ => [43, 53, 66],
        };
        raster(size, color, |x, y| {
            let r = x.hypot(y);
            let ring = (r - 6.0).abs() < 0.7;
            let square =
                |x: f32, y: f32, w: f32, h: f32| ((x.abs() - w).max(y.abs() - h)).abs() < 0.65;
            match self {
                Check => {
                    ring || ((y + (x + 1.0).abs() - 2.0).abs() < 1.0 && (-3.5..3.5).contains(&x))
                }
                Globe => {
                    ring || (r < 6.0 && (y.abs() < 0.6 || ((x * 2.3).hypot(y) - 6.0).abs() < 1.0))
                }
                Copy => {
                    square(x + 1.5, y - 1.5, 4.0, 4.5)
                        || ((x > 3.5 || y < -4.0) && square(x - 1.5, y + 1.5, 4.0, 4.5))
                }
                Folder => square(x, y - 1.0, 6.0, 4.0) || square(x + 3.0, y + 4.0, 3.0, 1.0),
                Settings => {
                    (r - 2.0).abs() < 0.65
                        || (r - 5.0).abs() < 0.7
                        || (r > 5.0 && r < 7.0 && (4.0 * y.atan2(x)).sin().abs() < 0.52)
                }
                Key => {
                    ((x + 3.0).hypot(y + 3.0) - 3.0).abs() < 0.7
                        || ((-1.0..6.5).contains(&x) && (x - y).abs() < 1.0)
                        || square(x - 5.0, y - 3.5, 0.5, 1.0)
                }
                Play => x > -4.0 && x + y.abs() * 1.65 < 6.0,
                Stop => square(x, y, 4.5, 4.5),
                Restart => {
                    (ring && !(x > 0.0 && y < 0.0 && y > -3.5))
                        || (x > 1.0 && x < 6.5 && y > -6.5 && y < -1.5 && (x > 5.0 || y > -3.0))
                }
                Power => {
                    (ring && (x.abs() > 2.5 || y > 0.0))
                        || (x.abs() < 0.75 && (-7.0..0.0).contains(&y))
                }
            }
        })
    }
}

// Native MenuItem handles layout and input. Give the symbol breathing room
// inside its bitmap so Windows measures the full row, including padding.
pub(super) struct MenuIcons(Vec<(Glyph, HBITMAP)>);

impl MenuIcons {
    pub(super) fn new() -> Self {
        use Glyph::*;
        // SAFETY: the desktop DC is borrowed only to obtain the process DPI.
        let dpi = unsafe {
            let dc = GetDC(null_mut());
            if dc.is_null() {
                96
            } else {
                let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
                ReleaseDC(null_mut(), dc);
                dpi.clamp(96, 480) as u32
            }
        };
        let mut icons = Self(Vec::new());
        for glyph in [
            Check, Globe, Copy, Folder, Settings, Key, Play, Stop, Restart, Power,
        ] {
            if let Some(bitmap) = bitmap(glyph, dpi) {
                icons.0.push((glyph, bitmap));
            }
        }
        icons
    }

    pub(super) fn apply(&self, menu: &Menu, entry: &MenuItem, glyph: Glyph) {
        let Some(index) = menu.items().iter().position(|item| item.id() == entry.id()) else {
            return;
        };
        let Some((_, bitmap)) = self.0.iter().find(|(g, _)| *g == glyph) else {
            return;
        };
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_BITMAP,
            hbmpItem: *bitmap,
            ..Default::default()
        };
        // SAFETY: only attach a bitmap, leaving the control's type, ID and state intact.
        unsafe { SetMenuItemInfoW(menu.hpopupmenu() as _, index as u32, 1, &info) };
    }
}

impl Drop for MenuIcons {
    fn drop(&mut self) {
        for (_, bitmap) in self.0.drain(..) {
            // SAFETY: the native menu has already been destroyed.
            unsafe { DeleteObject(bitmap) };
        }
    }
}

fn bitmap(glyph: Glyph, dpi: u32) -> Option<HBITMAP> {
    let side = (30 * dpi / 96) as usize;
    let size = (16 * dpi / 96) as usize;
    let inset = (side - size) / 2;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    // SAFETY: top-down 32-bit DIB, each scanline has exactly side BGRA pixels.
    let handle =
        unsafe { CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if handle.is_null() {
        return None;
    }
    if bits.is_null() {
        unsafe { DeleteObject(handle) };
        return None;
    }
    let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), side * side * 4) };
    dst.fill(0);
    let pixels = glyph.pixels(size as u32);
    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let offset = ((inset + i / size) * side + inset + i % size) * 4;
        let alpha = pixel[3];
        let premul = |v: u8| (u16::from(v) * u16::from(alpha) / 255) as u8;
        dst[offset..offset + 4].copy_from_slice(&[
            premul(pixel[2]),
            premul(pixel[1]),
            premul(pixel[0]),
            alpha,
        ]);
    }
    Some(handle)
}

pub(super) const TRAY_RGBA: &[u8; 32 * 32 * 4] = include_bytes!("jht.rgba");
