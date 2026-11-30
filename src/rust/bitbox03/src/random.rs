use alloc::{boxed::Box, rc::Rc};
use bitbox_hal as hal;
use core::cell::RefCell;
use zeroize::Zeroizing;

type FillRandom = Box<dyn FnMut(&mut [u8; 32])>;

#[derive(Clone)]
pub struct BitBox03Random {
    source: Rc<RefCell<FillRandom>>,
}

impl BitBox03Random {
    pub fn new(fill: impl FnMut(&mut [u8; 32]) + 'static) -> Self {
        Self {
            source: Rc::new(RefCell::new(Box::new(fill))),
        }
    }

    pub fn secret(&mut self) -> Box<Zeroizing<[u8; 32]>> {
        let mut secret = Box::new(Zeroizing::new([0; 32]));
        (self.source.borrow_mut())(&mut secret);
        secret
    }
}

impl hal::random::Random for BitBox03Random {
    fn factory_randomness(&mut self) -> &'static [u8; 32] {
        &[0; 32]
    }

    fn mcu_32_bytes(&mut self, out: &mut [u8; 32]) {
        (self.source.borrow_mut())(out);
    }
}
