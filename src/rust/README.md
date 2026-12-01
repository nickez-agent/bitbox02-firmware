# BitBox03 screen demo

The temporary default `screen-demo` feature in `bitbox03-firmware` replaces wallet startup with
a display showcase. Spectrum, precision, and orbit scenes cycle every ten seconds; tap anywhere
to advance. The demo does not initialize a wallet or run the USB wallet service.

Animation follows display presentation: LTDC's vertical-blank reload interrupt on hardware,
and vsync in the desktop preview. Missed frames are skipped using elapsed time.
The firmware removes LVGL's display refresh timer and refreshes from the main loop after RRIF.
Idle frames request a reload without changing the framebuffer so the next refresh still follows
vertical blanking. Input and application timers continue running independently of rendering.
Hardware timing is approximately 30 Hz: a 15 MHz pixel clock, 558 pixels per line, and 896 lines.
Firmware RTT logs report achieved FPS every five seconds, counting completed framebuffer swaps.
Unchanged frames that the panel scans out again are not counted.
The demo also shows FPS in the top-right corner, sampled once per second from completed
presentations. The readout's own redraws are included; unchanged readings do not trigger a redraw.
The same report counts render deadlines missed against one hardware refresh period and shows
average/maximum render and swap-wait times in microseconds. Idle refresh attempts and time waiting
for RRIF do not count as render overruns. A slow render can miss several deadlines; scene changes
are included, so a report spanning a transition can still show misses in the otherwise static scene.

Both hardware boards use NemaGFX and DMA2D for supported drawing operations, sleeping until their
completion interrupts. The testboard uses NemaVG and the NemaPVG library to accelerate rounded
gradient fills, including the spectrum bars, with a 448 KiB working pool in SRAM6. The dev-kit
uses the Cortex-M33 RevC library and a 16 KiB pool with vector graphics disabled, so its gradients
still render in software.
GPU errors or timeouts stop rendering before LVGL can reuse buffers.

From the repository root, build for either `testboard` or `dev-kit`:

```sh
source ~/.venv/bin/activate
./scripts/dev_exec.sh make firmware PRODUCT=bitbox03 BOARD=testboard
```

To build the original wallet functionality again, pass `CARGOFLAGS=--no-default-features` to
the same command, or remove `screen-demo` from the firmware crate's default features.

Preview on the desktop with:

```sh
./scripts/bootstrap-cargo-config
cargo run --manifest-path test/simulator-graphical-bb03/Cargo.toml -- --screen-demo
```

# Enums

arm-none-eabi-gcc compiles with -fshort-enums by default. This means that if all variants of an
enum fits in a small type (such as `uint8_t`), then the enum will be backed by such a small type.


With `-fno-short-enums` (the default on other platforms) all enums will be `int32_t` sized as long
as they fit, otherwise `int64_t`.  `repr(C)` in rust also follows this and can therefore not be
used. Instead all enums that are exported must have an explicit size using `repr(u8)` for example.


# Crate/Libraries organisation

We create one archive/crate/library per binary target from the `bitbox02-rust-c` crate, by
activating appropriate target feature.

* `libbootloader_rust_c.a`
* `libfirmware-btc_rust_c.a`
* etc. for each firmware and bootloader target made by CMake.

In the next layer of crates we have "business logic":

* bitbox02-rust
* util

In the next layer of crates we have safe wrappers for FFI methods:

* bitbox02

The bottom-most layer are bindings generated from C header files:

* bitbox02-sys

# Header file

We generate one header file `rust.h` and ever product specific function is `#ifdeffed` with
`RUST_PRODUCT_*` macro.

# Vendoring

Run the vendoring script `vendor-rust.sh` to vendor dependencies from
crates.io. The script will ensure that also rust std libs dependencies are
vendored.

When the toolchain (and standard libraries) are updated they usually depend on
newer versions of crates. Update our lockfile to the same versions to avoid
vendoringing duplicate versions. You can use:

```
cargo update <package> --precise <version>
```

to specify specific versions to up/downgrade to.
