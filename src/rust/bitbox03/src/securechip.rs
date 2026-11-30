use alloc::boxed::Box;
use bitbox_hal::{self as hal, memory::PasswordStretchAlgo, securechip::Error};
use digest::KeyInit;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

pub struct BitBox03SecureChip {
    random: crate::random::BitBox03Random,
    password_key: Box<Zeroizing<[u8; 32]>>,
    kdf_key: Box<Zeroizing<[u8; 32]>>,
    increments: u32,
    #[cfg(feature = "app-u2f")]
    u2f_counter: u32,
}

impl BitBox03SecureChip {
    pub fn new(mut random: crate::random::BitBox03Random) -> Self {
        Self {
            password_key: random.secret(),
            kdf_key: random.secret(),
            random,
            increments: 0,
            #[cfg(feature = "app-u2f")]
            u2f_counter: 0,
        }
    }

    fn derive(key: &[u8; 32], domain: &[u8], message: &[u8]) -> Box<Zeroizing<[u8; 32]>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
        mac.update(domain);
        mac.update(message);
        let mut result = Box::new(Zeroizing::new([0; 32]));
        digest::FixedOutput::finalize_into(mac, (&mut **result).into());
        result
    }

    fn password(&self, password: &str, algo: PasswordStretchAlgo) -> Box<Zeroizing<[u8; 32]>> {
        Self::derive(
            &self.password_key,
            match algo {
                PasswordStretchAlgo::V0 => b"development password v0",
                PasswordStretchAlgo::V1 => b"development password v1",
            },
            password.as_bytes(),
        )
    }
}

impl hal::securechip::SecureChip for BitBox03SecureChip {
    async fn random(&mut self) -> Result<Box<Zeroizing<[u8; 32]>>, Error> {
        Ok(self.random.secret())
    }

    async fn init_new_password(
        &mut self,
        _random: &mut impl hal::Random,
        _memory: &mut impl hal::Memory,
        password: &str,
        algo: PasswordStretchAlgo,
    ) -> Result<Box<Zeroizing<[u8; 32]>>, Error> {
        self.password_key = self.random.secret();
        Ok(self.password(password, algo))
    }

    async fn stretch_password(
        &mut self,
        _memory: &mut impl hal::Memory,
        password: &str,
        algo: PasswordStretchAlgo,
    ) -> Result<Box<Zeroizing<[u8; 32]>>, Error> {
        self.increments = self.increments.saturating_add(1);
        Ok(self.password(password, algo))
    }

    async fn kdf(&mut self, msg: &[u8; 32]) -> Result<Box<Zeroizing<[u8; 32]>>, Error> {
        Ok(Self::derive(&self.kdf_key, b"development kdf", msg))
    }

    async fn attestation_sign(
        &mut self,
        _challenge: &[u8; 32],
        _signature: &mut [u8; 64],
    ) -> Result<(), ()> {
        Err(())
    }

    async fn monotonic_increments_remaining(&mut self) -> Result<u32, ()> {
        Ok(1_000_000u32.saturating_sub(self.increments))
    }

    fn model(&mut self) -> Result<hal::securechip::Model, ()> {
        Ok(hal::securechip::Model::OptigaTrustM3)
    }

    async fn reset_keys(
        &mut self,
        _random: &mut impl hal::Random,
        _memory: &mut impl hal::Memory,
    ) -> Result<(), ()> {
        *self = Self::new(self.random.clone());
        Ok(())
    }

    #[cfg(feature = "app-u2f")]
    async fn u2f_counter_set(&mut self, counter: u32) -> Result<(), ()> {
        self.u2f_counter = counter;
        Ok(())
    }

    #[cfg(feature = "app-u2f")]
    async fn u2f_counter_inc(&mut self) -> Result<u32, ()> {
        self.u2f_counter = self.u2f_counter.checked_add(1).ok_or(())?;
        Ok(self.u2f_counter)
    }
}
