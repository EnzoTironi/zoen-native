use super::*;
use relay_admission::managed_images::Checkpoint;

fn prepared(intent: Option<String>) -> Prepared {
    let checkpoint = Checkpoint {
        generation: 1,
        sequence: 0,
        digest: "1".repeat(64),
    };
    Prepared {
        previous: checkpoint.clone(),
        next: checkpoint,
        effect_digest: "2".repeat(64),
        retirement: false,
        subject_updates: Vec::new(),
        subjects_after: None,
        intent,
    }
}

#[test]
fn historic_envelopes_preserve_prefix_domain_limit_and_errors() {
    let custody = Custody::new([7; 32], "intent-test".into());
    let format = IntentFormat::new("capture_v1_", "runtime-capture/1");
    // JSON quotes and the 40-byte seal take this payload to a 16 KiB Base64 suffix.
    let payload = "x".repeat(12_246);
    let (_, historic_bytes) = custody.seal("runtime-capture/1", &payload).unwrap();
    let suffix = STANDARD.encode(historic_bytes);
    assert_eq!(suffix.len(), 16_384);
    let historic = prepared(Some(format!("capture_v1_{suffix}")));
    assert!(format.recognizes(&historic));
    assert_eq!(format.open::<String>(&custody, &historic).unwrap(), payload);
    assert_eq!(
        format.seal(&custody, &payload),
        Err(RuntimeError::EvidenceTooLarge)
    );
    let sealed = format.seal(&custody, &42_u32).unwrap();
    let raw = STANDARD
        .decode(sealed.strip_prefix("capture_v1_").unwrap())
        .unwrap();
    assert_eq!(
        custody
            .open::<u32>("runtime-capture/1", None, &raw)
            .unwrap(),
        42
    );
    assert_eq!(
        IntentFormat::new("capture_v1_", "other").open::<String>(&custody, &historic),
        Err(RuntimeError::InvalidBinding)
    );
    assert_eq!(
        format.open::<String>(&custody, &prepared(None)),
        Err(RuntimeError::RestoreUnreconciled)
    );
    assert_eq!(
        format.open::<String>(&custody, &prepared(Some("association_v1_".into()))),
        Err(RuntimeError::RestoreUnreconciled)
    );
    assert_eq!(
        format.open::<String>(&custody, &prepared(Some("capture_v1_*".into()))),
        Err(RuntimeError::InvalidBinding)
    );
    assert_eq!(
        format.open::<String>(&custody, &prepared(Some(format!("capture_v1_{suffix}A")))),
        Err(RuntimeError::EvidenceTooLarge)
    );
}
