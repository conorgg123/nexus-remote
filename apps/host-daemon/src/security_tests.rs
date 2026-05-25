//! Security module tests
//! Task 111: Unit tests for Noise Protocol implementation

use super::*;

#[cfg(test)]
mod noise_protocol_tests {
    use super::*;

    const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

    /// Test keypair generation
    #[test]
    fn test_keypair_generation() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        let keypair = builder.generate_keypair().unwrap();
        
        assert_eq!(keypair.private.len(), 32, "Private key should be 32 bytes");
        assert_eq!(keypair.public.len(), 32, "Public key should be 32 bytes");
        assert_ne!(keypair.private, keypair.public, "Keys should be different");
    }

    /// Test keypair uniqueness
    #[test]
    fn test_keypair_uniqueness() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        let kp1 = builder.generate_keypair().unwrap();
        let kp2 = builder.generate_keypair().unwrap();
        
        assert_ne!(kp1.public, kp2.public, "Different keypairs should have different public keys");
        assert_ne!(kp1.private, kp2.private, "Different keypairs should have different private keys");
    }

    /// Test complete XX handshake between initiator and responder
    #[test]
    fn test_xx_handshake_complete() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        
        // Generate keypairs for both parties
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();
        
        // Create handshake states
        let mut initiator = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .expect("Failed to create initiator");
        
        let mut responder = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .expect("Failed to create responder");
        
        let mut buf = vec![0u8; 65535];
        
        // Message 1: Initiator -> Responder (e)
        let len = initiator.write_message(&[], &mut buf).expect("Failed to write msg1");
        let msg1 = buf[..len].to_vec();
        assert!(len > 0, "Message 1 should not be empty");
        
        // Responder processes message 1
        responder.read_message(&msg1, &mut buf).expect("Failed to read msg1");
        
        // Message 2: Responder -> Initiator (e, ee, s, es)
        let len = responder.write_message(&[], &mut buf).expect("Failed to write msg2");
        let msg2 = buf[..len].to_vec();
        assert!(len > 0, "Message 2 should not be empty");
        
        // Initiator processes message 2
        initiator.read_message(&msg2, &mut buf).expect("Failed to read msg2");
        
        // Message 3: Initiator -> Responder (s, se)
        let len = initiator.write_message(&[], &mut buf).expect("Failed to write msg3");
        let msg3 = buf[..len].to_vec();
        assert!(len > 0, "Message 3 should not be empty");
        
        // Responder processes message 3
        responder.read_message(&msg3, &mut buf).expect("Failed to read msg3");
        
        // Both should be finished
        assert!(initiator.is_handshake_finished(), "Initiator handshake should be complete");
        assert!(responder.is_handshake_finished(), "Responder handshake should be complete");
    }

    /// Test transport mode encryption/decryption
    #[test]
    fn test_transport_encryption() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();
        
        // Complete handshake
        let mut initiator = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();
        
        let mut responder = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();
        
        let mut buf = vec![0u8; 65535];
        
        // Handshake (simplified)
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        let len = responder.write_message(&[], &mut buf).unwrap();
        initiator.read_message(&buf[..len], &mut buf).unwrap();
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        
        // Convert to transport mode
        let mut initiator_transport = initiator.into_transport_mode().unwrap();
        let mut responder_transport = responder.into_transport_mode().unwrap();
        
        // Test encryption from initiator to responder
        let plaintext = b"Hello, secure world! This is a test message.";
        let len = initiator_transport.write_message(plaintext, &mut buf).unwrap();
        let ciphertext = &buf[..len];
        
        assert_ne!(ciphertext, plaintext, "Ciphertext should differ from plaintext");
        assert!(len > plaintext.len(), "Ciphertext should include auth tag");
        
        // Test decryption
        let len = responder_transport.read_message(ciphertext, &mut buf).unwrap();
        let decrypted = &buf[..len];
        
        assert_eq!(decrypted, plaintext, "Decrypted message should match original");
    }

    /// Test bidirectional communication
    #[test]
    fn test_bidirectional_transport() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();
        
        // Complete handshake
        let mut initiator = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();
        
        let mut responder = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();
        
        let mut buf = vec![0u8; 65535];
        
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        let len = responder.write_message(&[], &mut buf).unwrap();
        initiator.read_message(&buf[..len], &mut buf).unwrap();
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        
        let mut i_transport = initiator.into_transport_mode().unwrap();
        let mut r_transport = responder.into_transport_mode().unwrap();
        
        // Initiator -> Responder
        let msg1 = b"Hello from initiator";
        let len = i_transport.write_message(msg1, &mut buf).unwrap();
        let len = r_transport.read_message(&buf[..len], &mut buf).unwrap();
        assert_eq!(&buf[..len], msg1);
        
        // Responder -> Initiator
        let msg2 = b"Hello from responder";
        let len = r_transport.write_message(msg2, &mut buf).unwrap();
        let len = i_transport.read_message(&buf[..len], &mut buf).unwrap();
        assert_eq!(&buf[..len], msg2);
    }

    /// Test tampered ciphertext detection
    #[test]
    fn test_tamper_detection() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();
        
        let mut initiator = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();
        
        let mut responder = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();
        
        let mut buf = vec![0u8; 65535];
        
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        let len = responder.write_message(&[], &mut buf).unwrap();
        initiator.read_message(&buf[..len], &mut buf).unwrap();
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        
        let mut i_transport = initiator.into_transport_mode().unwrap();
        let mut r_transport = responder.into_transport_mode().unwrap();
        
        // Encrypt a message
        let plaintext = b"Secret message";
        let len = i_transport.write_message(plaintext, &mut buf).unwrap();
        let mut ciphertext = buf[..len].to_vec();
        
        // Tamper with the ciphertext
        if let Some(byte) = ciphertext.get_mut(0) {
            *byte ^= 0xFF;
        }
        
        // Decryption should fail
        let result = r_transport.read_message(&ciphertext, &mut buf);
        assert!(result.is_err(), "Tampered ciphertext should fail to decrypt");
    }

    /// Test remote public key retrieval
    #[test]
    fn test_remote_public_key_after_handshake() {
        let builder = snow::Builder::new(PATTERN.parse().unwrap());
        
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();
        
        let mut initiator = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();
        
        let mut responder = snow::Builder::new(PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();
        
        let mut buf = vec![0u8; 65535];
        
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        let len = responder.write_message(&[], &mut buf).unwrap();
        initiator.read_message(&buf[..len], &mut buf).unwrap();
        let len = initiator.write_message(&[], &mut buf).unwrap();
        responder.read_message(&buf[..len], &mut buf).unwrap();
        
        // Verify remote public keys match
        let initiator_sees = initiator.get_remote_static();
        let responder_sees = responder.get_remote_static();
        
        assert!(initiator_sees.is_some(), "Initiator should have responder's public key");
        assert!(responder_sees.is_some(), "Responder should have initiator's public key");
        
        assert_eq!(initiator_sees.unwrap(), &responder_keypair.public, 
            "Initiator should see responder's correct public key");
        assert_eq!(responder_sees.unwrap(), &initiator_keypair.public,
            "Responder should see initiator's correct public key");
    }
}

#[cfg(test)]
mod pairing_code_tests {
    use super::*;

    /// Test pairing code format (6 alphanumeric chars)
    #[test]
    fn test_pairing_code_format() {
        let charset = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        
        // Generate multiple codes and verify format
        for _ in 0..10 {
            let mut rng_bytes = [0u8; 6];
            getrandom::getrandom(&mut rng_bytes).unwrap();
            
            let code: String = rng_bytes.iter()
                .map(|b| charset[(*b as usize) % charset.len()] as char)
                .collect();
            
            assert_eq!(code.len(), 6, "Code should be 6 characters");
            assert!(code.chars().all(|c| c.is_ascii_alphanumeric()), 
                "Code should be alphanumeric");
            assert!(code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()), 
                "Code should be uppercase or digit");
        }
    }

    /// Test pairing code expiry
    #[test]
    fn test_pairing_code_expiry() {
        let code = PairingCode {
            code: "ABC123".to_string(),
            created_at: std::time::Instant::now(),
            public_key: vec![0u8; 32],
        };
        
        assert!(!code.is_expired(), "Fresh code should not be expired");
        assert!(code.remaining_secs() > 0, "Fresh code should have remaining time");
    }
}
