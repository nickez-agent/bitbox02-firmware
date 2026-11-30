// SPDX-License-Identifier: Apache-2.0

use embassy_stm32::{Peri, peripherals, rng};

embassy_stm32::bind_interrupts!(struct Interrupts {
    RNG => rng::InterruptHandler<peripherals::RNG>;
});

pub type Random = rng::Rng<'static, peripherals::RNG>;

pub fn new(peripheral: Peri<'static, peripherals::RNG>) -> Random {
    Random::new(peripheral, Interrupts)
}
