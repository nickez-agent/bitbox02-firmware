// SPDX-License-Identifier: Apache-2.0

#![no_std]

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub mod usb;

#[path = "../../bitbox-platform-stm32u5/src/bitbox03_memory.rs"]
pub mod memory;

#[cfg(all(target_arch = "arm", target_os = "none"))]
mod backlight;

#[cfg(all(target_arch = "arm", target_os = "none"))]
use bitbox_platform_stm32u5::{
    display::{Display, Error as DisplayError},
    touch::{InterruptHandler, Touch},
};
#[cfg(all(target_arch = "arm", target_os = "none"))]
use embassy_stm32::gpio::{Level, Output, Speed};

#[cfg(all(target_arch = "arm", target_os = "none"))]
embassy_stm32::bind_interrupts!(struct TouchInterrupts {
    EXTI1 => InterruptHandler;
});

#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(no_mangle)]
extern "C" fn assert_failed(_file: *mut u8, line: u32) -> ! {
    panic!("ST HAL assertion failed at line {line}");
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn init() -> bitbox_platform_stm32u5::Peripherals {
    // Reading through this HAL API also clears the sticky flags for the next failure.
    let reset = unsafe { bitbox_platform_stm32u5_sys::HAL_RCC_GetResetSource() };
    log::info!("Reset flags: {reset:#010x}");
    let mut config = bitbox_platform_stm32u5::Config::default();
    config.rcc.hse = Some(embassy_stm32::rcc::Hse {
        freq: embassy_stm32::time::Hertz(bitbox_platform_stm32u5_sys::HSE_VALUE),
        mode: embassy_stm32::rcc::HseMode::Oscillator,
    });
    config.rcc.mux.otghssel = embassy_stm32::rcc::mux::Otghssel::HSE;
    let peripherals = bitbox_platform_stm32u5::init(config);
    assert_eq!(
        unsafe { bitbox_platform_stm32u5_sys::HAL_ICACHE_Enable() },
        bitbox_platform_stm32u5_sys::HAL_StatusTypeDef::HAL_OK,
    );
    peripherals
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub struct Hardware {
    pub random: bitbox_platform_stm32u5::random::Random,
    pub display: Result<Display, DisplayError>,
    pub touch: Option<Touch<usb::SharedI2c>>,
    pub usb: bitbox_platform_stm32u5::usb::Driver<usb::Vbus>,
    pub usb_vbus: usb::VbusMonitor,
    _backlight: backlight::Backlight,
    _touch_reset: Output<'static>,
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn init_hardware(
    mut p: embassy_stm32::Peripherals,
    usb_out_buffer: &'static mut [u8],
) -> Hardware {
    use core::cell::RefCell;
    use embassy_stm32::i2c::{Config, I2c};
    use embassy_sync::blocking_mutex::NoopMutex;
    use static_cell::StaticCell;

    let mut backlight = backlight::Backlight::new(p.PB9, p.TIM2, p.PB10);
    let mut panel_reset = Output::new(p.PC3, Level::Low, Speed::Low);
    let mut touch_reset = Output::new(p.PB2, Level::Low, Speed::Low);
    // The touch reset sequence holds the panel in reset for more than 20 ms.
    Touch::reset(&mut touch_reset, p.PB1.reborrow());
    panel_reset.set_high();
    let display = Display::new(panel_reset, p.LTDC, p.DSIHOST);
    static I2C_BUS: StaticCell<NoopMutex<RefCell<usb::I2cBus>>> = StaticCell::new();
    let mut config = Config::default();
    config.frequency = embassy_stm32::time::Hertz::khz(100);
    config.gpio_speed = Speed::Low;
    config.timeout = embassy_time::Duration::from_millis(50);
    let i2c = I2c::new_blocking(p.I2C1, p.PG14, p.PG13, config);
    let bus = I2C_BUS.init(NoopMutex::new(RefCell::new(i2c)));
    let usb_vbus = usb::VbusMonitor::new(usb::SharedI2c::new(bus));
    let usb = bitbox_platform_stm32u5::usb::Driver::new(
        p.USB_OTG_HS,
        p.PA12,
        p.PA11,
        usb_out_buffer,
        usb::Vbus,
    );
    let touch = display.as_ref().ok().map(|_| {
        backlight.enable();
        Touch::new_with_i2c(p.PB1, p.EXTI1, usb::SharedI2c::new(bus), TouchInterrupts)
    });
    Hardware {
        random: bitbox_platform_stm32u5::random::new(p.RNG),
        display,
        touch,
        usb,
        usb_vbus,
        _backlight: backlight,
        _touch_reset: touch_reset,
    }
}
