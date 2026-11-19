// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![no_main]

#[cfg(feature = "board-stm32u5a9j-dk")]
use bitbox_board_stm32u5a9j_dk as board;
#[cfg(feature = "board-testboard")]
use bitbox_board_testboard as board;
use bitbox_platform_stm32u5 as _;
use core::panic::PanicInfo;
use cortex_m_rt::entry;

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

#[entry]
fn main() -> ! {
    bitbox_debug::rtt_logger_init!();
    board::init();
    log::info!("BitBox03 firmware stub");

    #[cfg(feature = "board-testboard")]
    {
        let mut pmic = board::pmic::Pmic::init().unwrap();
        log::info!("nPM1300 SHPHLD interrupt enabled");
        loop {
            if pmic.take_shphld_press().unwrap() {
                log::info!("SHPHLD pressed");
                if pmic.wait_shphld_release().unwrap() > core::time::Duration::from_secs(2) {
                    log::info!("long press");
                }
            }
            cortex_m::asm::wfe();
        }
    }

    #[cfg(not(feature = "board-testboard"))]
    halt()
}
