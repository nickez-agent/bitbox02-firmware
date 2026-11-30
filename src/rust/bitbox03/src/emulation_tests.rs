// SPDX-License-Identifier: Apache-2.0

use super::*;
use alloc::{boxed::Box, vec::Vec};
use bitbox_hal::{Eeprom, Hal, Memory, Random};
use bitbox02_rust::{
    hal::testing::{Screen, TestingRandom, TestingUi},
    hww::process_packet,
    keystore, pb,
};
use prost::Message;

struct EmulatedHal {
    state: BitBox03State,
    ui: TestingUi<'static>,
}

impl Hal for EmulatedHal {
    type Ui = TestingUi<'static>;
    type Random = random::BitBox03Random;
    type Sd = sd::BitBox03Sd;
    type SecureChip = securechip::BitBox03SecureChip;
    type Memory = memory::BitBox03Memory;
    type Eeprom = eeprom::BitBox03Eeprom;
    type System = system::BitBox03System;

    fn as_mut(
        &mut self,
    ) -> hal::HalSubsystems<
        '_,
        Self::Ui,
        Self::Random,
        Self::Sd,
        Self::SecureChip,
        Self::Memory,
        Self::Eeprom,
        Self::System,
    > {
        hal::HalSubsystems {
            ui: &mut self.ui,
            random: &mut self.state.random,
            sd: &mut self.state.sd,
            securechip: &mut self.state.securechip,
            memory: &mut self.state.memory,
            eeprom: &mut self.state.eeprom,
            system: &mut self.state.system,
        }
    }
}

#[async_test::test]
async fn test_emulated_hww_unlock() {
    let mut source = TestingRandom::new();
    let mut hal = EmulatedHal {
        state: BitBox03State::new(random::BitBox03Random::new(move |out| {
            source.mcu_32_bytes(out)
        })),
        ui: TestingUi::new(),
    };
    bitbox02_rust::secp256k1::init(&mut hal).await.unwrap();
    keystore::encrypt_and_store_seed(&mut hal, &[0; 32], "1234")
        .await
        .unwrap();
    hal.memory().set_initialized().unwrap();
    keystore::lock();
    assert!(keystore::is_locked());
    assert!(matches!(
        keystore::unlock(&mut hal, "0000").await,
        Err(keystore::Error::IncorrectPassword)
    ));
    assert!(keystore::is_locked());
    assert_eq!(hal.eeprom().get_unlock_attempts(), 1);

    let mut attestation = alloc::vec![b'a'];
    attestation.extend_from_slice(&[0; 32]);
    assert_eq!(process_packet(&mut hal, attestation).await, [1]);

    assert_eq!(process_packet(&mut hal, b"h".to_vec()).await, [0]);
    let mut host = bitbox_noise::testing::make_mock_host();
    let mut handshake = alloc::vec![b'H'];
    handshake.extend_from_slice(&host.write_message_vec(b"").unwrap());
    let response = process_packet(&mut hal, handshake).await;
    assert_eq!(response[0], 0);
    let payload = host.read_message_vec(&response[1..]).unwrap();
    let mut handshake = alloc::vec![b'H'];
    handshake.extend_from_slice(&host.write_message_vec(&payload).unwrap());
    assert_eq!(process_packet(&mut hal, handshake).await, [0, 1]);
    assert_eq!(process_packet(&mut hal, b"v".to_vec()).await, [0]);
    assert!(
        matches!(hal.ui.screens.last(), Some(Screen::Confirm { title, .. }) if title == "Pairing code")
    );
    let (mut send, mut receive) = host.get_ciphers();

    hal.ui.set_enter_string(Box::new(|params| {
        assert!(params.hide);
        Ok("1234".into())
    }));
    assert_eq!(process_packet(&mut hal, b"u".to_vec()).await, [0]);
    assert!(!keystore::is_locked());
    assert_eq!(hal.eeprom().get_unlock_attempts(), 0);
    assert_eq!(
        keystore::copy_seed(&mut hal).await.unwrap().as_slice(),
        &[0; 32]
    );
    assert!(hal.ui.screens.contains(&Screen::UnlockAnimationPaused));
    assert!(hal.ui.screens.contains(&Screen::UnlockAnimationPlayed));

    let mut encrypt = |request| {
        let encoded = pb::Request {
            request: Some(request),
        }
        .encode_to_vec();
        let mut packet = alloc::vec![b'n'];
        packet.extend_from_slice(&send.encrypt_vec(&encoded));
        packet
    };
    let mut decrypt = |packet: Vec<u8>| {
        assert_eq!(packet[0], 0);
        let response = receive.decrypt_vec(&packet[1..]).unwrap();
        pb::Response::decode(response.as_slice())
            .unwrap()
            .response
            .unwrap()
    };
    let response = decrypt(
        process_packet(
            &mut hal,
            encrypt(pb::request::Request::DeviceInfo(pb::DeviceInfoRequest {})),
        )
        .await,
    );
    match response {
        pb::response::Response::DeviceInfo(info) => {
            assert!(info.initialized);
            assert_eq!(info.name, "BitBox03 development");
            assert!(!info.bluetooth.unwrap().enabled);
        }
        other => panic!("unexpected response: {other:?}"),
    }

    keystore::lock();
    let response = decrypt(
        process_packet(
            &mut hal,
            encrypt(pb::request::Request::Unlock(pb::UnlockRequest {})),
        )
        .await,
    );
    assert_eq!(
        response,
        pb::response::Response::Unlock(pb::UnlockResponse {
            state: pb::unlock_response::State::Done as i32
        })
    );
    assert!(!keystore::is_locked());

    bitbox02_rust::hww::reset_session(&mut hal);
    assert_eq!(
        process_packet(
            &mut hal,
            encrypt(pb::request::Request::DeviceInfo(pb::DeviceInfoRequest {}))
        )
        .await,
        [1]
    );
    keystore::lock();
    let private_key = hal.memory().get_noise_static_private_key().unwrap();
    hal.memory()
        .add_noise_remote_static_pubkey(&[1; 32])
        .unwrap();
    hal.memory().reset_hww().unwrap();
    assert!(!hal.memory().is_initialized());
    assert!(!hal.memory().is_seeded());
    assert!(!hal.memory().check_noise_remote_static_pubkey(&[1; 32]));
    assert_ne!(
        private_key,
        hal.memory().get_noise_static_private_key().unwrap()
    );
}
