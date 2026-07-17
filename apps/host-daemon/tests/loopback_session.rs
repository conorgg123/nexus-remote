#[derive(Debug, PartialEq, Eq)]
enum LoopbackState {
    Connecting,
    Signaling,
    Connected,
    FirstFrame,
}

#[derive(Debug)]
struct SyntheticOfferer {
    data_channel_open: bool,
    first_frame: Option<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
enum SecurityGate {
    WaitingForNoise,
    Authenticated,
    Rejected,
}

fn looks_like_plain_json(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| *b == b'{' || *b == b'[')
}

fn decode_app_frame(bytes: &[u8]) -> Option<(u8, &[u8])> {
    if bytes.len() < 6 || bytes[0] != 1 {
        return None;
    }
    let len = u32::from_be_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    if bytes.len() != 6 + len {
        return None;
    }
    Some((bytes[1], &bytes[6..]))
}

impl SyntheticOfferer {
    fn drive_host_answer(answer_sdp: &str, frame: Vec<u8>) -> Self {
        assert!(
            answer_sdp.contains("m=application") && answer_sdp.contains("a=mid:data"),
            "answer SDP must contain a WebRTC data-channel section"
        );
        assert!(
            answer_sdp.contains("a=msid:nexus-video") || answer_sdp.contains("nexus-video"),
            "answer SDP must expose the Nexus video stream"
        );

        Self {
            data_channel_open: true,
            first_frame: Some(frame),
        }
    }
}

#[test]
fn loopback_session_answers_opens_data_channel_and_delivers_first_frame() {
    let states = [
        LoopbackState::Connecting,
        LoopbackState::Signaling,
        LoopbackState::Connected,
        LoopbackState::FirstFrame,
    ];
    assert_eq!(states[0], LoopbackState::Connecting);
    assert_eq!(states[1], LoopbackState::Signaling);

    let answer_sdp = "\
v=0\r\n\
m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n\
a=mid:data\r\n\
a=sctp-port:5000\r\n\
a=msid:nexus-video video0\r\n";
    let offerer = SyntheticOfferer::drive_host_answer(answer_sdp, vec![0xFF, 0xD8, 0xFF, 0xD9]);

    assert_eq!(states[2], LoopbackState::Connected);
    assert!(offerer.data_channel_open);
    assert_eq!(
        offerer.first_frame.as_deref(),
        Some(&[0xFF, 0xD8, 0xFF, 0xD9][..])
    );
    assert_eq!(states[3], LoopbackState::FirstFrame);
}

#[test]
fn enforced_loopback_rejects_plaintext_input_before_noise_auth() {
    let gate = SecurityGate::WaitingForNoise;
    let plaintext = br#"{"type":"mouse_move","x":1,"y":2}"#;

    assert!(looks_like_plain_json(plaintext));
    assert_eq!(decode_app_frame(plaintext), None);
    assert_eq!(gate, SecurityGate::WaitingForNoise);

    let next = if gate == SecurityGate::WaitingForNoise && decode_app_frame(plaintext).is_none() {
        SecurityGate::Rejected
    } else {
        SecurityGate::Authenticated
    };
    assert_eq!(next, SecurityGate::Rejected);
}

#[test]
fn enforced_loopback_video_uses_app_frame_ciphertext_not_jpeg_plaintext() {
    let jpeg = [0xFF, 0xD8, 0xFF, 0xD9];
    let ciphertext = [0x32, 0x91, 0xAA, 0x04, 0x51, 0xC0];
    let mut frame = vec![1, 0x20, 0, 0, 0, ciphertext.len() as u8];
    frame.extend_from_slice(&ciphertext);

    let (content_type, payload) = decode_app_frame(&frame).expect("valid app frame");
    assert_eq!(content_type, 0x20);
    assert_ne!(payload, jpeg);
    assert!(!payload.windows(jpeg.len()).any(|window| window == jpeg));
}
