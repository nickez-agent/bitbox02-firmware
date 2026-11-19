// SPDX-License-Identifier: Apache-2.0

use core::time::Duration;

const EVENTSSHPHLDSET: u16 = 0x0012;
const EVENTSSHPHLDCLR: u16 = 0x0013;
const INTENEVENTSSHPHLDSET: u16 = 0x0014;
const INTENEVENTSSHPHLDCLR: u16 = 0x0015;
const GPIOMODE1: u16 = 0x0601;
const GPIOPUEN1: u16 = 0x060b;
const GPIOPDEN1: u16 = 0x0610;
const GPIOOPENDRAIN1: u16 = 0x0615;
const SHPHLDSTATUS: u16 = 0x0b05;
const SHPHLD_PRESS: u8 = 1;
const SHPHLD_PIN_HIGH: u8 = 1;
const GPIO_INTERRUPT_OUTPUT: u8 = 5;

trait Registers {
    type Error;

    fn read(&mut self, address: u16) -> Result<u8, Self::Error>;
    fn write(&mut self, address: u16, value: u8) -> Result<(), Self::Error>;
}

fn configure_shphld_interrupt<B: Registers>(bus: &mut B) -> Result<(), B::Error> {
    bus.write(INTENEVENTSSHPHLDCLR, SHPHLD_PRESS)?;
    bus.write(GPIOPUEN1, 0)?;
    bus.write(GPIOPDEN1, 0)?;
    bus.write(GPIOOPENDRAIN1, 0)?;
    bus.write(GPIOMODE1, GPIO_INTERRUPT_OUTPUT)?;
    bus.write(EVENTSSHPHLDCLR, SHPHLD_PRESS)?;
    bus.write(INTENEVENTSSHPHLDSET, SHPHLD_PRESS)
}

fn take_shphld_press<B: Registers>(bus: &mut B) -> Result<bool, B::Error> {
    if bus.read(EVENTSSHPHLDSET)? & SHPHLD_PRESS == 0 {
        return Ok(false);
    }
    bus.write(EVENTSSHPHLDCLR, SHPHLD_PRESS)?;
    Ok(true)
}

fn wait_shphld_release<B: Registers>(
    bus: &mut B,
    mut now: impl FnMut() -> u32,
    mut wait: impl FnMut(),
) -> Result<Duration, B::Error> {
    let start = now();
    while bus.read(SHPHLDSTATUS)? & SHPHLD_PIN_HIGH == 0 {
        wait();
    }
    Ok(Duration::from_millis(u64::from(now().wrapping_sub(start))))
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
mod i2c;

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub use i2c::Error;

#[cfg(all(target_arch = "arm", target_os = "none"))]
pub use hardware::Pmic;

#[cfg(all(target_arch = "arm", target_os = "none"))]
mod hardware {
    use super::{Duration, Error, i2c::I2c};
    use bitbox_mcu_stm32u5::pac::{EXTI, Interrupt, interrupt};
    use core::sync::atomic::{AtomicBool, Ordering};
    use cortex_m::peripheral::NVIC;

    static INTERRUPT_PENDING: AtomicBool = AtomicBool::new(false);

    pub struct Pmic {
        bus: I2c,
    }

    impl Pmic {
        pub fn init() -> Result<Self, Error> {
            let mut bus = I2c::init()?;
            NVIC::mask(Interrupt::EXTI10);
            super::configure_shphld_interrupt(&mut bus)?;

            EXTI.exticr(2).modify(|w| w.set_exti(2, 3));
            EXTI.ftsr(0).modify(|w| w.set_line(10, false));
            EXTI.rtsr(0).modify(|w| w.set_line(10, true));
            EXTI.rpr(0).write(|w| w.set_line(10, true));
            EXTI.fpr(0).write(|w| w.set_line(10, true));
            EXTI.imr(0).modify(|w| w.set_line(10, true));
            // Also service an event that arrived before the MCU interrupt was enabled.
            INTERRUPT_PENDING.store(true, Ordering::Relaxed);
            NVIC::unpend(Interrupt::EXTI10);
            // The handler only touches an atomic flag and the EXTI pending bit.
            unsafe { NVIC::unmask(Interrupt::EXTI10) };
            Ok(Self { bus })
        }

        pub fn take_shphld_press(&mut self) -> Result<bool, Error> {
            if !INTERRUPT_PENDING.swap(false, Ordering::Relaxed) {
                return Ok(false);
            }
            let result = super::take_shphld_press(&mut self.bus);
            if result.is_err() {
                INTERRUPT_PENDING.store(true, Ordering::Relaxed);
                cortex_m::asm::sev();
            }
            result
        }

        pub fn wait_shphld_release(&mut self) -> Result<Duration, Error> {
            super::wait_shphld_release(
                &mut self.bus,
                || unsafe { bitbox_platform_stm32u5_sys::HAL_GetTick() },
                || unsafe { bitbox_platform_stm32u5_sys::HAL_Delay(10) },
            )
        }
    }

    #[interrupt]
    fn EXTI10() {
        EXTI.rpr(0).write(|w| w.set_line(10, true));
        INTERRUPT_PENDING.store(true, Ordering::Relaxed);
        // Keep a press between processing and WFE from being slept through.
        cortex_m::asm::sev();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    struct MockRegisters {
        values: [u8; 0x0b06],
        fail_read: bool,
        fail_write: Option<u16>,
        held_for_reads: usize,
    }

    impl MockRegisters {
        fn new() -> Self {
            Self {
                values: [0; 0x0b06],
                fail_read: false,
                fail_write: None,
                held_for_reads: 0,
            }
        }
    }

    impl Registers for MockRegisters {
        type Error = ();

        fn read(&mut self, address: u16) -> Result<u8, ()> {
            if self.fail_read {
                return Err(());
            }
            if address == 0x0b05 && self.held_for_reads > 0 {
                self.held_for_reads -= 1;
                return Ok(0x80);
            }
            Ok(self.values[usize::from(address)])
        }

        fn write(&mut self, address: u16, value: u8) -> Result<(), ()> {
            if self.fail_write == Some(address) {
                return Err(());
            }
            match address {
                0x0013 => self.values[0x0012] &= !value,
                0x0014 => self.values[0x0014] |= value,
                0x0015 => self.values[0x0014] &= !value,
                _ => self.values[usize::from(address)] = value,
            }
            Ok(())
        }
    }

    #[test]
    fn test_configure_shphld_interrupt() {
        let mut bus = MockRegisters::new();
        bus.values[0x0012] = 0x03;
        bus.values[0x0014] = 0x08;
        bus.values[0x000c] = 0x10;
        bus.values[0x0610] = 1;
        configure_shphld_interrupt(&mut bus).unwrap();
        assert_eq!(bus.values[0x0601], 5);
        assert_eq!(bus.values[0x0610], 0);
        assert_eq!(bus.values[0x0012], 0x02);
        assert_eq!(bus.values[0x0014], 0x09);
        assert_eq!(bus.values[0x000c], 0x10);
    }

    #[test]
    fn test_configure_shphld_interrupt_error() {
        let mut bus = MockRegisters::new();
        bus.values[0x0014] = 1;
        bus.fail_write = Some(GPIOMODE1);
        assert_eq!(configure_shphld_interrupt(&mut bus), Err(()));
        assert_eq!(bus.values[0x0014], 0);
    }

    #[test]
    fn test_take_shphld_press_repeated() {
        let mut bus = MockRegisters::new();
        bus.values[0x0012] = 0x02;
        assert!(!take_shphld_press(&mut bus).unwrap());
        for _ in 0..2 {
            bus.values[0x0012] |= 1;
            assert!(take_shphld_press(&mut bus).unwrap());
            assert_eq!(bus.values[0x0012], 0x02);
            assert!(!take_shphld_press(&mut bus).unwrap());
        }
    }

    #[test]
    fn test_take_shphld_press_read_error() {
        let mut bus = MockRegisters::new();
        bus.fail_read = true;
        assert_eq!(take_shphld_press(&mut bus), Err(()));
    }

    #[test]
    fn test_take_shphld_press_ack_error() {
        let mut bus = MockRegisters::new();
        bus.values[0x0012] = 1;
        bus.fail_write = Some(EVENTSSHPHLDCLR);
        assert_eq!(take_shphld_press(&mut bus), Err(()));
        assert_eq!(bus.values[0x0012], 1);
        bus.fail_write = None;
        assert!(take_shphld_press(&mut bus).unwrap());
        assert!(!take_shphld_press(&mut bus).unwrap());
    }

    #[test]
    fn test_wait_shphld_release() {
        for polls in [0, 1, 199, 200, 201, 300] {
            let mut bus = MockRegisters::new();
            bus.values[0x0b05] = 0x81;
            bus.held_for_reads = polls;
            let clock = Cell::new(100);
            let elapsed =
                wait_shphld_release(&mut bus, || clock.get(), || clock.set(clock.get() + 10))
                    .unwrap();
            assert_eq!(elapsed, Duration::from_millis(polls as u64 * 10));
            assert_eq!(bus.held_for_reads, 0);
        }
    }

    #[test]
    fn test_wait_shphld_release_tick_wrap() {
        let mut bus = MockRegisters::new();
        bus.values[0x0b05] = 1;
        bus.held_for_reads = 3;
        let clock = Cell::new(u32::MAX - 19);
        let elapsed = wait_shphld_release(
            &mut bus,
            || clock.get(),
            || clock.set(clock.get().wrapping_add(10)),
        )
        .unwrap();
        assert_eq!(elapsed, Duration::from_millis(30));
    }

    #[test]
    fn test_wait_shphld_release_read_error() {
        let mut bus = MockRegisters::new();
        bus.fail_read = true;
        assert_eq!(wait_shphld_release(&mut bus, || 0, || panic!()), Err(()));
    }
}
