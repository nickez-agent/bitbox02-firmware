# Lottie renderer

`Animation` isolates the UI from tlottie's composition and renderer APIs. It parses
JSON once and renders into caller-owned premultiplied `0xAARRGGBB` pixels. The
prototype accepts output sizes up to 256×256 and applies smaller parsing limits.
Rendering still uses upstream's rendering limits; these are not a guaranteed
embedded heap budget. Use approved assets measured at their intended size.

`bitbox-lvgl` always exposes `BitboxLottie`. The widget owns a
fixed-size pixel buffer, retains it until LVGL deletes the canvas, and invalidates
the canvas after each new frame. Call `advance(elapsed_ms)` on the UI thread
between LVGL refreshes. It loops, skips elapsed frames, and avoids redrawing the
same frame. `advance_once(elapsed_ms)` stops on the last frame and reports completion.
No hardware acceleration is used.

`fixtures/unlock.json` was extracted from the user-provided `~/Unlock.lottie`
(`animations/12345.json`). It is 200×200, 60 FPS, and 181 frames. The archive is
unpacked at development time; firmware does not include a ZIP decoder. The other
two fixtures are synthetic: translation with transparency, and rotating curves
with a gradient and stroke.

BitBox03 uses `bitbox03/animations/unlock.json`, a copy of the supplied animation
with white strokes and fills. Its unlock screen has an opaque black background.
The HWW unlock workflow creates the lock paused on its first frame during
PIN/passphrase entry, then plays it once while unlocking the BIP39 wallet.
Completion or cancellation restores the prior screen and releases the animation.

Run these commands from the repository root after `./scripts/bootstrap-cargo-config`.

## Host measurements

```sh
cargo run --manifest-path src/rust/Cargo.toml -p bitbox-lottie \
  --release --features metrics --example benchmark -- \
  src/rust/bitbox-lottie/fixtures/unlock.json 200 200 /tmp/unlock.ppm
```

The benchmark renders up to 300 frames and reports parse time, first/mean/worst
frame time, and live/peak requested allocation bytes. The pixel buffer is included;
the input file, allocator metadata, and stack are excluded. The optional PPM
preview composites the frame one quarter into the animation over a checkerboard.
Host timings and allocation sizes are not Cortex-M33 measurements.

Measured on the development host with the release benchmark and all 181 frames
of `Unlock` at 200×200:

| Measurement | Result |
| --- | ---: |
| Parse peak allocation | 17,840 bytes |
| Total peak allocation, including pixels | 376,467 bytes (367.6 KiB) |
| Pixel buffer | 160,000 bytes |
| Mean / worst frame time on this host | 52.4 / 212.4 µs |

## U5G9 firmware

```sh
source ~/.venv/bin/activate
cargo build --manifest-path src/rust/Cargo.toml -p bitbox03-firmware \
  --target thumbv8m.main-none-eabihf \
  --features board-stm32u5g9j-tb,rtt
```

The ELF is `src/rust/target/thumbv8m.main-none-eabihf/debug/bitbox03-firmware`.
Firmware starts with the normal UI and uses a 512 KiB Rust heap to accommodate
the unlock animation. Lottie is always available through `bitbox-lvgl`;
RTT logging is selected separately with `rtt`. The tlottie package is compiled
at optimization level 3 in both development and release builds.

For release size measurements, omit `rtt` (production builds prohibit RTT):

```sh
cargo build --manifest-path src/rust/Cargo.toml -p bitbox03-firmware \
  --target thumbv8m.main-none-eabihf --release \
  --features board-stm32u5g9j-tb
arm-none-eabi-size src/rust/target/thumbv8m.main-none-eabihf/release/bitbox03-firmware
```

The host benchmark does not establish hardware frame times, heap consumption,
or stack use.

## Checks

```sh
cargo test --manifest-path src/rust/Cargo.toml \
  -p bitbox-lottie -p bitbox-lvgl -p bitbox03 --all-features -- --test-threads 1
cargo check --manifest-path src/rust/Cargo.toml -p bitbox-lottie \
  --target thumbv8m.main-none-eabihf
```

Tests cover relative frame indexing with nonzero in-points, loop timing, output
validation, all frames of `Unlock`, premultiplied colors and LVGL composition,
buffer lifetime across Rust-handle and LVGL-parent deletion, one-shot unlock
playback, and screen restoration on completion or cancellation.

The U5G9 firmware links in development mode with RTT. Clippy completes with
existing dependency and wrapper warnings.

The adapted tlottie library suite reports 243 passing and five failing tests when
run in release mode with `cpu,no-std,small-cache` and one test thread. All five
failures also reproduce on the unmodified pinned upstream source with `cpu,no-std`:

- `dos::animated_repeater_product_stays_bounded`
- `dos::clipped_dashed_round_join_zigzag_stays_bounded`
- `dos::compounding_repeaters_are_rejected`
- `dos::nested_track_matte_target_surfaces_stay_bounded`
- `dos::renderer_rejects_large_canvas_before_allocating_fallback`

The first four exceed upstream's 32 MiB test allocation budget; the last returns
a buffer-size error instead of a memory-limit error. Those upstream resource
limits need further work before accepting arbitrary animations on the device.
