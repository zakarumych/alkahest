#![cfg(feature = "proc")]
#![allow(dead_code)]

use alkahest::{
    BackwardDeserialize, Deserialize, DeserializeError, Deserializer, ExactSize, Formula, Mixture,
    Serialize, Serializer, Sizes, small,
};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Mixture, Debug, PartialEq)]
struct NoDefault(u8);
static DEFAULT_CALLS: AtomicUsize = AtomicUsize::new(0);
fn make_no_default() -> NoDefault {
    DEFAULT_CALLS.fetch_add(1, Ordering::SeqCst);
    NoDefault(99)
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version(2),backward_compatible(0..=2))]
struct Record {
    head: u8,
    #[alkahest(added in 1,default=make_no_default())]
    custom: NoDefault,
    #[alkahest(added in 1)]
    optional: Option<String>,
    #[alkahest(added in 2)]
    text: String,
    tail: u16,
}
#[derive(Serialize)]
#[alkahest(Record)]
struct RecordV0 {
    head: u8,
    tail: u16,
}
#[derive(Serialize)]
#[alkahest(Record, version = 1)]
struct RecordV1 {
    head: u8,
    custom: NoDefault,
    optional: Option<String>,
    tail: u16,
}

#[test]
fn backward_packets_fill_only_missing_fields_and_leave_present_values_untouched() {
    DEFAULT_CALLS.store(0, Ordering::SeqCst);
    let mut bytes = [0xaa; 256];
    let old = RecordV0 {
        head: 1,
        tail: 0x0302,
    };
    let len = small::pack_backward_compatible::<Record, _, 0>(&old, &mut bytes).unwrap();
    assert_eq!(&bytes[..4], &0u32.to_le_bytes());
    let (decoded, consumed) =
        small::unpack_backward_compatible::<Record, Record, 2>(&bytes).unwrap();
    assert_eq!(consumed, len);
    assert_eq!(
        decoded,
        Record {
            head: 1,
            custom: NoDefault(99),
            optional: None,
            text: String::new(),
            tail: 0x0302
        }
    );
    assert_eq!(DEFAULT_CALLS.load(Ordering::SeqCst), 1);
    let old = RecordV1 {
        head: 4,
        custom: NoDefault(5),
        optional: Some("old text".into()),
        tail: 6,
    };
    let len = small::pack_backward_compatible::<Record, _, 1>(&old, &mut bytes).unwrap();
    let (decoded, _) =
        small::unpack_backward_compatible::<Record, Record, 2>(&bytes[..len]).unwrap();
    assert_eq!(
        decoded,
        Record {
            head: 4,
            custom: NoDefault(5),
            optional: Some("old text".into()),
            text: String::new(),
            tail: 6
        }
    );
    assert_eq!(DEFAULT_CALLS.load(Ordering::SeqCst), 1);
    let current = Record {
        head: 7,
        custom: NoDefault(8),
        optional: Some("present".into()),
        text: "new".into(),
        tail: 9,
    };
    let len = small::pack_backward_compatible::<Record, _, 2>(&current, &mut bytes).unwrap();
    let (decoded, _) =
        small::unpack_backward_compatible::<Record, Record, 2>(&bytes[..len]).unwrap();
    assert_eq!(decoded, current);
    assert_eq!(DEFAULT_CALLS.load(Ordering::SeqCst), 1);
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version=2,backward_compatible(0..=2))]
struct Tuple(
    u8,
    #[alkahest(added in 1)] String,
    #[alkahest(added in 2,default=(|| NoDefault(42))())] NoDefault,
    u16,
);
#[derive(Serialize)]
#[alkahest(Tuple)]
struct OldTuple(u8, u16);
#[test]
fn tuple_middle_additions_decode_with_original_source_ordinals() {
    let mut bytes = [0; 128];
    let len =
        small::pack_backward_compatible::<Tuple, _, 0>(&OldTuple(1, 0x0302), &mut bytes).unwrap();
    let (value, _) = small::unpack_backward_compatible::<Tuple, Tuple, 2>(&bytes[..len]).unwrap();
    assert_eq!(value, Tuple(1, String::new(), NoDefault(42), 0x0302));
    assert!(matches!(
        <Tuple as BackwardDeserialize<'_, Tuple, 2>>::deserialize_backward::<0>(0, &bytes[5..len]),
        Err(alkahest::VersionError::UnsupportedSizeBytes(0))
    ));
    assert!(matches!(
        <Tuple as BackwardDeserialize<'_, Tuple, 2>>::deserialize_backward::<17>(0, &bytes[5..len]),
        Err(alkahest::VersionError::UnsupportedSizeBytes(17))
    ));
}

#[derive(Debug, PartialEq)]
struct NoLegacy(u8);
macro_rules! no_legacy_formula {
    ($v:literal) => {
        impl Formula<$v> for NoLegacy {
            type StackSize<const W: usize> = ExactSize<1>;
            type HeapSize<const W: usize> = ExactSize<0>;
            const INHABITED: bool = true;
        }
    };
}
no_legacy_formula!(0);
no_legacy_formula!(1);
impl Serialize<NoLegacy, 1> for NoLegacy {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u8, _>(&self.0)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(1))
    }
}
impl<'de> Deserialize<'de, NoLegacy, 1> for NoLegacy {
    fn deserialize<D: Deserializer<'de>>(mut d: D) -> Result<Self, DeserializeError> {
        d.read_value::<u8, u8>().map(Self)
    }
    fn deserialize_in_place<D: Deserializer<'de>>(&mut self, d: D) -> Result<(), DeserializeError> {
        *self = Self::deserialize(d)?;
        Ok(())
    }
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version=2,backward_compatible(0..=2))]
enum Event {
    Stable {
        head: u8,
        #[alkahest(added in 1,default=NoDefault(8))]
        extra: NoDefault,
    },
    Tuple(u8, #[alkahest(added in 2)] String),
    #[alkahest(added in 2)]
    New(#[alkahest(0 in 0,1 in 2)] NoLegacy),
}
#[derive(Serialize)]
#[alkahest(Event)]
enum OldEvent {
    Stable { head: u8 },
    Tuple(u8),
}
#[test]
fn historical_enum_variants_construct_current_payloads_without_defaulting_inactive_variants() {
    let mut bytes = [0; 128];
    for (old, expected) in [
        (
            OldEvent::Stable { head: 1 },
            Event::Stable {
                head: 1,
                extra: NoDefault(8),
            },
        ),
        (OldEvent::Tuple(2), Event::Tuple(2, String::new())),
    ] {
        let len = small::pack_backward_compatible::<Event, _, 0>(&old, &mut bytes).unwrap();
        assert_eq!(
            small::unpack_backward_compatible::<Event, Event, 2>(&bytes[..len])
                .unwrap()
                .0,
            expected
        );
    }
    let len = small::pack_backward_compatible::<Event, _, 2>(&Event::New(NoLegacy(7)), &mut bytes)
        .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<Event, Event, 2>(&bytes[..len])
            .unwrap()
            .0,
        Event::New(NoLegacy(7))
    );
}

#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version=2,backward_compatible(0..=2))]
struct Removed {
    head: u8,
    #[alkahest(removed in 1,default=NoDefault(17))]
    old: NoDefault,
    tail: u8,
}
#[derive(Serialize)]
#[alkahest(Removed, version = 2)]
struct RemovedData {
    head: u8,
    tail: u8,
}
#[test]
fn retained_removed_fields_default_when_absent_without_requiring_default_on_their_type() {
    let mut bytes = [0; 64];
    let len = small::pack_backward_compatible::<Removed, _, 2>(
        &RemovedData { head: 1, tail: 2 },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<Removed, Removed, 2>(&bytes[..len])
            .unwrap()
            .0,
        Removed {
            head: 1,
            old: NoDefault(17),
            tail: 2
        }
    );
}

#[alkahest::alkahest(path = "$/tests/compatibility_defaults.alk")]
mod generated;
#[derive(Debug, PartialEq)]
struct NoDefaultText(String);
impl Serialize<alkahest::Str> for NoDefaultText {
    fn serialize<S: Serializer>(&self, s: S) -> Result<(), S::Error> {
        <String as Serialize<alkahest::Str>>::serialize(&self.0, s)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        <String as Serialize<alkahest::Str>>::size_hint::<W>(&self.0)
    }
}
impl<'de> Deserialize<'de, alkahest::Str> for NoDefaultText {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, DeserializeError> {
        <String as Deserialize<'de, alkahest::Str>>::deserialize(d).map(Self)
    }
    fn deserialize_in_place<D: Deserializer<'de>>(&mut self, d: D) -> Result<(), DeserializeError> {
        *self = Self::deserialize(d)?;
        Ok(())
    }
}
static TEXT_DEFAULT_CALLS: AtomicUsize = AtomicUsize::new(0);
fn text_default() -> NoDefaultText {
    TEXT_DEFAULT_CALLS.fetch_add(1, Ordering::SeqCst);
    NoDefaultText("fallback".into())
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::ExternalRecord,versions=0..=1)]
struct ExternalData {
    head: u8,
    #[alkahest(default=text_default())]
    text: NoDefaultText,
}
#[derive(Serialize)]
#[alkahest(generated::ExternalRecord)]
struct ExternalOld {
    head: u8,
}
#[derive(Deserialize, Debug, PartialEq)]
#[alkahest(generated::ExternalEnum,versions=0..=2)]
enum ExternalEnumData {
    Stable { head: u8, added: u16 },
    New(NoLegacy),
}
#[derive(Serialize)]
#[alkahest(generated::ExternalEnum)]
enum ExternalEnumOld {
    Stable { head: u8 },
}
#[test]
fn external_data_defaults_object_fields_instead_of_formula_markers_and_inactive_variants_need_no_traits()
 {
    TEXT_DEFAULT_CALLS.store(0, Ordering::SeqCst);
    let mut bytes = [0; 256];
    let len = small::pack_backward_compatible::<generated::ExternalRecord, _, 0>(
        &ExternalOld { head: 1 },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<generated::ExternalRecord, ExternalData, 1>(
            &bytes[..len]
        )
        .unwrap()
        .0,
        ExternalData {
            head: 1,
            text: NoDefaultText("fallback".into())
        }
    );
    assert_eq!(TEXT_DEFAULT_CALLS.load(Ordering::SeqCst), 1);
    let current = ExternalData {
        head: 2,
        text: NoDefaultText("present".into()),
    };
    let len =
        small::pack_backward_compatible::<generated::ExternalRecord, _, 1>(&current, &mut bytes)
            .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<generated::ExternalRecord, ExternalData, 1>(
            &bytes[..len]
        )
        .unwrap()
        .0,
        current
    );
    assert_eq!(TEXT_DEFAULT_CALLS.load(Ordering::SeqCst), 1);
    let len = small::pack_backward_compatible::<generated::ExternalEnum, _, 0>(
        &ExternalEnumOld::Stable { head: 3 },
        &mut bytes,
    )
    .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<generated::ExternalEnum, ExternalEnumData, 2>(
            &bytes[..len]
        )
        .unwrap()
        .0,
        ExternalEnumData::Stable { head: 3, added: 0 }
    );
}

#[derive(Debug, PartialEq)]
struct ReadBothWriteCurrent(u8);
macro_rules! generic_child_formula {
    ($version:literal) => {
        impl Formula<$version> for ReadBothWriteCurrent {
            type StackSize<const W: usize> = ExactSize<1>;
            type HeapSize<const W: usize> = ExactSize<0>;
            const INHABITED: bool = true;
        }
        impl<'de> Deserialize<'de, ReadBothWriteCurrent, $version> for ReadBothWriteCurrent {
            fn deserialize<D: Deserializer<'de>>(mut d: D) -> Result<Self, DeserializeError> {
                d.read_value::<u8, u8>().map(Self)
            }
            fn deserialize_in_place<D: Deserializer<'de>>(
                &mut self,
                d: D,
            ) -> Result<(), DeserializeError> {
                *self = <Self as Deserialize<'de, Self, $version>>::deserialize(d)?;
                Ok(())
            }
        }
    };
}
generic_child_formula!(0);
generic_child_formula!(1);
impl Serialize<ReadBothWriteCurrent, 1> for ReadBothWriteCurrent {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u8, _>(&self.0)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(1))
    }
}
impl Serialize<ReadBothWriteCurrent, 0> for u8 {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u8, _>(self)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(1))
    }
}
#[derive(Mixture, Debug, PartialEq)]
#[alkahest(version=1,backward_compatible(0..=1))]
struct GenericReader<T>(#[alkahest(0 in 0,1 in 1)] T);
#[derive(Serialize)]
#[alkahest(GenericReader<ReadBothWriteCurrent>)]
struct GenericOld(u8);
#[test]
fn generic_history_needs_old_deserialization_but_not_old_serialization_or_default() {
    let mut bytes = [0; 64];
    let len = small::pack_backward_compatible::<GenericReader<ReadBothWriteCurrent>, _, 0>(
        &GenericOld(42),
        &mut bytes,
    )
    .unwrap();
    assert_eq!(
        small::unpack_backward_compatible::<
            GenericReader<ReadBothWriteCurrent>,
            GenericReader<ReadBothWriteCurrent>,
            1,
        >(&bytes[..len])
        .unwrap()
        .0,
        GenericReader(ReadBothWriteCurrent(42))
    );
}
