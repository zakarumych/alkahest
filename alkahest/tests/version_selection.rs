#![cfg(feature = "proc")]

use alkahest::{Deserialize, Formula, Indirect, Serialize, Str, VersionedFormula, manual_size};

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 1, forward_compatible(0..=4), backward_compatible(0..=1))]
struct Message {
    text: Indirect<Str>,
    #[alkahest(added in 1)]
    count: u16,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[alkahest(Message, versions = 0..=1)]
struct Data {
    text: String,
    #[alkahest(default = 77)]
    count: u16,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(Message)]
struct OldData {
    text: String,
}

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 2)]
struct Future {
    text: Indirect<Str>,
    count: u16,
    extra: u8,
}

#[derive(Serialize)]
#[alkahest(Future, version = 2)]
struct FutureData {
    text: String,
    count: u16,
    extra: u8,
}

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 1, forward_compatible(0..=2))]
struct Generic<T> {
    value: T,
    #[alkahest(added in 1)]
    tail: u16,
}

fn exercise<const W: usize>() {
    let mut bytes = [0; 256];
    let old = OldData { text: "old".into() };
    let old_len =
        manual_size::serialize_versioned::<Message, _, W, 0>(&old, 0, &mut bytes).unwrap();
    let expected_old = Data {
        text: "old".into(),
        count: 77,
    };
    assert_eq!(
        manual_size::deserialize_versioned::<Message, Data, W, 1>(&bytes[..old_len], 0).unwrap(),
        expected_old
    );

    let current = Data {
        text: "current".into(),
        count: 0x1234,
    };
    let len = manual_size::pack_versioned::<Message, _, W, 1>(&current, 1, &mut bytes).unwrap();
    let ordinary = bytes[..len].to_vec();
    let old_read =
        manual_size::unpack_forward_compatible::<Message, OldData, W, 0>(&bytes[..len]).unwrap();
    assert_eq!(
        old_read,
        (
            OldData {
                text: "current".into()
            },
            len
        )
    );
    assert_eq!(
        manual_size::unpack_versioned::<Message, Data, W, 1>(&bytes[..len]).unwrap(),
        (current, len)
    );
    let compatible_len = manual_size::pack_forward_compatible::<Message, _, W, 1>(
        &Data {
            text: "current".into(),
            count: 0x1234,
        },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(&bytes[..compatible_len], ordinary);
    let compatible_len = manual_size::pack_backward_compatible::<Message, _, W, 1>(
        &Data {
            text: "current".into(),
            count: 0x1234,
        },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(&bytes[..compatible_len], ordinary);

    let future = FutureData {
        text: "future".into(),
        count: 42,
        extra: 9,
    };
    let len = manual_size::pack_versioned::<Future, _, W, 2>(&future, 2, &mut bytes).unwrap();
    bytes[len..len + 3].copy_from_slice(&[11, 12, 13]);
    assert_eq!(
        manual_size::unpack_versioned::<Message, Data, W, 1>(&bytes[..len + 3]).unwrap(),
        (
            Data {
                text: "future".into(),
                count: 42
            },
            len
        )
    );
    let payload = &bytes[4 + W..len];
    assert_eq!(
        manual_size::deserialize_versioned::<Message, Data, W, 1>(payload, 2).unwrap(),
        Data {
            text: "future".into(),
            count: 42
        }
    );
    let mut destination = Data {
        text: "untouched".into(),
        count: 99,
    };
    assert!(
        manual_size::deserialize_in_place_versioned::<Message, Data, W, 1>(
            &mut destination,
            &[],
            5
        )
        .is_err()
    );
    assert_eq!(
        destination,
        Data {
            text: "untouched".into(),
            count: 99
        }
    );
    assert!(manual_size::deserialize_versioned::<Message, Data, W, 1>(&[], 5).is_err());
}

#[test]
fn compiled_selection_dispatches_exact_history_and_latest_future_for_every_width() {
    exercise::<1>();
    exercise::<2>();
    exercise::<3>();
    exercise::<4>();
    exercise::<5>();
    exercise::<6>();
    exercise::<7>();
    exercise::<8>();
    exercise::<9>();
    exercise::<10>();
    exercise::<11>();
    exercise::<12>();
    exercise::<13>();
    exercise::<14>();
    exercise::<15>();
    exercise::<16>();
}

#[test]
fn ranges_compile_into_pairwise_acceptance_without_tables() {
    assert_eq!(
        <Message as VersionedFormula<1>>::compatible_version(0),
        Some(0)
    );
    assert_eq!(
        <Message as VersionedFormula<1>>::compatible_version(1),
        Some(1)
    );
    assert_eq!(
        <Message as VersionedFormula<1>>::compatible_version(4),
        Some(1)
    );
    assert_eq!(
        <Message as VersionedFormula<1>>::compatible_version(5),
        None
    );
    assert_eq!(
        <Generic<u8> as VersionedFormula<0>>::compatible_version(2),
        Some(0)
    );
}
