use tray_icon::menu::{BadIcon, Icon};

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
    pub(super) fn icon(&self) -> Result<Icon, BadIcon> {
        use Glyph::*;
        let color = match self {
            Check => [15, 157, 76],
            Power => [222, 49, 49],
            Stop => [197, 115, 22],
            _ => [43, 53, 66],
        };
        let pixels = raster(16, color, |x, y| {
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
        });
        Icon::from_rgba(pixels, 16, 16)
    }
}

pub(super) const TRAY_RGBA: &[u8; 32 * 32 * 4] = include_bytes!("jht.rgba");
