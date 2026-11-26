#[path = "support/versioned.rs"]
mod support;
use alkahest_core::{VersionError, manual_size as api};
use support::{Value, Word};

fn width<const W: usize>() {
    let mut bytes = [0; 128];
    let old = api::pack_backward_compatible::<Word, _, W, 0>(&Value(42), &mut bytes).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()), 0);
    assert_eq!(
        api::unpack_versioned::<Word, Value, W, 1>(&bytes[..old]).unwrap(),
        (Value(42), old)
    );
    assert_eq!(
        api::unpack_backward_compatible::<Word, Value, W, 1>(&bytes[..old]).unwrap(),
        (Value(42), old)
    );
    assert!(api::unpack_forward_compatible::<Word, Value, W, 1>(&bytes[..old]).is_err());
    let future = api::pack_forward_compatible::<Word, _, W, 2>(&Value(513), &mut bytes).unwrap();
    assert_eq!(
        api::unpack_versioned::<Word, Value, W, 1>(&bytes[..future]).unwrap(),
        (Value(513), future)
    );
    assert_eq!(
        api::unpack_forward_compatible::<Word, Value, W, 1>(&bytes[..future]).unwrap(),
        (Value(513), future)
    );
    assert!(api::unpack_backward_compatible::<Word, Value, W, 1>(&bytes[..future]).is_err());
}
#[test]
fn packet_version_selects_same_dispatch_as_side_channel_at_all_widths() {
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
fn both_compatibility_packet_names_use_identical_ordinary_payload() {
    let value = (0x12u8, 0x3456u16);
    let mut forward = [0; 32];
    let mut backward = [0; 32];
    let f = api::pack_forward_compatible::<(u8, u16), _, 1, 0>(&value, &mut forward).unwrap();
    let b = api::pack_backward_compatible::<(u8, u16), _, 1, 0>(&value, &mut backward).unwrap();
    assert_eq!(&forward[..f], &backward[..b]);
    assert_eq!(&forward[5..f], &[0x12, 0x56, 0x34]);
    assert_eq!(
        api::unpack_forward_compatible::<(u8, u16), (u8, u16), 1, 0>(&forward[..f]).unwrap(),
        (value, f)
    );
}
#[test]
fn concatenated_future_packets_consume_full_framed_payload() {
    let mut bytes = [0; 128];
    let first = api::pack_versioned::<Word, _, 1, 2>(&Value(513), 2, &mut bytes).unwrap();
    let second = api::pack_versioned::<Word, _, 1, 0>(&Value(42), 0, &mut bytes[first..]).unwrap();
    let (a, n) = api::unpack_versioned::<Word, Value, 1, 1>(&bytes[..first + second]).unwrap();
    assert_eq!((a, n), (Value(513), first));
    assert_eq!(
        api::unpack_versioned::<Word, Value, 1, 1>(&bytes[n..first + second]).unwrap(),
        (Value(42), second)
    );
}
#[test]
fn malformed_frames_rejected_without_mutation() {
    let mut place = Value(777);
    assert!(matches!(
        api::unpack_in_place_versioned::<Word, _, 1, 1>(&mut place, &[0, 0, 0, 0]),
        Err(VersionError::Truncated { .. })
    ));
    assert_eq!(place, Value(777));
    assert!(matches!(
        api::unpack_versioned::<Word, Value, 1, 1>(&[0, 0, 0, 0, 2, 42]),
        Err(VersionError::Truncated { .. })
    ));
    let oversized = [0xFFu8; 20];
    assert!(matches!(
        api::unpack_versioned::<Word, Value, 16, 1>(&oversized),
        Err(VersionError::LengthOverflow)
    ));
}
#[test]
fn future_horizon_is_checked_before_decoding() {
    let mut bytes = [0; 16];
    let n = api::pack_versioned::<Word, _, 1, 2>(&Value(513), 2, &mut bytes).unwrap();
    bytes[..4].copy_from_slice(&4u32.to_le_bytes());
    assert!(matches!(
        api::unpack_versioned::<Word, Value, 1, 1>(&bytes[..n]),
        Err(VersionError::UndeclaredCompatibility { .. })
    ));
    bytes[..4].copy_from_slice(&3u32.to_le_bytes());
    assert_eq!(
        api::unpack_versioned::<Word, Value, 1, 1>(&bytes[..n]).unwrap(),
        (Value(513), n)
    );
}
