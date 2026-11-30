// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![no_main]

extern crate alloc;

#[cfg(feature = "lottie-demo")]
mod lottie_demo;

use alloc::rc::Rc;
#[cfg(feature = "board-stm32u5a9j-dk")]
use bitbox_board_stm32u5a9j_dk as board;
#[cfg(feature = "board-stm32u5g9j-tb")]
use bitbox_board_testboard as board;
use bitbox_platform_stm32u5 as _;
use core::cell::RefCell;
use core::panic::PanicInfo;
use cortex_m_rt::entry;

#[global_allocator]
#[cfg(not(feature = "lottie-demo"))]
static HEAP: embedded_alloc::LlffHeap = embedded_alloc::LlffHeap::empty();

#[global_allocator]
#[cfg(feature = "lottie-demo")]
static HEAP: bitbox_lottie::metrics::TrackingAllocator<embedded_alloc::LlffHeap> =
    bitbox_lottie::metrics::TrackingAllocator::new(embedded_alloc::LlffHeap::empty());

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    log::error!("{info}");
    halt()
}

fn halt() -> ! {
    cortex_m::asm::bkpt();
    loop {
        cortex_m::asm::wfe();
    }
}

extern "C" fn lvgl_tick() -> u32 {
    bitbox_platform_stm32u5::tick_ms()
}

#[entry]
fn main() -> ! {
    unsafe {
        #[cfg(not(feature = "lottie-demo"))]
        embedded_alloc::init!(HEAP, 128 * 1024);
        #[cfg(feature = "lottie-demo")]
        {
            let heap = HEAP.inner();
            embedded_alloc::init!(heap, 512 * 1024);
        }
    }
    bitbox_debug::rtt_logger_init!();
    let peripherals = board::init();
    log::info!("Board initialized");

    bitbox_lvgl::system::init();
    bitbox_lvgl::tick::set_cb(Some(lvgl_tick));
    bitbox_lvgl::log::register_print_cb(|level, message| {
        log::info!(
            "LVGL {level:?}: {}",
            message
                .to_str()
                .unwrap_or("invalid UTF-8")
                .trim_end_matches(['\r', '\n'])
        );
    });

    // Keep the board-owned backlight and reset outputs alive for the firmware lifetime.
    let hardware = board::init_display_and_touch(peripherals);
    let mut touch = hardware.touch;
    #[cfg(feature = "lottie-demo")]
    let mut lottie_demo = None;
    let display = match hardware.display {
        Ok(mut driver) => {
            use bitbox_lvgl::{LvColorFormat, LvDisplay, LvDisplayRenderMode};
            use bitbox_platform_stm32u5::display::{Buffer, HEIGHT, WIDTH};

            let [back, front] = driver.take_framebuffers().unwrap();
            let addresses = [back.as_ptr() as usize, front.as_ptr() as usize];
            let lvgl = LvDisplay::new(WIDTH as i32, HEIGHT as i32).unwrap();
            lvgl.set_color_format(LvColorFormat::LV_COLOR_FORMAT_RGB565);
            lvgl.set_buffers(
                back,
                Some(front),
                LvDisplayRenderMode::LV_DISPLAY_RENDER_MODE_DIRECT,
            )
            .unwrap();
            let driver = Rc::new(RefCell::new(driver));
            let flush_driver = Rc::clone(&driver);
            lvgl.set_flush_cb(move |display, _area, pixels| {
                if display.flush_is_last() {
                    let buffer = if pixels as usize == addresses[0] {
                        Buffer::First
                    } else {
                        assert_eq!(pixels as usize, addresses[1]);
                        Buffer::Second
                    };
                    if let Err(error) = flush_driver.borrow_mut().present(buffer) {
                        log::error!("Display stopped: {error:?}");
                    }
                }
            });
            #[cfg(not(feature = "lottie-demo"))]
            bitbox03::BitBox03::new().init(lvgl);
            #[cfg(feature = "lottie-demo")]
            {
                lottie_demo = Some(lottie_demo::Demo::new(&lvgl));
            }
            Some(driver)
        }
        Err(error) => {
            log::error!("Display initialization failed: {error:?}; continuing without display");
            None
        }
    };
    let mut touchscreen = display
        .as_ref()
        .map(|_| bitbox03::io::touchscreen::TouchScreen::new());
    let mut last_display_status = bitbox_platform_stm32u5::tick_ms();

    log::info!("BitBox03 firmware ready");
    loop {
        if let (Some(touch), Some(touchscreen)) = (&mut touch, &mut touchscreen)
            && let Some(event) = touch.poll()
        {
            touchscreen.push(bitbox03::io::touchscreen::TouchScreenEvent {
                x: i32::from(event.x),
                y: i32::from(event.y),
                pressed: event.pressed,
            });
        }
        let now = bitbox_platform_stm32u5::tick_ms();
        if now.wrapping_sub(last_display_status) >= 5000 {
            if let Some(display) = &display {
                display.borrow().log_status();
            }
            last_display_status = now;
        }
        #[cfg(not(feature = "lottie-demo"))]
        bitbox_lvgl::timer::handler();
        #[cfg(feature = "lottie-demo")]
        if let Some(demo) = &mut lottie_demo {
            demo.tick(now);
        }
        // Consume notifications latched while processing work before sleeping.
        cortex_m::asm::wfe();
    }
}
