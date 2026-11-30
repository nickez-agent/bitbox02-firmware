use bitbox_hal as hal;

pub struct BitBox03System;

impl hal::system::System for BitBox03System {
    async fn startup() {}

    fn is_btconly(&mut self) -> bool {
        false
    }

    fn reboot(&mut self) -> ! {
        #[cfg(all(target_arch = "arm", target_os = "none"))]
        cortex_m::peripheral::SCB::sys_reset();
        #[cfg(not(all(target_arch = "arm", target_os = "none")))]
        loop {
            core::hint::spin_loop();
        }
    }

    fn reboot_to_bootloader(&mut self) -> ! {
        self.reboot()
    }

    fn reset_ble(&mut self) {}
    fn communication_timeout_reset(&mut self, _value: i16) {}
}
