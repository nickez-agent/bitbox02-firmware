// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![no_main]

extern crate alloc;

use alloc::rc::Rc;
#[cfg(feature = "board-stm32u5a9j-dk")]
use bitbox_board_stm32u5a9j_dk as board;
#[cfg(feature = "board-stm32u5g9j-tb")]
use bitbox_board_testboard as board;
use bitbox_platform_stm32u5 as _;
use core::cell::RefCell;
use core::panic::PanicInfo;
use cortex_m_rt::entry;
use static_cell::StaticCell;

static USB_OUT_BUFFER: StaticCell<[u8; 128]> = StaticCell::new();
#[cfg(not(feature = "screen-demo"))]
static USB_BUFFERS: StaticCell<bitbox_usb::Buffers<'static>> = StaticCell::new();
#[cfg(not(feature = "screen-demo"))]
static EXECUTOR: bitbox_executor::Executor = bitbox_executor::Executor::new();

#[global_allocator]
static HEAP: embedded_alloc::LlffHeap = embedded_alloc::LlffHeap::empty();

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
        embedded_alloc::init!(HEAP, 512 * 1024);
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
    let hardware = board::init_hardware(peripherals, USB_OUT_BUFFER.init([0; 128]));
    #[cfg(not(feature = "screen-demo"))]
    {
        let mut random = hardware.random;
        bitbox03::BitBox03::init_emulated(move |out| random.fill_bytes(out));
    }
    let mut touch = hardware.touch;
    #[cfg(feature = "screen-demo")]
    let mut screen_demo = None;
    let display = match hardware.display {
        Ok(mut driver) => {
            use bitbox_lvgl::{LvColorFormat, LvDisplay, LvDisplayRenderMode};
            use bitbox_platform_stm32u5::display::{Buffer, HEIGHT, WIDTH};

            let [back, front] = driver.take_framebuffers().unwrap();
            let addresses = [back.as_ptr() as usize, front.as_ptr() as usize];
            let lvgl = LvDisplay::new(WIDTH as i32, HEIGHT as i32).unwrap();
            lvgl.delete_refresh_timer();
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
            #[cfg(feature = "screen-demo")]
            {
                screen_demo = Some(bitbox03::ui::screen_demo::ScreenDemo::new(
                    lvgl,
                    bitbox_platform_stm32u5::tick_ms(),
                ));
            }
            #[cfg(not(feature = "screen-demo"))]
            bitbox03::BitBox03::new().init(lvgl);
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

    #[cfg(not(feature = "screen-demo"))]
    {
        #[cfg(feature = "board-stm32u5g9j-tb")]
        EXECUTOR.spawn(hardware.usb_vbus.run()).detach();
        let (mut usb, mut hid) = bitbox_usb::new(
            hardware.usb,
            USB_BUFFERS.init(bitbox_usb::Buffers::default()),
            "BitBox03",
        );
        EXECUTOR.spawn(async move { usb.run().await }).detach();
        EXECUTOR
            .spawn(async move {
                use bitbox02_rust::hal::{Hal, Memory};
                let mut hal = bitbox03::BitBox03::new();
                let ready = async {
                    bitbox02_rust::secp256k1::init(&mut hal)
                        .await
                        .map_err(|_| ())?;
                    // Public test seed. Recreate this RAM-only wallet on every boot.
                    bitbox02_rust::keystore::encrypt_and_store_seed(&mut hal, &[0; 32], "1234")
                        .await
                        .map_err(|_| ())?;
                    hal.memory().set_initialized()?;
                    bitbox02_rust::keystore::lock();
                    Ok::<(), ()>(())
                }
                .await;
                if ready.is_err() {
                    log::error!("Development wallet initialization failed");
                    return;
                }
                log::warn!("RAM-only development wallet ready; PIN 1234. Do not use real funds.");
                let mut transport =
                    bitbox02_rust::hww::transport::hww_transport::<bitbox03::BitBox03>();
                let mut last_tick = bitbox_platform_stm32u5::tick_ms();
                let mut elapsed_ms = 0u64;
                hid.run(
                    &mut transport,
                    move || {
                        let tick = bitbox_platform_stm32u5::tick_ms();
                        elapsed_ms += u64::from(tick.wrapping_sub(last_tick));
                        last_tick = tick;
                        elapsed_ms
                    },
                    bitbox02_rust::async_usb::spin,
                )
                .await;
            })
            .detach();
    }

    #[cfg(feature = "screen-demo")]
    log::info!("Screen demo ready; tap to change scenes");
    log::info!("BitBox03 firmware ready");
    loop {
        // HWW self-wakes while a request is pending. Bound polling to keep the UI responsive.
        #[cfg(not(feature = "screen-demo"))]
        for _ in 0..4 {
            if !EXECUTOR.try_tick() {
                break;
            }
        }
        if let (Some(touch), Some(touchscreen)) = (&mut touch, &mut touchscreen)
            && let Some(event) = touch.poll()
        {
            touchscreen.push(bitbox03::io::touchscreen::TouchScreenEvent {
                x: i32::from(event.x),
                y: i32::from(event.y),
                pressed: event.pressed,
            });
        }
        bitbox_lvgl::timer::handler();
        if let Some(display) = &display {
            let refresh = match display.borrow_mut().poll_vsync() {
                Ok(ready) => ready,
                Err(error) => {
                    log::error!("Display stopped: {error:?}");
                    false
                }
            };
            if refresh {
                display.borrow_mut().begin_frame();
                #[cfg(feature = "screen-demo")]
                if let Some(demo) = &mut screen_demo {
                    let now = bitbox_platform_stm32u5::tick_ms();
                    demo.update_fps(now, display.borrow().presented_frames());
                    demo.update(now);
                }
                bitbox_lvgl::LvDisplay::get_default().unwrap().refresh_now();
            }
        }
        let now = bitbox_platform_stm32u5::tick_ms();
        if now.wrapping_sub(last_display_status) >= 5000 {
            if let Some(display) = &display {
                display.borrow_mut().log_status();
            }
            last_display_status = now;
        }
        // Consume notifications latched while processing work before sleeping.
        cortex_m::asm::wfe();
    }
}
