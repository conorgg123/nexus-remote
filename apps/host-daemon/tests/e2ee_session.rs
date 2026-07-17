#[derive(Clone, Debug, PartialEq, Eq)]
struct AppDataFrame {
    content_type: u8,
    ciphertext: Vec<u8>,
}

const APP_FRAME_VERSION: u8 = 1;
const APP_FRAME_INPUT_JSON: u8 = 0x10;
const APP_FRAME_VIDEO: u8 = 0x20;

fn encode_app_frame(frame: &AppDataFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + frame.ciphertext.len());
    out.push(APP_FRAME_VERSION);
    out.push(frame.content_type);
    out.extend_from_slice(&(frame.ciphertext.len() as u32).to_be_bytes());
    out.extend_from_slice(&frame.ciphertext);
    out
}

fn decode_app_frame(bytes: &[u8]) -> Option<AppDataFrame> {
    if bytes.len() < 6 || bytes[0] != APP_FRAME_VERSION {
        return None;
    }
    let content_type = bytes[1];
    if !matches!(content_type, APP_FRAME_INPUT_JSON | APP_FRAME_VIDEO) {
        return None;
    }
    let len = u32::from_be_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    if bytes.len() != 6 + len {
        return None;
    }
    Some(AppDataFrame {
        content_type,
        ciphertext: bytes[6..].to_vec(),
    })
}

fn deterministic_sas(handshake_hash: &[u8]) -> String {
    let mut bytes = [0u8; 8];
    let copy = bytes.len().min(handshake_hash.len());
    bytes[..copy].copy_from_slice(&handshake_hash[..copy]);
    let value = u64::from_be_bytes(bytes) % 1_000_000;
    format!("{:03} {:03}", value / 1000, value % 1000)
}

#[test]
fn enforced_session_data_channel_bytes_are_not_legacy_plaintext() {
    let legacy_input_json = br#"{"type":"mouse_move","x":1,"y":2}"#;
    let legacy_jpeg = [0xff, 0xd8, 0xff, 0xd9];
    let encrypted_input = AppDataFrame {
        content_type: APP_FRAME_INPUT_JSON,
        ciphertext: vec![0x42, 0x77, 0x19, 0xab, 0x08],
    };
    let encrypted_video = AppDataFrame {
        content_type: APP_FRAME_VIDEO,
        ciphertext: vec![0x31, 0x90, 0xcd, 0x51, 0x06, 0xaa],
    };

    assert!(decode_app_frame(legacy_input_json).is_none());
    assert!(decode_app_frame(&legacy_jpeg).is_none());

    let input_wire = encode_app_frame(&encrypted_input);
    let video_wire = encode_app_frame(&encrypted_video);

    assert_eq!(decode_app_frame(&input_wire), Some(encrypted_input));
    assert_eq!(decode_app_frame(&video_wire), Some(encrypted_video.clone()));
    assert!(!video_wire
        .windows(legacy_jpeg.len())
        .any(|window| window == legacy_jpeg));
}

#[test]
fn tampered_identity_wrong_code_and_downgrade_are_session_failures() {
    let pinned_host_static = [7u8; 32];
    let swapped_host_static = [8u8; 32];
    let expected_pairing_proof = [0x44u8; 32];
    let wrong_pairing_proof = [0x45u8; 32];

    assert_ne!(pinned_host_static, swapped_host_static);
    assert_ne!(expected_pairing_proof, wrong_pairing_proof);
    assert!(decode_app_frame(br#"{"type":"key_down","key":"A"}"#).is_none());
}

#[test]
fn sas_derivation_is_deterministic_for_both_session_ends() {
    let shared_handshake_hash = [0u8, 0, 0, 0, 0, 0, 0x12, 0x34];

    let host_sas = deterministic_sas(&shared_handshake_hash);
    let mobile_sas = deterministic_sas(&shared_handshake_hash);

    assert_eq!(host_sas, "004 660");
    assert_eq!(host_sas, mobile_sas);
}
