// SPDX-License-Identifier: Apache-2.0

use bitbox_platform_stm32u5::usb::VbusDetect;
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::Context;
use embassy_embedded_hal::shared_bus::blocking::i2c::I2cDevice;
use embassy_stm32::{
    i2c::{I2c, Master},
    mode::Blocking,
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, waitqueue::AtomicWaker};
use embedded_hal::i2c::I2c as _;

pub type I2cBus = I2c<'static, Blocking, Master>;
pub type SharedI2c = I2cDevice<'static, NoopRawMutex, I2cBus>;

static VBUS_PRESENT: AtomicBool = AtomicBool::new(false);
static VBUS_WAKER: AtomicWaker = AtomicWaker::new();

pub struct Vbus;

impl VbusDetect for Vbus {
    fn poll_vbus(cx: &mut Context<'_>) -> bool {
        VBUS_WAKER.register(cx.waker());
        VBUS_PRESENT.load(Ordering::Acquire)
    }
}

pub struct VbusMonitor {
    i2c: SharedI2c,
}

impl VbusMonitor {
    pub(super) fn new(i2c: SharedI2c) -> Self {
        Self { i2c }
    }

    pub async fn run(mut self) -> ! {
        let mut failed = false;
        loop {
            // nPM1300 VBUSINSTATUS.VBUSINPRESENT; touch shares this I2C bus.
            let mut status = [0];
            let result = self.i2c.write_read(0x6b, &[0x02, 0x07], &mut status);
            if result.is_err() && !failed {
                log::warn!("USB: cannot read nPM1300 VBUS status: {result:?}");
            }
            failed = result.is_err();
            let present = result.is_ok() && status[0] & 1 != 0;
            if VBUS_PRESENT.swap(present, Ordering::AcqRel) != present {
                VBUS_WAKER.wake();
            }
            embassy_time::Timer::after_millis(10).await;
        }
    }
}

impl Drop for VbusMonitor {
    fn drop(&mut self) {
        VBUS_PRESENT.store(false, Ordering::Release);
        VBUS_WAKER.wake();
    }
}
