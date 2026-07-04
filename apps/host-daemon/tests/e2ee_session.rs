#![allow(dead_code)]

#[path = "../src/config.rs"]
mod config;
#[path = "../src/security.rs"]
mod security;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use config::{Config, SecurityMode};
use security::{
    decode_app_data_frame, derive_sas, encode_app_data_frame, pairing_proof,
    require_matching_noise_remote_static, AppDataKind, SecurityContext,
};

struct E2eePair {
    host: SecurityContext,
    mobile_static: Vec<u8>,
    host_transport: security::SecureTransport,
    mobile_transport: security::SecureTransport,
    handshake_hash: Vec<u8>,
    pairing_code: String,
}

fn established_pair() -> E2eePair {
    let mut host = SecurityContext::new_for_test("host-device");
    let mobile = SecurityContext::new_for_test("mobile-device");
    let pairing_code = host.generate_pairing_code().code.clone();
    let mut responder = host.create_responder_handshake().unwrap();
    let mut initiator = mobile.create_initiator_handshake().unwrap();

    let msg1 = initiator.start_handshake().unwrap();
    let msg2 = responder.process_message(&msg1).unwrap().unwrap();
    let msg3 = initiator.process_message(&msg2).unwrap().unwrap();
    assert!(initiator.is_finished());
    assert!(responder.process_message(&msg3).unwrap().is_none());
    assert!(responder.is_finished());

    let initiator_hash = initiator.handshake_hash();
    let responder_hash = responder.handshake_hash();
    assert_eq!(initiator_hash, responder_hash);

    E2eePair {
        host,
        mobile_static: mobile.public_key_bytes().to_vec(),
        host_transport: responder.into_transport().unwrap(),
        mobile_transport: initiator.into_transport().unwrap(),
        handshake_hash: responder_hash,
        pairing_code,
    }
}

#[test]
fn enforced_input_and_video_frames_are_ciphertext_not_legacy_plaintext() {
    let mut pair = established_pair();

    let input_json = br#"{"type":"mouse_move","x":42,"y":7}"#;
    let input_ciphertext = pair.mobile_transport.encrypt(input_json).unwrap();
    let input_frame = encode_app_data_frame(AppDataKind::InputJson, &input_ciphertext);

    assert!(serde_json::from_slice::<serde_json::Value>(&input_frame).is_err());
    assert_ne!(input_frame.first(), Some(&b'{'));
    let (input_kind, encrypted_input) = decode_app_data_frame(&input_frame).unwrap();
    assert_eq!(input_kind, AppDataKind::InputJson);
    assert_eq!(
        pair.host_transport.decrypt(&encrypted_input).unwrap(),
        input_json
    );

    let video_json = br#"{"type":"host_frame","format":"NXVJ","data":"raw"}"#;
    let video_ciphertext = pair.host_transport.encrypt(video_json).unwrap();
    let video_frame = encode_app_data_frame(AppDataKind::VideoFrame, &video_ciphertext);

    assert!(serde_json::from_slice::<serde_json::Value>(&video_frame).is_err());
    assert!(!video_frame.starts_with(b"NXVJ"));
    let (video_kind, encrypted_video) = decode_app_data_frame(&video_frame).unwrap();
    assert_eq!(video_kind, AppDataKind::VideoFrame);
    assert_eq!(
        pair.mobile_transport.decrypt(&encrypted_video).unwrap(),
        video_json
    );
}

#[test]
fn wrong_or_expired_pairing_code_rejects_before_input_can_be_trusted() {
    let pair = established_pair();
    let wrong = pairing_proof(b"WRONG0", &pair.handshake_hash);
    assert!(!pair.host.verify_pairing_proof(&wrong, &pair.handshake_hash));

    let mut expired = established_pair();
    let proof = pairing_proof(expired.pairing_code.as_bytes(), &expired.handshake_hash);
    expired.host.expire_pairing_code_for_test();
    assert!(!expired
        .host
        .verify_pairing_proof(&proof, &expired.handshake_hash));
}

#[test]
fn swapped_mobile_static_key_is_detected_during_auth_binding() {
    let pair = established_pair();
    let proof = pairing_proof(pair.pairing_code.as_bytes(), &pair.handshake_hash);
    assert!(pair.host.verify_pairing_proof(&proof, &pair.handshake_hash));

    let attacker = SecurityContext::new_for_test("attacker-device");
    let err = require_matching_noise_remote_static(&attacker.public_key(), &pair.mobile_static)
        .unwrap_err();

    assert!(err
        .to_string()
        .contains("mobile static key does not match Noise remote static"));
    assert!(require_matching_noise_remote_static(
        &BASE64.encode(&pair.mobile_static),
        &pair.mobile_static
    )
    .is_ok());
}

#[test]
fn sas_is_deterministic_for_both_sides() {
    let first = established_pair();
    let second = derive_sas(&first.handshake_hash);
    assert_eq!(derive_sas(&first.handshake_hash), second);
    assert_eq!(derive_sas(&[0u8; 32]), "605254");
}

#[test]
fn release_builds_cannot_downgrade_to_plaintext_demo_mode() {
    assert_eq!(Config::default().security_mode(), SecurityMode::Enforced);
    assert_eq!(
        Config::effective_security_mode_for_build(SecurityMode::Demo, true),
        SecurityMode::Enforced
    );
    assert_eq!(
        Config::effective_security_mode_for_build(SecurityMode::Demo, false),
        SecurityMode::Demo
    );
}
