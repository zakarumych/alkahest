#![cfg(feature = "proc")]

use alkahest::{Deserialize, Serialize, SizeBound, small, stack_size};

#[alkahest::alkahest(path = "$/tests/dsl.alk")]
mod generated;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[alkahest(generated::Record)]
struct Record {
    value: u16,
    data: [u8; 2],
}

#[test]
fn record_with_indirect_array_round_trips() {
    let value = Record {
        value: 0x0201,
        data: [3, 4],
    };
    let size = small::serialized_size::<generated::Record, _>(&value);
    let mut bytes = vec![0; size];
    assert_eq!(
        small::serialize::<generated::Record, _>(&value, &mut bytes),
        Ok(size)
    );
    let mut decoded = small::deserialize::<generated::Record, Record>(&bytes).unwrap();
    assert_eq!(decoded, value);
    decoded.data = [0; 2];
    small::deserialize_in_place::<generated::Record, _>(&mut decoded, &bytes).unwrap();
    assert_eq!(decoded, value);
}

#[test]
fn generic_unit_formula_has_empty_layout() {
    assert_eq!(
        stack_size::<generated::Marker<u8>, 1>(),
        SizeBound::Exact(0)
    );
    assert_eq!(std::mem::size_of::<generated::Marker<u8>>(), 0);
}
