use air_relay::Level;
use std::collections::VecDeque;
use winapi::shared::windef::HDC;
use winapi::um::wingdi::{StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY};

pub const W: usize = 600;
pub const H: usize = 125;
const GREEN: u32 = 0x45e0bc;
const RED: u32 = 0xff736a;

pub fn elapsed(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub struct Wave(VecDeque<Level>);
impl Default for Wave {
    fn default() -> Self {
        Self(vec![Level::default(); W].into())
    }
}
impl Wave {
    pub fn push(&mut self, level: Level) {
        self.0.pop_front();
        self.0.push_back(level);
    }
    fn pixels(&self) -> Vec<u32> {
        let mut image = vec![0x101e30; W * H];
        for y in 0..H {
            for x in (0..W).step_by(100) {
                image[y * W + x] = 0x263951;
            }
        }
        for y in [H / 4, H / 2, 3 * H / 4] {
            image[y * W..(y + 1) * W].fill(0x2f455b);
        }
        let y = |v: f32| ((1. - v) * ((H - 1) as f32 / 2.)).round() as usize;
        for (x, s) in self.0.iter().enumerate() {
            for row in y(s.max)..=y(s.min) {
                image[row * W + x] = if s.clipped { RED } else { GREEN };
            }
        }
        image
    }
    pub fn draw(&self, dc: HDC) {
        let pixels = self.pixels();
        // Top-down 32-bit RGB: exactly W * H DWORDs, copied synchronously during WM_PAINT.
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = W as i32;
            info.bmiHeader.biHeight = -(H as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            StretchDIBits(
                dc,
                0,
                0,
                W as i32,
                H as i32,
                0,
                0,
                W as i32,
                H as i32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graph_scrolls_signed_pcm_and_highlights_clipping() {
        let mut wave = Wave::default();
        wave.push(Level {
            min: -1.,
            max: 1.,
            clipped: true,
        });
        wave.push(Level::default());
        let pixels = wave.pixels();
        for y in [0, H / 2, H - 1] {
            assert_eq!(pixels[y * W + W - 2], RED);
        }
        assert_eq!(pixels[(H / 2) * W + W - 1], GREEN);
        assert_ne!(pixels[W - 1], GREEN);
        for _ in 0..W {
            wave.push(Level::default());
        }
        assert!(!wave.pixels().contains(&RED));
    }
    #[test]
    fn duration_includes_hours() {
        assert_eq!(elapsed(3661), "01:01:01");
    }
}
