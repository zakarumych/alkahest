#[path = "support/versioned.rs"]
mod support;
use alkahest_core::{BackwardDeserialize, VersionError, manual_size as api};
use support::{Value, Word};

fn width<const W: usize>() {
    let mut bytes = [0; 128];
    let n = api::serialize_versioned::<Word, _, W, 0>(&Value(42), 0, &mut bytes).unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        api::deserialize_versioned::<Word, Value, W, 1>(&bytes[..n], 0).unwrap(),
        Value(42)
    );
    let n = api::serialize_versioned::<Word, _, W, 1>(&Value(513), 1, &mut bytes).unwrap();
    assert_eq!(&bytes[..n], &[1, 2]);
    assert_eq!(
        api::deserialize_versioned::<Word, Value, W, 1>(&bytes[..n], 1).unwrap(),
        Value(513)
    );
    let n = api::serialize_versioned::<Word, _, W, 2>(&Value(513), 2, &mut bytes).unwrap();
    assert_eq!(&bytes[..n], &[1, 2, 99]);
    assert_eq!(
        api::deserialize_versioned::<Word, Value, W, 1>(&bytes[..n], 2).unwrap(),
        Value(513)
    );
}
#[test]
fn side_channel_selects_exact_history_and_latest_for_future_at_all_widths() {
    width::<1>();
    width::<2>();
    width::<3>();
    width::<4>();
    width::<5>();
    width::<6>();
    width::<7>();
    width::<8>();
    width::<9>();
    width::<10>();
    width::<11>();
    width::<12>();
    width::<13>();
    width::<14>();
    width::<15>();
    width::<16>();
}
#[test]
fn unsupported_version_rejected_before_codec_or_mutation() {
    let mut place = Value(777);
    assert!(matches!(
        api::deserialize_in_place_versioned::<Word, _, 1, 1>(&mut place, &[], 4),
        Err(VersionError::UndeclaredCompatibility { .. })
    ));
    assert_eq!(place, Value(777));
    assert!(matches!(
        api::deserialize_versioned::<Word, Value, 1, 1>(&[], 0),
        Err(VersionError::PayloadLength {
            expected: 1,
            actual: 0
        })
    ));
    assert!(matches!(
        api::deserialize_versioned::<Word, Value, 1, 1>(&[42, 99], 0),
        Err(VersionError::PayloadLength {
            expected: 1,
            actual: 2
        })
    ));
}
#[test]
fn failed_historical_decode_does_not_mutate_destination() {
    let mut place = Value(777);
    assert!(api::deserialize_in_place_versioned::<Word, _, 1, 1>(&mut place, &[], 0).is_err());
    assert_eq!(place, Value(777));
    api::deserialize_in_place_versioned::<Word, _, 1, 1>(&mut place, &[42], 0).unwrap();
    assert_eq!(place, Value(42));
}
#[test]
fn writer_cannot_relabel_or_touch_output_on_rejection() {
    let mut output = [0xAB; 32];
    assert!(matches!(
        api::serialize_versioned::<Word, _, 1, 1>(&Value(42), 0, &mut output),
        Err(VersionError::RelabeledVersion { .. })
    ));
    assert_eq!(output, [0xAB; 32]);
    assert!(matches!(
        api::pack_versioned::<Word, _, 1, 1>(&Value(42), 2, &mut output),
        Err(VersionError::RelabeledVersion { .. })
    ));
    assert_eq!(output, [0xAB; 32]);
}
#[test]
fn invalid_width_is_runtime_error_even_for_generated_dispatch_shape() {
    assert!(matches!(
        <Value as BackwardDeserialize<Word, 1>>::deserialize_backward::<0>(0, &[42]),
        Err(VersionError::UnsupportedSizeBytes(0))
    ));
    assert!(matches!(
        <Value as BackwardDeserialize<Word, 1>>::deserialize_backward::<17>(0, &[42]),
        Err(VersionError::UnsupportedSizeBytes(17))
    ));
    assert!(matches!(
        api::deserialize_versioned::<Word, Value, 0, 1>(&[42], 0),
        Err(VersionError::UnsupportedSizeBytes(0))
    ));
}
#[test]
fn version_zero_primitive_needs_no_history_metadata() {
    let mut bytes = [0; 16];
    let n = api::pack_versioned::<u16, _, 1, 0>(&513u16, 0, &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<u16, u16, 1, 0>(&bytes[..n]).unwrap(),
        (513, n)
    );
    assert!(matches!(
        api::deserialize_versioned::<u16, u16, 1, 0>(&[1, 2], 1),
        Err(VersionError::UndeclaredCompatibility { .. })
    ));
}

#[test]
fn builtin_container_version_zero_dispatch_remains_available() {
    let mut bytes = [0; 128];
    let tuple = (0x12u8, 0x3456u16);
    let n = api::pack_versioned::<(u8, u16), _, 1, 0>(&tuple, 0, &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<(u8, u16), (u8, u16), 1, 0>(&bytes[..n]).unwrap(),
        (tuple, n)
    );
    let option = Some(513u16);
    let n = api::pack_versioned::<Option<u16>, _, 1, 0>(&option, 0, &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<Option<u16>, Option<u16>, 1, 0>(&bytes[..n]).unwrap(),
        (option, n)
    );
    let values = [1u8, 2, 3];
    let n = api::pack_versioned::<alkahest_core::Array<u8, 3>, _, 1, 0>(&values, 0, &mut bytes)
        .unwrap();
    assert_eq!(
        api::unpack_versioned::<alkahest_core::Array<u8, 3>, [u8; 3], 1, 0>(&bytes[..n]).unwrap(),
        (values, n)
    );
}

#[test]
#[cfg(feature = "alloc")]
fn owned_unsized_builtin_version_zero_dispatch_remains_available() {
    let mut bytes = [0; 128];
    let text = String::from("history");
    let n = api::pack_versioned::<alkahest_core::Str, _, 1, 0>(&text, 0, &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<alkahest_core::Str, String, 1, 0>(&bytes[..n]).unwrap(),
        (text, n)
    );
    let values = vec![1u16, 2, 3];
    let n =
        api::pack_versioned::<alkahest_core::List<u16>, _, 1, 0>(&values, 0, &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<alkahest_core::List<u16>, Vec<u16>, 1, 0>(&bytes[..n]).unwrap(),
        (values, n)
    );
}
