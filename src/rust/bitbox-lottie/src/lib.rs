// SPDX-License-Identifier: Apache-2.0

#![no_std]

use tlottie::{CPURenderer, ChannelOrder, Composition, Limits, ParseOptions, RenderOptions};

#[cfg(feature = "metrics")]
pub mod metrics;

#[derive(Debug)]
pub enum Error {
    InvalidDimensions,
    InvalidFrame,
    InvalidBuffer,
    Renderer(tlottie::Error),
}

impl From<tlottie::Error> for Error {
    fn from(error: tlottie::Error) -> Self {
        Self::Renderer(error)
    }
}

pub struct Animation {
    renderer: CPURenderer,
    width: u32,
    height: u32,
}

impl Animation {
    pub fn new(json: &[u8], width: u32, height: u32) -> Result<Self, Error> {
        if width == 0 || height == 0 || width > 256 || height > 256 {
            return Err(Error::InvalidDimensions);
        }
        let limits = Limits {
            max_input_bytes: 64 * 1024,
            max_nesting_depth: 32,
            max_layers: 32,
            max_assets: 16,
            max_shapes_per_layer: 128,
            max_keyframes: 128,
            max_path_points: 256,
            max_parse_bytes: 128 * 1024,
            ..Limits::default()
        };
        let options = ParseOptions {
            channel_order: ChannelOrder::Bgra,
            ..ParseOptions::default()
        };
        let composition = Composition::parse_with_options(json, &limits, &options)?;
        Ok(Self {
            renderer: CPURenderer::new(composition),
            width,
            height,
        })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn frame_count(&self) -> u32 {
        self.renderer.composition().frame_count()
    }

    pub fn frame_rate(&self) -> f32 {
        self.renderer.composition().frame_rate
    }

    pub fn frame_at(&self, elapsed_ms: u32) -> u32 {
        ((f64::from(elapsed_ms) * f64::from(self.frame_rate()) / 1000.0) as u64
            % u64::from(self.frame_count())) as u32
    }

    /// Writes premultiplied 0xAARRGGBB pixels. Frames are relative to the animation's in-point.
    /// Rendering errors clear the output rather than exposing a partially drawn frame.
    pub fn render(&mut self, frame: u32, pixels: &mut [u32]) -> Result<(), Error> {
        if pixels.len() != (self.width * self.height) as usize {
            return Err(Error::InvalidBuffer);
        }
        if frame >= self.frame_count() {
            return Err(Error::InvalidFrame);
        }
        if let Err(error) = self.renderer.render(
            frame as f32,
            pixels,
            self.width,
            self.height,
            RenderOptions::default(),
        ) {
            pixels.fill(0);
            return Err(error.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::vec;

    const TRANSLATE: &[u8] = include_bytes!("../fixtures/translate.json");

    #[test]
    fn test_render_animation_and_pixel_format() {
        let mut animation = Animation::new(TRANSLATE, 64, 64).unwrap();
        let mut pixels = vec![0; 64 * 64];
        animation.render(0, &mut pixels).unwrap();
        assert_eq!(pixels[32 * 64 + 16], 0x7f7f0000);
        assert_eq!(pixels[32 * 64 + 48], 0);
        animation.render(30, &mut pixels).unwrap();
        assert_eq!(pixels[32 * 64 + 16], 0);
        assert_eq!(pixels[32 * 64 + 48], 0x7f7f0000);
    }

    #[test]
    fn test_frame_at() {
        let animation = Animation::new(TRANSLATE, 64, 64).unwrap();
        assert_eq!(animation.frame_count(), 60);
        assert_eq!(animation.frame_at(0), 0);
        assert_eq!(animation.frame_at(1000), 30);
        assert_eq!(animation.frame_at(2000), 0);
    }

    #[test]
    fn test_render_unlock() {
        let mut animation =
            Animation::new(include_bytes!("../fixtures/unlock.json"), 200, 200).unwrap();
        assert_eq!(animation.frame_count(), 181);
        assert_eq!(animation.frame_rate(), 60.0);
        let mut pixels = vec![0; 200 * 200];
        animation.render(0, &mut pixels).unwrap();
        let first = pixels.clone();
        assert!(first.iter().any(|&p| p != 0));
        let mut changed = false;
        for frame in 1..animation.frame_count() {
            animation.render(frame, &mut pixels).unwrap();
            changed |= pixels != first;
            assert!(pixels.iter().all(|&p| {
                [0, 8, 16]
                    .iter()
                    .all(|&shift| (p >> shift) & 255 <= p >> 24)
            }));
        }
        assert!(changed);
        animation.render(0, &mut pixels).unwrap();
        assert_eq!(pixels, first);
    }

    #[test]
    fn test_render_rejects_invalid_parameters() {
        assert!(matches!(
            Animation::new(TRANSLATE, 0, 64),
            Err(Error::InvalidDimensions)
        ));
        assert!(matches!(
            Animation::new(TRANSLATE, 257, 64),
            Err(Error::InvalidDimensions)
        ));
        assert!(Animation::new(b"{", 64, 64).is_err());
        let mut animation = Animation::new(TRANSLATE, 64, 64).unwrap();
        assert!(matches!(
            animation.render(0, &mut [0; 1]),
            Err(Error::InvalidBuffer)
        ));
        assert!(matches!(
            animation.render(60, &mut vec![0; 64 * 64]),
            Err(Error::InvalidFrame)
        ));
    }
}
