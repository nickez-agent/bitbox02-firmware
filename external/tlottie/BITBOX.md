# BitBox prototype integration

Source: <https://github.com/dkaraush/tlottie>, version 1.0.6,
commit `92df98dc209bc39b1e567ec74a8c86a0af5239de`.
The upstream MIT license is in `LICENSE`.

This snapshot contains the Rust sources and package metadata. Upstream examples,
tools, C headers, and the standalone lockfile are omitted. The firmware uses the
Rust library API, with `default-features = false` and `cpu`, `no-std`, `small-cache`.
Neither the C API nor the WASM runtime is enabled.

Local changes:

- Build an `rlib` only, so bare-metal consumers supply the allocator and panic handler.
- Replace the `no_std` C math shim with Rust `libm`, including its architecture optimizations.
- Add `small-cache`: 16 KiB coverage and gradient-source cache budgets, 8 KiB
  entry limits, and shrinking of admitted entries. These are cache accounting
  budgets, not a bound on total heap use or transient allocations.
- Keep the cache-generation test's entries within the smaller entry limit,
  including the 64-byte accounting overhead.
- Pin the unused-on-ARM WASM allocator to the already vendored `dlmalloc` 0.2.11.
- Format the modified Rust files with edition 2024.

The adapter and measurements live in `src/rust/bitbox-lottie`. Transitive
dependencies are maintained with `./external/vendor-rust.sh`.
