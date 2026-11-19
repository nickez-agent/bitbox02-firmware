// SPDX-License-Identifier: Apache-2.0

use bitbox_mcu_stm32u5::pac::{
    GPIOG, I2C1, RCC,
    gpio::vals::{Moder, Ospeedr, Ot, Pupdr},
    i2c::{
        regs::Isr,
        vals::{Autoend, Dir},
    },
    rcc::vals::I2csel,
};
use core::sync::atomic::{AtomicBool, Ordering};

const DEVICE_ADDRESS: u16 = 0x6b;
const TIMEOUT_MS: u32 = 100;
static TAKEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Error {
    Timeout,
    Nack,
    Bus,
    ArbitrationLost,
}

pub(super) struct I2c {
    _private: (),
}

fn now() -> u32 {
    unsafe { bitbox_platform_stm32u5_sys::HAL_GetTick() }
}

impl I2c {
    pub(super) fn init() -> Result<Self, Error> {
        assert!(
            !TAKEN.swap(true, Ordering::Relaxed),
            "I2C1 already initialized"
        );
        RCC.cr().modify(|w| w.set_hsion(true));
        let start = now();
        while !RCC.cr().read().hsirdy() {
            if now().wrapping_sub(start) >= TIMEOUT_MS {
                return Err(Error::Timeout);
            }
        }
        RCC.ccipr1().modify(|w| w.set_i2c1sel(I2csel::HSI));
        RCC.ahb2enr1().modify(|w| w.set_gpiogen(true));
        RCC.apb1enr1().modify(|w| w.set_i2c1en(true));
        let _ = RCC.apb1enr1().read();

        for pin in [13, 14] {
            GPIOG.otyper().modify(|w| w.set_ot(pin, Ot::OPEN_DRAIN));
            GPIOG
                .ospeedr()
                .modify(|w| w.set_ospeedr(pin, Ospeedr::LOW_SPEED));
            GPIOG.pupdr().modify(|w| w.set_pupdr(pin, Pupdr::FLOATING));
            GPIOG.afr(1).modify(|w| w.set_afr(pin - 8, 4));
            GPIOG.moder().modify(|w| w.set_moder(pin, Moder::ALTERNATE));
        }
        Self::reset();
        Ok(Self { _private: () })
    }

    fn reset() {
        RCC.apb1rstr1().modify(|w| w.set_i2c1rst(true));
        RCC.apb1rstr1().modify(|w| w.set_i2c1rst(false));
        // HSI16, standard mode, allowing 1 us rise and 300 ns fall times.
        I2C1.timingr().write(|w| {
            w.set_presc(3);
            w.set_scldel(4);
            w.set_sdadel(2);
            w.set_sclh(19);
            w.set_scll(23);
        });
        I2C1.cr1().write(|w| w.set_pe(true));
    }

    fn wait(&self, ready: impl Fn(Isr) -> bool) -> Result<(), Error> {
        let start = now();
        loop {
            let status = I2C1.isr().read();
            if status.nackf() {
                return Err(Error::Nack);
            }
            if status.berr() || status.ovr() {
                return Err(Error::Bus);
            }
            if status.arlo() {
                return Err(Error::ArbitrationLost);
            }
            if ready(status) {
                return Ok(());
            }
            if now().wrapping_sub(start) >= TIMEOUT_MS {
                return Err(Error::Timeout);
            }
        }
    }

    fn start(&self, len: u8, direction: Dir, autoend: Autoend) {
        I2C1.cr2().write(|w| {
            w.set_sadd(DEVICE_ADDRESS << 1);
            w.set_nbytes(len);
            w.set_dir(direction);
            w.set_autoend(autoend);
            w.set_start(true);
        });
    }

    fn transmit(&self, bytes: &[u8]) -> Result<(), Error> {
        for &byte in bytes {
            self.wait(|s| s.txis())?;
            I2C1.txdr().write(|w| w.set_txdata(byte));
        }
        Ok(())
    }

    fn finish<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        if result.is_err() {
            if !I2C1.isr().read().arlo() && I2C1.isr().read().busy() {
                I2C1.cr2().modify(|w| w.set_stop(true));
                let start = now();
                while !I2C1.isr().read().stopf() && now().wrapping_sub(start) < TIMEOUT_MS {}
            }
            Self::reset();
        }
        result
    }
}

impl super::Registers for I2c {
    type Error = Error;

    fn write(&mut self, address: u16, value: u8) -> Result<(), Error> {
        let result = (|| {
            self.wait(|s| !s.busy())?;
            self.start(3, Dir::WRITE, Autoend::AUTOMATIC);
            let [bank, offset] = address.to_be_bytes();
            self.transmit(&[bank, offset, value])?;
            self.wait(|s| s.stopf())?;
            I2C1.icr().write(|w| w.set_stopcf(true));
            Ok(())
        })();
        self.finish(result)
    }

    fn read(&mut self, address: u16) -> Result<u8, Error> {
        let result = (|| {
            self.wait(|s| !s.busy())?;
            self.start(2, Dir::WRITE, Autoend::SOFTWARE);
            self.transmit(&address.to_be_bytes())?;
            self.wait(|s| s.tc())?;
            self.start(1, Dir::READ, Autoend::AUTOMATIC);
            self.wait(|s| s.rxne())?;
            let value = I2C1.rxdr().read().rxdata();
            self.wait(|s| s.stopf())?;
            I2C1.icr().write(|w| w.set_stopcf(true));
            Ok(value)
        })();
        self.finish(result)
    }
}
