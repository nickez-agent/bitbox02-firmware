// SPDX-License-Identifier: Apache-2.0

use bitbox_lvgl::{BitboxLottie, LvAlign, LvDisplay, ObjExt};
use cortex_m::peripheral::DWT;

pub struct Demo {
    widget: BitboxLottie,
    started: u32,
    reported: u32,
    frames: u32,
    render_cycles: u64,
    worst_render_cycles: u32,
    lvgl_cycles: u64,
    refreshes: u32,
    stack: StackWatermark,
}

impl Demo {
    pub fn new(display: &LvDisplay) -> Self {
        let mut core = cortex_m::Peripherals::take().unwrap();
        core.DCB.enable_trace();
        assert!(DWT::has_cycle_counter());
        core.DWT.enable_cycle_counter();
        let stack = StackWatermark::new();
        let screen = display.screen_active().unwrap();
        screen.set_style_bg_color(bitbox_lvgl::color::white(), 0);
        let start = DWT::cycle_count();
        let widget = BitboxLottie::new(
            &screen,
            include_bytes!("../../../bitbox-lottie/fixtures/unlock.json"),
            200,
            200,
        )
        .unwrap();
        widget
            .object()
            .unwrap()
            .align(LvAlign::LV_ALIGN_CENTER, 0, 0);
        log::info!(
            "Lottie parse/setup cycles={}, heap={} bytes",
            DWT::cycle_count().wrapping_sub(start),
            super::HEAP.live_bytes()
        );
        let now = bitbox_platform_stm32u5::tick_ms();
        Self {
            widget,
            started: now,
            reported: now,
            frames: 0,
            render_cycles: 0,
            worst_render_cycles: 0,
            lvgl_cycles: 0,
            refreshes: 0,
            stack,
        }
    }

    pub fn tick(&mut self, now: u32) {
        let start = DWT::cycle_count();
        match self.widget.advance(now.wrapping_sub(self.started)) {
            Ok(true) => {
                let cycles = DWT::cycle_count().wrapping_sub(start);
                self.frames += 1;
                self.render_cycles += u64::from(cycles);
                self.worst_render_cycles = self.worst_render_cycles.max(cycles);
            }
            Ok(false) => {}
            Err(error) => panic!("Lottie rendering failed: {error:?}"),
        }
        let start = DWT::cycle_count();
        bitbox_lvgl::timer::handler();
        self.lvgl_cycles += u64::from(DWT::cycle_count().wrapping_sub(start));
        self.refreshes += 1;
        if now.wrapping_sub(self.reported) >= 5000 && self.frames != 0 {
            log::info!(
                "Lottie frames={}, render mean/max cycles={}/{}, LVGL mean cycles={}, heap live/peak={}/{}, stack watermark={} bytes",
                self.frames,
                self.render_cycles / u64::from(self.frames),
                self.worst_render_cycles,
                self.lvgl_cycles / u64::from(self.refreshes),
                super::HEAP.live_bytes(),
                super::HEAP.peak_bytes(),
                self.stack.used(),
            );
            self.reported = now;
            self.frames = 0;
            self.render_cycles = 0;
            self.worst_render_cycles = 0;
            self.lvgl_cycles = 0;
            self.refreshes = 0;
        }
    }
}

struct StackWatermark {
    bottom: usize,
    painted_end: usize,
    top: usize,
}

impl StackWatermark {
    const MARKER: u32 = 0xa5c3f17d;

    fn new() -> Self {
        unsafe extern "C" {
            static __euninit: u32;
            static _stack_start: u32;
        }
        cortex_m::interrupt::free(|_| {
            let bottom = (&raw const __euninit) as usize;
            let top = (&raw const _stack_start) as usize;
            let painted_end = (cortex_m::register::msp::read() as usize - 1024) & !3;
            assert!(bottom < painted_end && painted_end < top);
            // The linker puts all static allocations below __euninit. Leave a guard below
            // the current MSP and mask interrupts while painting the unused stack region.
            for address in (bottom..painted_end).step_by(4) {
                unsafe { (address as *mut u32).write_volatile(Self::MARKER) };
            }
            Self {
                bottom,
                painted_end,
                top,
            }
        })
    }

    fn used(&self) -> usize {
        let first_changed = (self.bottom..self.painted_end)
            .step_by(4)
            .find(|&address| unsafe { (address as *const u32).read_volatile() } != Self::MARKER)
            .unwrap_or(self.painted_end);
        self.top - first_changed
    }
}
