use alloc::{boxed::Box, string::String, vec::Vec};
use bitbox_hal::memory::{
    self, BleMetadata, Error, Language, OptigaConfigVersion, PasswordStretchAlgo,
};
use zeroize::Zeroizing;

pub struct BitBox03Memory {
    random: crate::random::BitBox03Random,
    device_name: String,
    language: Language,
    mnemonic_passphrase_enabled: bool,
    seed_birthdate: u32,
    initialized: bool,
    encrypted_seed: Option<(Vec<u8>, PasswordStretchAlgo)>,
    noise_private_key: Box<Zeroizing<[u8; 32]>>,
    noise_remote_pubkeys: Vec<[u8; 32]>,
    salt_root: Box<Zeroizing<[u8; 32]>>,
    io_protection_key: Box<Zeroizing<[u8; 32]>>,
    multisig: Vec<([u8; 32], String)>,
    optiga_config_version: OptigaConfigVersion,
}

impl BitBox03Memory {
    pub fn new(mut random: crate::random::BitBox03Random) -> Self {
        Self {
            device_name: "BitBox03 development".into(),
            language: Language::English,
            mnemonic_passphrase_enabled: false,
            seed_birthdate: 0,
            initialized: false,
            encrypted_seed: None,
            noise_private_key: random.secret(),
            noise_remote_pubkeys: Vec::new(),
            salt_root: random.secret(),
            io_protection_key: random.secret(),
            random,
            multisig: Vec::new(),
            optiga_config_version: OptigaConfigVersion::V1,
        }
    }
}

impl memory::Memory for BitBox03Memory {
    const BLE_FW_FLASH_CHUNK_SIZE: u32 = 4096;

    fn ble_enabled(&mut self) -> bool {
        false
    }

    fn ble_enable(&mut self, enable: bool) -> Result<(), ()> {
        if enable { Err(()) } else { Ok(()) }
    }

    fn get_active_ble_firmware_version(&mut self) -> Result<String, Error> {
        Ok("unavailable".into())
    }

    fn get_bootloader_version(&mut self) -> Option<String> {
        None
    }

    fn get_stage0_version(&mut self) -> Option<u16> {
        None
    }

    fn ble_firmware_flash_chunk(
        &mut self,
        _slot: memory::BleFirmwareSlot,
        _chunk_index: u32,
        _chunk: &[u8],
    ) -> Result<(), Error> {
        Err(Error::Unknown)
    }

    fn ble_get_metadata(&mut self) -> BleMetadata {
        BleMetadata {
            allowed_firmware_hash: [0; 32],
            active_index: 0,
            firmware_sizes: [0; 2],
            firmware_checksums: [0; 2],
        }
    }

    fn set_ble_metadata(&mut self, _metadata: &BleMetadata) -> Result<(), Error> {
        Err(Error::Unknown)
    }

    fn get_securechip_type(&mut self) -> Result<memory::SecurechipType, ()> {
        Ok(memory::SecurechipType::Optiga)
    }

    fn get_platform(&mut self) -> Result<memory::Platform, ()> {
        Ok(memory::Platform::BitBox03)
    }

    fn get_device_name(&mut self) -> String {
        self.device_name.clone()
    }

    fn set_device_name(&mut self, name: &str) -> Result<(), Error> {
        if name.is_empty() || name.len() > memory::DEVICE_NAME_MAX_LEN {
            return Err(Error::InvalidInput);
        }
        self.device_name = name.into();
        Ok(())
    }

    fn get_device_language(&mut self) -> Language {
        self.language
    }

    fn set_device_language(&mut self, language: Language) -> Result<(), Error> {
        self.language = language;
        Ok(())
    }

    fn is_mnemonic_passphrase_enabled(&mut self) -> bool {
        self.mnemonic_passphrase_enabled
    }

    fn set_mnemonic_passphrase_enabled(&mut self, enabled: bool) -> Result<(), ()> {
        self.mnemonic_passphrase_enabled = enabled;
        Ok(())
    }

    fn set_seed_birthdate(&mut self, timestamp: u32) -> Result<(), ()> {
        self.seed_birthdate = timestamp;
        Ok(())
    }

    fn get_seed_birthdate(&mut self) -> u32 {
        self.seed_birthdate
    }

    fn is_seeded(&mut self) -> bool {
        self.encrypted_seed.is_some()
    }

    fn is_initialized(&mut self) -> bool {
        self.initialized
    }

    fn set_initialized(&mut self) -> Result<(), ()> {
        if !self.is_seeded() {
            return Err(());
        }
        self.initialized = true;
        Ok(())
    }

    fn get_encrypted_seed_and_hmac(&mut self) -> Result<(Vec<u8>, PasswordStretchAlgo), ()> {
        self.encrypted_seed.clone().ok_or(())
    }

    fn set_encrypted_seed_and_hmac(
        &mut self,
        data: &[u8],
        algo: PasswordStretchAlgo,
    ) -> Result<(), ()> {
        if data.is_empty() || data.len() > 96 {
            return Err(());
        }
        self.encrypted_seed = Some((data.to_vec(), algo));
        Ok(())
    }

    fn reset_hww(&mut self) -> Result<(), ()> {
        *self = Self::new(self.random.clone());
        Ok(())
    }

    fn get_noise_static_private_key(&mut self) -> Result<Zeroizing<[u8; 32]>, ()> {
        Ok(self.noise_private_key.as_ref().clone())
    }

    fn check_noise_remote_static_pubkey(&mut self, pubkey: &[u8; 32]) -> bool {
        self.noise_remote_pubkeys.contains(pubkey)
    }

    fn add_noise_remote_static_pubkey(&mut self, pubkey: &[u8; 32]) -> Result<(), ()> {
        if !self.noise_remote_pubkeys.contains(pubkey) {
            if self.noise_remote_pubkeys.len() == 5 {
                self.noise_remote_pubkeys.remove(0);
            }
            self.noise_remote_pubkeys.push(*pubkey);
        }
        Ok(())
    }

    fn get_salt_root(&mut self) -> Result<Zeroizing<Vec<u8>>, ()> {
        Ok(Zeroizing::new(self.salt_root.as_slice().to_vec()))
    }

    fn get_attestation_pubkey_and_certificate(
        &mut self,
        _pubkey_out: &mut [u8; 64],
        _certificate_out: &mut [u8; 64],
        _root_pubkey_identifier_out: &mut [u8; 32],
    ) -> Result<(), ()> {
        Err(())
    }

    fn get_attestation_bootloader_hash(&mut self) -> [u8; 32] {
        [0; 32]
    }

    fn multisig_set_by_hash(&mut self, hash: &[u8; 32], name: &str) -> Result<(), Error> {
        if name.is_empty() || name.len() > memory::MULTISIG_NAME_MAX_LEN {
            return Err(Error::InvalidInput);
        }
        if self.multisig.iter().any(|(h, n)| h != hash && n == name) {
            return Err(Error::DuplicateName);
        }
        if let Some((_, n)) = self.multisig.iter_mut().find(|(h, _)| h == hash) {
            *n = name.into();
        } else {
            if self.multisig.len() == 25 {
                return Err(Error::Full);
            }
            self.multisig.push((*hash, name.into()));
        }
        Ok(())
    }

    fn multisig_get_by_hash(&self, hash: &[u8; 32]) -> Option<String> {
        self.multisig
            .iter()
            .find(|(h, _)| h == hash)
            .map(|(_, n)| n.clone())
    }

    fn get_optiga_config_version(&mut self) -> Result<OptigaConfigVersion, ()> {
        Ok(self.optiga_config_version)
    }

    fn set_optiga_config_version(&mut self, version: OptigaConfigVersion) -> Result<(), ()> {
        self.optiga_config_version = version;
        Ok(())
    }

    fn get_io_protection_key(&mut self, out: &mut [u8; 32]) {
        out.copy_from_slice(self.io_protection_key.as_slice());
    }
}
