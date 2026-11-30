// SPDX-License-Identifier: Apache-2.0

//! USB-C connector on the discovery board: PA11/PA12 data, PG1/ADC4_IN8 VBUS sense,
//! and a 16 MHz HSE crystal. Call after `board::init()`.

use bitbox_mcu_stm32u5::pac::{self, interrupt};
use bitbox_platform_stm32u5::usb::{Driver, VbusDetect};
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::Context;
use cortex_m::peripheral::NVIC;
use embassy_stm32::{
    Peri,
    gpio::Flex,
    peripherals::{ADC4, PA11, PA12, PG1, USB_OTG_HS},
};
use embassy_sync::waitqueue::AtomicWaker;

static VBUS_WAKER: AtomicWaker = AtomicWaker::new();
static VBUS_PRESENT: AtomicBool = AtomicBool::new(false);

pub struct Vbus {
    _sense_pin: Flex<'static>,
    _adc: Peri<'static, ADC4>,
}

impl VbusDetect for Vbus {
    fn poll_vbus(cx: &mut Context<'_>) -> bool {
        VBUS_WAKER.register(cx.waker());
        VBUS_PRESENT.load(Ordering::Acquire)
    }
}

impl Drop for Vbus {
    fn drop(&mut self) {
        NVIC::mask(pac::Interrupt::ADC4);
        pac::ADC4.ier().write(|w| w.0 = 0);
        // SAFETY: Vbus owns ADC4. Reset stops its conversions before disabling its
        // clock. Other users of the analog supply and kernel clock are unaffected.
        critical_section::with(|_| {
            let rcc = pac::RCC;
            rcc.ahb3rstr().modify(|w| w.set_adc4rst(true));
            rcc.ahb3rstr().modify(|w| w.set_adc4rst(false));
            rcc.ahb3enr().modify(|w| w.set_adc4en(false));
        });
        VBUS_PRESENT.store(false, Ordering::Release);
        VBUS_WAKER.wake();
    }
}

#[interrupt]
fn ADC4() {
    // SAFETY: Vbus owns ADC4. Only this handler reads samples and changes the
    // watchdog window after initialization; Drop masks the IRQ before teardown.
    let adc = pac::ADC4;
    if adc.isr().read().awd(0) {
        let sample = adc.dr().read().data() as u16;
        let powered = crate::usb_vbus::present(sample, VBUS_PRESENT.load(Ordering::Relaxed));
        set_watchdog_window(adc, powered);
        adc.isr().write(|w| w.set_awd(0, true));
        VBUS_PRESENT.store(powered, Ordering::Release);
        VBUS_WAKER.wake();
    }
}

fn set_watchdog_window(adc: pac::adc::Adc4, powered: bool) {
    let (low, high) = crate::usb_vbus::watchdog_window(powered);
    adc.awd1tr().write(|w| {
        w.set_lt3(low);
        w.set_ht3(high);
    });
}

pub fn new(
    peripheral: Peri<'static, USB_OTG_HS>,
    dp: Peri<'static, PA12>,
    dm: Peri<'static, PA11>,
    sense_pin: Peri<'static, PG1>,
    adc_peripheral: Peri<'static, ADC4>,
    out_buffer: &'static mut [u8],
) -> Driver<Vbus> {
    NVIC::mask(pac::Interrupt::ADC4);
    let mut sense_pin = Flex::new(sense_pin);
    // PG1 is behind a 330k/27k divider: 5 V VBUS is only 0.38 V here.
    // GPIO/EXTI sensing never sees a digital high. Use ADC4 channel 8.
    sense_pin.set_as_analog();
    let (rcc, pwr, adc) = (pac::RCC, pac::PWR, pac::ADC4);
    critical_section::with(|_| {
        rcc.ahb3enr().modify(|w| {
            w.set_pwren(true);
            w.set_adc4en(true);
        });
        let _ = rcc.ahb3enr().read();
        rcc.ahb3rstr().modify(|w| w.set_adc4rst(true));
        rcc.ahb3rstr().modify(|w| w.set_adc4rst(false));
        pwr.svmcr().modify(|w| w.set_avm1en(true));
    });
    // Keep the board's shared ADC/DAC clock selection unchanged (HCLK = 160 MHz).
    assert_eq!(
        rcc.ccipr3().read().adcdacsel(),
        pac::rcc::vals::Adcdacsel::HCLK1
    );
    wait_ready("VDDA", || pwr.svmsr().read().vdda1rdy());
    critical_section::with(|_| pwr.svmcr().modify(|w| w.set_asv(true)));
    adc.ccr()
        .write(|w| w.set_presc(pac::adc::vals::Adc4Presc::DIV16)); // 10 MHz ADC clock
    adc.cr().write(|w| w.set_advregen(true));
    wait_ready("ADC4 regulator", || adc.isr().read().ldordy());
    adc.cr().modify(|w| w.set_adcal(true));
    wait_ready("ADC4 calibration", || !adc.cr().read().adcal());
    // Allow at least four ADC clock cycles between calibration and enable.
    cortex_m::asm::delay(160);
    adc.smpr()
        .write(|w| w.set_smp(0, pac::adc::vals::Adc4SampleTime::CYCLES814_5));
    adc.chselrmod0().write(|w| w.set_chsel(8, true));
    // RM0456: ADC4 CFGR2.LFTRIG must be set; its reset value is reserved.
    adc.cfgr2().write(|w| w.set_lftrig(true));
    adc.cfgr1().write(|w| {
        w.set_cont(true);
        w.set_ovrmod(true);
        w.set_awd1en(true);
    });
    adc.isr().write(|w| w.set_adrdy(true));
    adc.cr().modify(|w| w.set_aden(true));
    wait_ready("ADC4 ready", || adc.isr().read().adrdy());
    adc.cr().modify(|w| w.set_adstart(true));
    wait_ready("ADC4 sample", || adc.isr().read().eoc());
    let sample = adc.dr().read().data() as u16;
    let powered = crate::usb_vbus::present(sample, false);
    VBUS_PRESENT.store(powered, Ordering::Release);
    set_watchdog_window(adc, powered);
    adc.isr().write(|w| w.set_awd(0, true));
    adc.ier().write(|w| w.set_awdie(0, true));
    NVIC::unpend(pac::Interrupt::ADC4);
    // SAFETY: ADC4, the watchdog window, and the static state are ready.
    unsafe { NVIC::unmask(pac::Interrupt::ADC4) };
    log::info!("USB: VBUS ADC sample {sample}, present={powered}");
    Driver::new(
        peripheral,
        dp,
        dm,
        out_buffer,
        Vbus {
            _sense_pin: sense_pin,
            _adc: adc_peripheral,
        },
    )
}

fn wait_ready(stage: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..100 {
        if ready() {
            return;
        }
        cortex_m::asm::delay(160_000);
    }
    assert!(ready(), "USB: timed out waiting for {stage}");
}
