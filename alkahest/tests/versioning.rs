#![cfg(feature = "proc")]

use alkahest::{
    Deserialize, DeserializeError, Deserializer, ExactSize, Formula, Mixture, Serialize,
    Serializer, Sizes, VersionedFormula, small,
};

#[derive(Debug, PartialEq)]
struct Leaf(u16);

macro_rules! leaf_revision {
    ($version:literal, $wire:ty, $size:literal) => {
        impl Formula<$version> for Leaf {
            type StackSize<const N: usize> = ExactSize<$size>;
            type HeapSize<const N: usize> = ExactSize<0>;
            const INHABITED: bool = true;
        }
        impl Serialize<Leaf, $version> for Leaf {
            fn serialize<S: Serializer>(&self, mut serializer: S) -> Result<(), S::Error> {
                serializer.write_direct::<$wire, _>(&(self.0 as $wire))
            }
            fn size_hint<const N: usize>(&self) -> Option<Sizes> {
                Some(Sizes::with_stack($size))
            }
        }
        impl<'de> Deserialize<'de, Leaf, $version> for Leaf {
            fn deserialize<D: Deserializer<'de>>(
                mut deserializer: D,
            ) -> Result<Self, DeserializeError> {
                deserializer
                    .read_value::<$wire, $wire>()
                    .map(|value| Leaf(value as u16))
            }
            fn deserialize_in_place<D: Deserializer<'de>>(
                &mut self,
                deserializer: D,
            ) -> Result<(), DeserializeError> {
                *self = <Self as Deserialize<'de, Leaf, $version>>::deserialize(deserializer)?;
                Ok(())
            }
        }
    };
}
leaf_revision!(0, u8, 1);
leaf_revision!(1, u16, 2);

#[derive(Formula, Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(version = 7)]
struct Record {
    #[alkahest(1 in 0)]
    leaf: Leaf,
    tail: u8,
}

#[derive(Mixture, Debug, PartialEq)]
struct DefaultRecord {
    leaf: Leaf,
    tail: u8,
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version = 7)]
struct DefaultFields {
    leaf: Leaf,
    optional: Option<u8>,
    pair: (u8, bool),
    array: [u16; 2],
    values: Vec<u8>,
    text: String,
}

#[test]
fn nonzero_record_keeps_unannotated_children_at_zero() {
    let value = DefaultFields {
        leaf: Leaf(42),
        optional: Some(3),
        pair: (4, true),
        array: [5, 6],
        values: vec![7, 8],
        text: "fields".into(),
    };
    round_trip::<DefaultFields, _, 7>(&value);
}

#[alkahest::alkahest(Mixture, version = 4)]
#[derive(Debug, PartialEq)]
struct Tuple(#[alkahest(1 in 0)] Leaf, u8);

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version = 2)]
struct Unit;

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 9)]
enum EnumFormula {
    Unit,
    Tuple(#[alkahest(1 in 0)] Leaf),
    Record {
        #[alkahest(1 in 0)]
        leaf: Leaf,
        tail: u8,
    },
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EnumFormula, version = 9)]
enum EnumData {
    Unit,
    Tuple(Leaf),
    Record { leaf: Leaf, tail: u8 },
}

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 6)]
struct BorrowFormula {
    #[alkahest(1 in 0)]
    leaf: Leaf,
    text: alkahest::Str,
}

#[alkahest::alkahest(Serialize<BorrowFormula>, version = 6)]
#[alkahest::alkahest(Deserialize<'de, BorrowFormula>, version = 6)]
#[derive(Debug, PartialEq)]
struct Borrowed<'de> {
    leaf: Leaf,
    text: &'de str,
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version = 3)]
struct OnlyNonzero(u16);

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 8)]
struct GenericFormula<T> {
    #[alkahest(3 in 0)]
    value: T,
}

#[alkahest::alkahest(for<F: alkahest::Element<3>> Serialize<GenericFormula<F>>, version = 8 where T: Serialize<F::Formula, 3>)]
#[alkahest::alkahest(for<'de, F: alkahest::Element<3>> Deserialize<'de, GenericFormula<F>>, version = 8 where T: Deserialize<'de, F::Formula, 3>)]
#[derive(Debug, PartialEq)]
struct GenericData<T> {
    value: T,
}

fn round_trip<
    F: Formula<V>,
    T: Serialize<F, V> + for<'de> Deserialize<'de, F, V> + PartialEq + std::fmt::Debug,
    const V: u32,
>(
    value: &T,
) -> Vec<u8> {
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

#[test]
fn root_and_child_versions_drive_actual_bytes() {
    let record = Record {
        leaf: Leaf(0x34),
        tail: 0x56,
    };
    assert_eq!(round_trip::<Record, _, 7>(&record), [0x34, 0, 0x56]);
    assert_eq!(
        round_trip::<DefaultRecord, _, 0>(&DefaultRecord {
            leaf: Leaf(0x34),
            tail: 0x56
        }),
        [0x34, 0x56]
    );
}

#[test]
fn tuple_unit_and_enum_use_selected_revision() {
    assert_eq!(
        round_trip::<Tuple, _, 4>(&Tuple(Leaf(0x1234), 0x56)),
        [0x34, 0x12, 0x56]
    );
    assert!(round_trip::<Unit, _, 2>(&Unit).is_empty());
    for value in [
        EnumData::Unit,
        EnumData::Tuple(Leaf(0x1234)),
        EnumData::Record {
            leaf: Leaf(0x1234),
            tail: 0x56,
        },
    ] {
        round_trip::<EnumFormula, _, 9>(&value);
    }
}

#[test]
fn separate_borrowed_codecs_resolve_formula_field_versions() {
    let value = Borrowed {
        leaf: Leaf(0x1234),
        text: "versioned",
    };
    let mut bytes = vec![0; 32];
    let len = small::serialize_at_version::<BorrowFormula, _, 6>(&value, &mut bytes).unwrap();
    let decoded =
        small::deserialize_at_version::<BorrowFormula, Borrowed<'_>, 6>(&bytes[..len]).unwrap();
    assert_eq!(decoded, value);
    assert!(bytes[..len].as_ptr_range().contains(&decoded.text.as_ptr()));
}

#[test]
fn generic_formula_accepts_child_without_version_zero() {
    let value = GenericData {
        value: OnlyNonzero(0x1234),
    };
    assert_eq!(
        round_trip::<GenericFormula<OnlyNonzero>, _, 8>(&value),
        [0x34, 0x12]
    );
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version = 8)]
struct GenericMixture<T>(#[alkahest(3 in 0)] T);

#[test]
fn mixture_infers_nonzero_child_generic_bounds() {
    let value = GenericMixture(OnlyNonzero(0x1234));
    assert_eq!(
        round_trip::<GenericMixture<OnlyNonzero>, _, 8>(&value),
        [0x34, 0x12]
    );
}

#[derive(Serialize)]
#[alkahest(EnumFormula @Tuple, version = 9)]
struct VariantData(Leaf);

#[test]
fn separate_variant_serializer_resolves_child_revision() {
    let value = VariantData(Leaf(0x1234));
    let mut bytes = [0; 3];
    assert_eq!(
        small::serialize_at_version::<EnumFormula, _, 9>(&value, &mut bytes),
        Ok(3)
    );
    assert_eq!(
        small::deserialize_at_version::<EnumFormula, EnumData, 9>(&bytes).unwrap(),
        EnumData::Tuple(Leaf(0x1234))
    );
}

#[alkahest::alkahest(Serialize<Self>, version = 5)]
#[alkahest::alkahest(Deserialize<Self>, version = 5)]
#[alkahest::alkahest(Formula, version = 5)]
#[derive(Debug, PartialEq)]
struct StackedAttributes(#[alkahest(1 in 0)] Leaf);

#[test]
fn stacked_attribute_macros_preserve_formula_pins() {
    assert_eq!(
        round_trip::<StackedAttributes, _, 5>(&StackedAttributes(Leaf(0x1234))),
        [0x34, 0x12]
    );
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(CurrentEnum, version = 1)]
enum OldEnum {
    Value,
}

#[derive(Formula, Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(version = 3, backward_compatible(0..=3))]
enum CurrentEnum {
    Value,
    #[alkahest(added in 2)]
    Extra,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(CurrentEnum, version = 2)]
enum MiddleEnum {
    Value,
    Extra,
}

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(versions = 8..=12, backward_compatible(8..=12))]
struct RangeGeneric<T> {
    #[alkahest(3 in 0)]
    value: T,
}

#[test]
fn generated_version_selection_respects_ranges() {
    assert_eq!(
        <CurrentEnum as VersionedFormula<3>>::compatible_version(0),
        Some(0)
    );
    assert_eq!(
        <RangeGeneric<OnlyNonzero> as VersionedFormula<12>>::compatible_version(8),
        Some(8)
    );
    assert_eq!(
        <RangeGeneric<OnlyNonzero> as VersionedFormula<12>>::compatible_version(7),
        None
    );
}

#[test]
fn runtime_enum_compatibility_checks_read_and_write_direction() {
    let mut bytes = [0xaa; 16];
    let len =
        small::serialize_versioned::<CurrentEnum, _, 1>(&OldEnum::Value, 1, &mut bytes).unwrap();
    assert_eq!(
        small::deserialize_versioned::<CurrentEnum, CurrentEnum, 3>(&bytes[..len], 1).unwrap(),
        CurrentEnum::Value
    );

    let len =
        small::serialize_versioned::<CurrentEnum, _, 2>(&MiddleEnum::Value, 2, &mut bytes).unwrap();
    assert!(matches!(
        small::deserialize_versioned::<CurrentEnum, OldEnum, 1>(&bytes[..len], 2),
        Err(alkahest::VersionError::UndeclaredCompatibility { .. })
    ));
    bytes.fill(0xaa);
    assert!(matches!(
        small::serialize_versioned::<CurrentEnum, _, 3>(&CurrentEnum::Value, 1, &mut bytes),
        Err(alkahest::VersionError::RelabeledVersion { .. })
    ));
    assert_eq!(bytes, [0xaa; 16]);

    let len = small::serialize_versioned::<CurrentEnum, _, 3>(&CurrentEnum::Value, 3, &mut bytes)
        .unwrap();
    assert_eq!(
        small::deserialize_versioned::<CurrentEnum, CurrentEnum, 3>(&bytes[..len], 3).unwrap(),
        CurrentEnum::Value
    );
    assert!(matches!(
        small::serialize_versioned::<CurrentEnum, _, 3>(&CurrentEnum::Value, 1, &mut bytes),
        Err(alkahest::VersionError::RelabeledVersion { .. })
    ));
}

#[test]
fn packet_carries_selected_older_version_and_consumes_one_frame() {
    let mut bytes = [0xaa; 32];
    let len =
        small::pack_versioned::<CurrentEnum, _, 2>(&MiddleEnum::Value, 2, &mut bytes).unwrap();
    assert_eq!(len, 6);
    assert_eq!(&bytes[..len], &[2, 0, 0, 0, 1, 0]);
    let (value, consumed) = small::unpack_versioned::<CurrentEnum, CurrentEnum, 3>(&bytes).unwrap();
    assert_eq!(value, CurrentEnum::Value);
    assert_eq!(consumed, len);
    assert_eq!(bytes[len], 0xaa);
    assert!(matches!(
        small::unpack_versioned::<CurrentEnum, CurrentEnum, 3>(&bytes[..3]),
        Err(alkahest::VersionError::Truncated { .. })
    ));
    bytes[..4].copy_from_slice(&99u32.to_le_bytes());
    assert!(matches!(
        small::unpack_versioned::<CurrentEnum, CurrentEnum, 3>(&bytes),
        Err(alkahest::VersionError::UndeclaredCompatibility { .. })
    ));
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(RangeGeneric<OnlyNonzero>, versions = 8..=12)]
struct RangeData {
    value: OnlyNonzero,
}

#[derive(Serialize)]
#[alkahest(RangeGeneric<OnlyNonzero>, version = 8)]
struct RangeDataV8 {
    value: OnlyNonzero,
}

#[test]
fn runtime_root_lookup_preserves_pinned_nested_revision() {
    let value = RangeData {
        value: OnlyNonzero(0x1234),
    };
    let mut bytes = [0; 16];
    let len = small::pack_versioned::<RangeGeneric<OnlyNonzero>, _, 8>(
        &RangeDataV8 {
            value: OnlyNonzero(0x1234),
        },
        8,
        &mut bytes,
    )
    .unwrap();
    assert_eq!(&bytes[..len], &[8, 0, 0, 0, 2, 0x34, 0x12]);
    let (decoded, consumed) =
        small::unpack_versioned::<RangeGeneric<OnlyNonzero>, RangeData, 12>(&bytes[..len]).unwrap();
    assert_eq!(decoded, value);
    assert_eq!(consumed, len);
}

#[test]
fn runtime_unknown_version_rejects_before_touching_output() {
    let mut bytes = [0xaa; 16];
    assert!(matches!(
        small::serialize_versioned::<CurrentEnum, _, 3>(&CurrentEnum::Value, 99, &mut bytes),
        Err(alkahest::VersionError::RelabeledVersion { .. })
    ));
    assert_eq!(bytes, [0xaa; 16]);
    assert!(matches!(
        small::pack_versioned::<CurrentEnum, _, 3>(&CurrentEnum::Value, 99, &mut bytes),
        Err(alkahest::VersionError::RelabeledVersion { .. })
    ));
    assert_eq!(bytes, [0xaa; 16]);
}

#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(versions = 4..=6, backward_compatible(4..=6))]
struct BorrowPacketFormula {
    text: alkahest::Indirect<alkahest::Str>,
    #[alkahest(1 in 0)]
    leaf: Leaf,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(BorrowPacketFormula, versions = 4..=6)]
struct BorrowPacket<'de> {
    text: &'de str,
    leaf: Leaf,
}

#[derive(Serialize)]
#[alkahest(BorrowPacketFormula, version = 4)]
struct BorrowPacketV4<'a> {
    text: &'a str,
    leaf: Leaf,
}

#[test]
fn versioned_packet_keeps_borrowed_indirect_addresses_payload_relative() {
    fn check<const WIDTH: usize>() {
        let value = BorrowPacket {
            text: "borrowed",
            leaf: Leaf(0x1234),
        };
        let mut bytes = [0xaa; 128];
        let len = alkahest::manual_size::pack_versioned::<BorrowPacketFormula, _, WIDTH, 4>(
            &BorrowPacketV4 {
                text: value.text,
                leaf: Leaf(0x1234),
            },
            4,
            &mut bytes,
        )
        .unwrap();
        assert_eq!(&bytes[..4], &4u32.to_le_bytes());
        let (decoded, consumed) = alkahest::manual_size::unpack_versioned::<
            BorrowPacketFormula,
            BorrowPacket<'_>,
            WIDTH,
            6,
        >(&bytes)
        .unwrap();
        assert_eq!(decoded, value);
        assert_eq!(consumed, len);
        assert!(
            bytes[4 + WIDTH..len]
                .as_ptr_range()
                .contains(&decoded.text.as_ptr())
        );
        assert_eq!(bytes[len], 0xaa);
    }
    check::<1>();
    check::<2>();
    check::<4>();
    check::<8>();
    check::<16>();
}

#[allow(dead_code)]
#[derive(Formula, Serialize)]
#[alkahest(version = 3)]
struct NamedHistory {
    first: u8,
    #[alkahest(removed in 2)]
    obsolete: u32,
    #[alkahest(0 in 0)]
    #[alkahest(1 in 2)]
    leaf: Leaf,
    #[alkahest(added in 1)]
    added: u16,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(NamedHistory, version = 0)]
struct NamedV0 {
    first: u8,
    obsolete: u32,
    leaf: Leaf,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(NamedHistory, version = 1)]
struct NamedV1 {
    first: u8,
    obsolete: u32,
    leaf: Leaf,
    added: u16,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(NamedHistory, version = 2)]
struct NamedV2 {
    first: u8,
    leaf: Leaf,
    added: u16,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(NamedHistory, version = 3)]
struct NamedV3 {
    first: u8,
    leaf: Leaf,
    added: u16,
}

#[test]
fn named_history_maps_additions_removals_and_split_child_annotations() {
    assert_eq!(
        round_trip::<NamedHistory, _, 0>(&NamedV0 {
            first: 1,
            obsolete: 0x05040302,
            leaf: Leaf(6)
        }),
        [1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        round_trip::<NamedHistory, _, 1>(&NamedV1 {
            first: 1,
            obsolete: 0x05040302,
            leaf: Leaf(6),
            added: 0x0807
        }),
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(
        round_trip::<NamedHistory, _, 2>(&NamedV2 {
            first: 1,
            leaf: Leaf(0x0302),
            added: 0x0504
        }),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(
        round_trip::<NamedHistory, _, 3>(&NamedV3 {
            first: 1,
            leaf: Leaf(0x0302),
            added: 0x0504
        }),
        [1, 2, 3, 4, 5]
    );
}

#[allow(dead_code)]
#[derive(Formula, Serialize)]
#[alkahest(version = 3)]
struct TupleHistory(u8, #[alkahest(added in 1)] u16, #[alkahest(! in 2)] u32, u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(TupleHistory)]
struct TupleV0(u8, u32, u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(TupleHistory, version = 1)]
struct TupleV1(u8, u16, u32, u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(TupleHistory, version = 2)]
struct TupleV2(u8, u16, u8);

#[test]
fn tuple_history_uses_dense_wire_positions_after_middle_omissions() {
    assert_eq!(
        round_trip::<TupleHistory, _, 0>(&TupleV0(1, 0x05040302, 6)),
        [1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        round_trip::<TupleHistory, _, 1>(&TupleV1(1, 0x0302, 0x07060504, 8)),
        [1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(
        round_trip::<TupleHistory, _, 2>(&TupleV2(1, 0x0302, 4)),
        [1, 2, 3, 4]
    );
}

#[allow(dead_code)]
#[derive(Formula, Serialize)]
#[alkahest(version = 3)]
enum EnumHistory {
    Unit,
    #[alkahest(added in 2)]
    Introduced {
        #[alkahest(added in 3)]
        value: u16,
    },
    Tuple(u8, #[alkahest(removed in 2)] u32, u8),
    Record {
        first: u8,
        #[alkahest(added in 1)]
        second: u16,
    },
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EnumHistory)]
enum EnumV0 {
    Unit,
    Tuple(u8, u32, u8),
    Record { first: u8 },
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EnumHistory, version = 1)]
enum EnumV1 {
    Unit,
    Tuple(u8, u32, u8),
    Record { first: u8, second: u16 },
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EnumHistory, version = 2)]
enum EnumV2 {
    Unit,
    Introduced {},
    Tuple(u8, u8),
    Record { first: u8, second: u16 },
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EnumHistory, version = 3)]
enum EnumV3 {
    Unit,
    Introduced { value: u16 },
    Tuple(u8, u8),
    Record { first: u8, second: u16 },
}

#[test]
fn enum_history_filters_variants_and_payloads_before_assigning_tags() {
    for value in [
        EnumV0::Unit,
        EnumV0::Tuple(1, 2, 3),
        EnumV0::Record { first: 4 },
    ] {
        round_trip::<EnumHistory, _, 0>(&value);
    }
    for value in [
        EnumV1::Unit,
        EnumV1::Tuple(1, 2, 3),
        EnumV1::Record {
            first: 4,
            second: 5,
        },
    ] {
        round_trip::<EnumHistory, _, 1>(&value);
    }
    for value in [
        EnumV2::Unit,
        EnumV2::Introduced {},
        EnumV2::Tuple(1, 3),
        EnumV2::Record {
            first: 4,
            second: 5,
        },
    ] {
        round_trip::<EnumHistory, _, 2>(&value);
    }
    for value in [
        EnumV3::Unit,
        EnumV3::Introduced { value: 8 },
        EnumV3::Tuple(1, 3),
        EnumV3::Record {
            first: 4,
            second: 5,
        },
    ] {
        round_trip::<EnumHistory, _, 3>(&value);
    }
}

#[allow(dead_code)]
#[derive(Formula, Serialize)]
#[alkahest(version = 2)]
struct SerializeRetained {
    first: u8,
    #[alkahest(removed in 1)]
    unused: u32,
    last: u8,
}
#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 2)]
struct EmptyAfterRemoval(#[alkahest(removed in 1)] u8);
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(EmptyAfterRemoval, version = 2)]
struct EmptyData;
#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(version = 3)]
#[alkahest(versions = 2..)]
struct SplitRange(u8);
#[allow(dead_code)]
#[derive(Formula)]
#[alkahest(versions = 2..=3)]
struct CombinedRange(u8);

#[test]
fn retained_tombstones_serialize_and_ranges_implement_exact_histories() {
    let mut bytes = [0; 2];
    assert_eq!(
        small::serialize_at_version::<SerializeRetained, _, 2>(
            &SerializeRetained {
                first: 1,
                unused: 100,
                last: 2
            },
            &mut bytes
        ),
        Ok(2)
    );
    assert_eq!(bytes, [1, 2]);
    assert!(round_trip::<EmptyAfterRemoval, _, 2>(&EmptyData).is_empty());
    assert_eq!(
        alkahest::stack_size_versioned::<EmptyAfterRemoval, 1, 0>(),
        alkahest::SizeBound::Exact(1)
    );
    assert_eq!(
        alkahest::stack_size_versioned::<EmptyAfterRemoval, 1, 1>(),
        alkahest::SizeBound::Exact(0)
    );
    fn histories<F: Formula<2> + Formula<3>>() {}
    histories::<SplitRange>();
    histories::<CombinedRange>();
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version = 1)]
struct EvolvingGeneric<T>(#[alkahest(0 in 0, 1 in 1)] T);

#[test]
fn generic_current_codecs_prove_bounds_for_every_advertised_child_revision() {
    let value = EvolvingGeneric(Leaf(0x1234));
    assert_eq!(
        round_trip::<EvolvingGeneric<Leaf>, _, 1>(&value),
        [0x34, 0x12]
    );
}

#[allow(dead_code)]
#[derive(Formula, Deserialize, Debug, PartialEq)]
enum FutureVariant {
    Active,
    #[alkahest(added in 1)]
    Future,
}

#[test]
fn self_deserializer_ignores_variants_absent_at_selected_revision() {
    assert_eq!(
        small::deserialize::<FutureVariant, FutureVariant>(&[0]).unwrap(),
        FutureVariant::Active
    );
    assert!(matches!(
        small::deserialize::<FutureVariant, FutureVariant>(&[1]),
        Err(alkahest::DeserializeError::TooLarge(1))
    ));
}

#[alkahest::alkahest(Formula, version = 3)]
#[alkahest::alkahest(Serialize<Self>, version = 3)]
#[alkahest(versions = 2..)]
#[allow(dead_code)]
struct FormulaOuterSerializer {
    first: u8,
    #[alkahest(removed in 2)]
    obsolete: u16,
    last: u8,
}

#[alkahest::alkahest(Formula, version = 3)]
#[alkahest::alkahest(Serialize<Self>, version = 3)]
#[alkahest::alkahest(Deserialize<Self>, version = 3)]
#[alkahest(versions = 2..)]
#[derive(Debug, PartialEq)]
struct FormulaOuterCodecs(#[alkahest(0 in 0, 1 in 2)] Leaf);

#[alkahest::alkahest(Serialize<Self>, version = 3)]
#[alkahest::alkahest(Deserialize<Self>, version = 3)]
#[alkahest::alkahest(Formula, version = 3)]
#[alkahest(versions = 2..)]
#[derive(Debug, PartialEq)]
struct CodecsOuterFormula(#[alkahest(0 in 0, 1 in 2)] Leaf);

#[alkahest::alkahest(Formula, version = 3)]
#[alkahest::alkahest(Serialize<Self>, version = 3)]
#[alkahest::alkahest(Deserialize<Self>, version = 3)]
#[alkahest(versions = 1..)]
#[derive(Debug, PartialEq)]
enum FormulaOuterEnum {
    Existing,
    #[alkahest(added in 2)]
    Introduced(#[alkahest(added in 3)] u8),
}

#[test]
fn stacked_attribute_orders_preserve_timelines_and_shared_ranges() {
    assert_eq!(
        round_trip::<FormulaOuterCodecs, _, 3>(&FormulaOuterCodecs(Leaf(0x1234))),
        [0x34, 0x12]
    );
    assert_eq!(
        round_trip::<CodecsOuterFormula, _, 3>(&CodecsOuterFormula(Leaf(0x1234))),
        [0x34, 0x12]
    );
    let mut bytes = [0; 2];
    assert_eq!(
        small::serialize_at_version::<FormulaOuterSerializer, _, 3>(
            &FormulaOuterSerializer {
                first: 1,
                obsolete: 100,
                last: 2
            },
            &mut bytes
        ),
        Ok(2)
    );
    assert_eq!(bytes, [1, 2]);
    round_trip::<FormulaOuterEnum, _, 3>(&FormulaOuterEnum::Introduced(42));
}

#[test]
fn self_serializers_omit_retained_fields_in_records_tuples_and_variants() {
    let mut bytes = [0; 32];
    let len = small::serialize_at_version::<NamedHistory, _, 3>(
        &NamedHistory {
            first: 1,
            obsolete: 999,
            leaf: Leaf(0x0302),
            added: 0x0504,
        },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(&bytes[..len], [1, 2, 3, 4, 5]);
    let len = small::serialize_at_version::<TupleHistory, _, 3>(
        &TupleHistory(1, 0x0302, 999, 4),
        &mut bytes,
    )
    .unwrap();
    assert_eq!(&bytes[..len], [1, 2, 3, 4]);
    let len = small::serialize_at_version::<EnumHistory, _, 3>(
        &EnumHistory::Tuple(1, 999, 3),
        &mut bytes,
    )
    .unwrap();
    assert_eq!(
        small::deserialize_at_version::<EnumHistory, EnumV3, 3>(&bytes[..len]).unwrap(),
        EnumV3::Tuple(1, 3)
    );
}
