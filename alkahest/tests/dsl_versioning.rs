#![cfg(feature = "proc")]
#![allow(dead_code)]

use alkahest::{Deserialize, Formula, Serialize, SizeBound, small};

#[alkahest::alkahest(path = "$/tests/dsl_history.alk")]
mod generated;

fn round_trip<F, T, const V: u32>(value: &T) -> Vec<u8>
where
    F: Formula<V>,
    T: Serialize<F, V> + for<'de> Deserialize<'de, F, V> + PartialEq + std::fmt::Debug,
{
    let size = small::serialized_size_at_version::<F, _, V>(value);
    let mut bytes = vec![0; size];
    assert_eq!(
        small::serialize_at_version::<F, _, V>(value, &mut bytes),
        Ok(size)
    );
    let mut decoded = small::deserialize_at_version::<F, T, V>(&bytes).unwrap();
    assert_eq!(&decoded, value);
    small::deserialize_in_place_at_version::<F, _, V>(&mut decoded, &bytes).unwrap();
    assert_eq!(&decoded, value);
    bytes
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Pair)]
struct PairV0(u32);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Pair, version = 1)]
struct PairV1(u32, String);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Pair, version = 2)]
struct PairV2(u32, String);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Pair, version = 5)]
struct PairV5(u32);

#[test]
fn exact_pair_example_selects_requested_histories() {
    assert_eq!(
        round_trip::<generated::Pair, _, 0>(&PairV0(0x04030201)),
        [1, 2, 3, 4]
    );
    assert_eq!(
        round_trip::<generated::Pair, _, 1>(&PairV1(1, "abc".into())),
        [b'a', b'b', b'c', 3, 1, 0, 0, 0]
    );
    round_trip::<generated::Pair, _, 2>(&PairV2(2, "history".into()));
    assert_eq!(
        round_trip::<generated::Pair, _, 5>(&PairV5(0x04030201)),
        [1, 2, 3, 4]
    );
    assert_eq!(
        alkahest::stack_size_versioned::<generated::Pair, 1, 3>(),
        SizeBound::Exact(4)
    );
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Child, version = 1)]
struct ChildV1 {
    a: u8,
    b: u16,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Child, version = 2)]
struct ChildV2 {
    a: u8,
    b: u16,
    c: u8,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Mapped, version = 5)]
struct MappedV5(ChildV1, u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Mapped, version = 7)]
struct MappedV7(ChildV2, u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Mapped, version = 9)]
struct MappedV9(u8);

#[derive(Formula)]
#[alkahest(version(9))]
struct RustMapped(
    #[alkahest(versions(1 in 5,2 in 7,! in 9))] generated::Child,
    u8,
);

#[test]
fn wrapped_mappings_match_rust_annotations_and_actual_child_codecs() {
    assert_eq!(
        round_trip::<generated::Mapped, _, 5>(&MappedV5(ChildV1 { a: 1, b: 0x0302 }, 4)),
        [1, 2, 3, 4]
    );
    assert_eq!(
        round_trip::<generated::Mapped, _, 7>(&MappedV7(
            ChildV2 {
                a: 1,
                b: 0x0302,
                c: 4
            },
            5
        )),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(round_trip::<generated::Mapped, _, 9>(&MappedV9(6)), [6]);
    assert_eq!(
        alkahest::stack_size_versioned::<generated::Mapped, 1, 5>(),
        alkahest::stack_size_versioned::<RustMapped, 1, 5>()
    );
    assert_eq!(
        alkahest::stack_size_versioned::<generated::Mapped, 1, 9>(),
        alkahest::stack_size_versioned::<RustMapped, 1, 9>()
    );
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Repeated, version = 1)]
struct RepeatedV1 {
    obsolete: u16,
    value: u8,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Repeated, version = 3)]
struct RepeatedV3 {
    value: u8,
}
#[test]
fn repeated_prefixes_combine_item_range_and_field_timeline() {
    assert_eq!(
        round_trip::<generated::Repeated, _, 1>(&RepeatedV1 {
            obsolete: 0x0201,
            value: 3
        }),
        [1, 2, 3]
    );
    assert_eq!(
        round_trip::<generated::Repeated, _, 3>(&RepeatedV3 { value: 4 }),
        [4]
    );
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Event)]
enum EventV0 {
    Existing,
    Tuple(u8, u32, u8),
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Event, version = 2)]
enum EventV2 {
    Existing,
    Added {},
    Tuple(u8, u8),
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Event, version = 3)]
enum EventV3 {
    Existing,
    Added { value: u16 },
    Tuple(u8, u8),
}

#[test]
fn variant_introductions_and_payload_histories_reuse_rust_codecs() {
    round_trip::<generated::Event, _, 0>(&EventV0::Tuple(1, 2, 3));
    round_trip::<generated::Event, _, 2>(&EventV2::Added {});
    round_trip::<generated::Event, _, 2>(&EventV2::Tuple(1, 3));
    round_trip::<generated::Event, _, 3>(&EventV3::Added { value: 42 });
}

#[derive(Formula)]
#[alkahest(versions=1..=1)]
struct OnlyOne(u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(OnlyOne, version = 1)]
struct OnlyOneData(u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Generic<OnlyOne>,version=2)]
struct GenericData(OnlyOneData, u8);
#[test]
fn generic_bounds_follow_child_versions_and_unit_markers_have_empty_wire_layout() {
    assert_eq!(
        round_trip::<generated::Generic<OnlyOne>, _, 2>(&GenericData(OnlyOneData(1), 2)),
        [1, 2]
    );
    assert_eq!(
        alkahest::stack_size_versioned::<generated::Marker<OnlyOne>, 1, 0>(),
        SizeBound::Exact(0)
    );
    assert_eq!(std::mem::size_of::<generated::Marker<OnlyOne>>(), 0);
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Legacy)]
struct LegacyData {
    value: u16,
    data: [u8; 2],
}
#[test]
fn unannotated_dsl_preserves_version_zero_and_indirection() {
    round_trip::<generated::Legacy, _, 0>(&LegacyData {
        value: 0x0201,
        data: [3, 4],
    });
}
