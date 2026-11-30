# Lottie prototype

`Animation` isolates the UI from tlottie's composition and renderer APIs. It parses
JSON once and renders into caller-owned premultiplied `0xAARRGGBB` pixels. The
prototype accepts output sizes up to 256×256 and applies smaller parsing limits.
Rendering still uses upstream's rendering limits; these are not a guaranteed
embedded heap budget. Use approved assets measured at their intended size.

`bitbox-lvgl` exposes `BitboxLottie` behind its `lottie` feature. The widget owns a
fixed-size pixel buffer, retains it until LVGL deletes the canvas, and invalidates
the canvas after each new frame. Call `advance(elapsed_ms)` on the UI thread
between LVGL refreshes. It loops, skips elapsed frames, and avoids redrawing the
same frame. No hardware acceleration is used.

`fixtures/unlock.json` was extracted from the user-provided `~/Unlock.lottie`
(`animations/12345.json`). It is 200×200, 60 FPS, and 181 frames. The archive is
unpacked at development time; firmware does not include a ZIP decoder. The other
two fixtures are synthetic: translation with transparency, and rotating curves
with a gradient and stroke.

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

## U5G9 display and instrumentation

```sh
source ~/.venv/bin/activate
cargo build --manifest-path src/rust/Cargo.toml -p bitbox03-firmware \
  --target thumbv8m.main-none-eabihf \
  --features board-stm32u5g9j-tb,rtt
```

The ELF is `src/rust/target/thumbv8m.main-none-eabihf/debug/bitbox03-firmware`.
The demo is temporarily enabled by default in `bitbox03-firmware`. It replaces
the normal startup screen with `Unlock` at 200×200 and uses a 512 KiB Rust heap.
Pass `--no-default-features` to restore the normal startup screen and 128 KiB heap.
The tlottie package is compiled at optimization level 3 in both development and
release builds.

RTT reports parse/widget setup cycles, render mean/worst cycles, mean LVGL timer
handler cycles, Rust heap live/peak bytes, and a stack watermark. At the configured
160 MHz, divide cycles by 160,000 for milliseconds. LVGL time includes any display
presentation wait; cycle measurements include interrupts. Frame counts describe
rendered updates, not guaranteed display FPS. LVGL's separate C heap is excluded
from Rust heap counts.

The stack watermark starts before widget creation, not at reset. It paints only
unused stack below the current MSP with a 1 KiB guard. It includes later UI and
interrupt activity and has at least that guard's baseline overestimate; it is an
estimate, not proof of a worst-case stack bound.

For release size measurements, omit `rtt` (production builds prohibit RTT):

```sh
cargo build --manifest-path src/rust/Cargo.toml -p bitbox03-firmware \
  --target thumbv8m.main-none-eabihf --release \
  --features board-stm32u5g9j-tb
arm-none-eabi-size src/rust/target/thumbv8m.main-none-eabihf/release/bitbox03-firmware
```

Hardware frame times, actual heap consumption, and stack measurements require
running this ELF on the board. The host benchmark does not establish those values.

Release ELF sizes for `board-stm32u5g9j-tb`, without RTT:

| Build | `.text` + `.data` | `.bss` |
| --- | ---: | ---: |
| Normal startup | 515,660 bytes | 1,733,300 bytes |
| Lottie demo | 730,616 bytes | 2,126,568 bytes |
| Difference | +214,956 bytes | +393,268 bytes |

This compares different startup screens, not the renderer in isolation. The
`.bss` increase is mainly the larger Rust heap; both builds include display buffers.

## Checks

```sh
cargo test --manifest-path src/rust/Cargo.toml \
  -p bitbox-lottie -p bitbox-lvgl --all-features -- --test-threads 1
cargo check --manifest-path src/rust/Cargo.toml -p bitbox-lottie \
  --target thumbv8m.main-none-eabihf
```

Tests cover relative frame indexing with nonzero in-points, loop timing, output
validation, all frames of `Unlock`, premultiplied colors and LVGL composition,
and buffer lifetime across Rust-handle and LVGL-parent deletion.

The targeted crate suites pass (48 tests), and the U5G9 firmware links in both
development mode with RTT and release mode without RTT. Clippy completes with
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
