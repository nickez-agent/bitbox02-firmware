// SPDX-License-Identifier: Apache-2.0

use bitbox_lottie::{Animation, metrics::TrackingAllocator};
use std::alloc::System;
use std::io::Write;
use std::time::{Duration, Instant};

#[global_allocator]
static ALLOCATOR: TrackingAllocator<System> = TrackingAllocator::new(System);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 && args.len() != 5 {
        return Err("usage: benchmark <animation.json> <width> <height> [preview.ppm]".into());
    }
    let json = std::fs::read(&args[1])?;
    let width: u32 = args[2].parse()?;
    let height: u32 = args[3].parse()?;
    println!("{} at {width}x{height} (host timings)", args[1]);
    let baseline = ALLOCATOR.live_bytes();
    ALLOCATOR.reset_peak();
    let start = Instant::now();
    let mut animation = Animation::new(&json, width, height).map_err(|e| format!("{e:?}"))?;
    let parse_time = start.elapsed();
    let parse_peak = ALLOCATOR.peak_bytes() - baseline;
    let mut pixels = vec![0; (width * height) as usize];
    let mut total = Duration::ZERO;
    let mut worst = Duration::ZERO;
    let frames = animation.frame_count().min(300);
    let mut first = Duration::ZERO;
    for frame in 0..frames {
        let start = Instant::now();
        animation
            .render(frame, &mut pixels)
            .map_err(|e| format!("{e:?}"))?;
        let elapsed = start.elapsed();
        if frame == 0 {
            first = elapsed;
        }
        total += elapsed;
        worst = worst.max(elapsed);
    }
    let live = ALLOCATOR.live_bytes() - baseline;
    let peak = ALLOCATOR.peak_bytes() - baseline;
    println!("parse={parse_time:?}, parse_peak={parse_peak} bytes");
    println!(
        "frames={frames}, first={first:?}, mean={:?}, max={worst:?}",
        total / frames
    );
    println!(
        "live={live} bytes, peak={peak} bytes, pixels={} bytes",
        pixels.len() * 4
    );
    if let Some(path) = args.get(4) {
        animation
            .render(animation.frame_count() / 4, &mut pixels)
            .map_err(|e| format!("{e:?}"))?;
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        write!(out, "P6\n{width} {height}\n255\n")?;
        for (index, pixel) in pixels.iter().enumerate() {
            let background =
                if (index % width as usize / 8 + index / width as usize / 8).is_multiple_of(2) {
                    48
                } else {
                    80
                };
            let inverse_alpha = 255 - (pixel >> 24);
            let rgb = [16, 8, 0].map(|shift| {
                (((pixel >> shift) & 255) + background * inverse_alpha / 255).min(255) as u8
            });
            out.write_all(&rgb)?;
        }
    }
    Ok(())
}
