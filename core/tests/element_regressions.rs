use alkahest_core::{
    Indirect, Lazy, List, MakeIter, SizeBound,
    manual_size::{deserialize, deserialize_in_place, serialize},
    stack_size,
};

#[test]
fn vector_in_place_reuses_sufficient_capacity() {
    let mut place = vec![0u32; 4];
    let capacity = place.capacity();
    let pointer = place.as_ptr();
    let mut bytes = [0u8; 32];

    for values in [
        &[1u32, 2, 3, 4][..],
        &[5, 6][..],
        &[][..],
        &[7, 8, 9, 10][..],
    ] {
        let len = serialize::<List<u32>, _, 1>(&values, &mut bytes).expect("serialize list");
        deserialize_in_place::<List<u32>, _, 1>(&mut place, &bytes[..len]).expect("update list");
        assert_eq!(place, values);
        assert_eq!(place.capacity(), capacity);
        assert_eq!(place.as_ptr(), pointer);
    }
}

#[test]
fn indirect_value_supports_root_formula_and_indirect_element() {
    let mut bytes = [0u8; 16];

    let len = serialize::<(Indirect<u32>,), _, 1>(&(Indirect(0x12345678u32),), &mut bytes)
        .expect("serialize wrapped field");
    let decoded = deserialize::<(Indirect<u32>,), (Indirect<u32>,), 1>(&bytes[..len])
        .expect("deserialize wrapped field");
    assert_eq!(decoded.0.0, 0x12345678);
    let mut place = (Indirect(0u32),);
    deserialize_in_place::<(Indirect<u32>,), _, 1>(&mut place, &bytes[..len])
        .expect("update wrapped field");
    assert_eq!(place.0.0, 0x12345678);
}

#[test]
fn unbounded_tuple_field_accepts_zero_sized_trailing_field() {
    assert_eq!(stack_size::<(List<u8>, ()), 1>(), SizeBound::Unbounded);
}

#[test]
#[cfg(feature = "alloc")]
fn containers_indirection_and_iterator_roundtrip() {
    let mut bytes = [0; 128];
    let array = [257u16, 514, 771];
    let value = (array, Some(1028u16));
    type Container = ([u16; 3], Option<u16>);
    let len = alkahest_core::serialize::<Container, _>(&value, &mut bytes).unwrap();
    let decoded =
        alkahest_core::deserialize::<Container, ([u16; 3], Option<u16>)>(&bytes[..len]).unwrap();
    assert_eq!(decoded, value);

    type Pointer = (Indirect<u16>, u8);
    let value = (1285u16, 9u8);
    let len = alkahest_core::serialize::<Pointer, _>(&value, &mut bytes).unwrap();
    let decoded = alkahest_core::deserialize::<Pointer, (u16, u8)>(&bytes[..len]).unwrap();
    assert_eq!(decoded, value);

    let values = MakeIter(|| array.into_iter());
    let len = alkahest_core::serialize::<List<u16>, _>(&values, &mut bytes).unwrap();
    let decoded = alkahest_core::deserialize::<List<u16>, Vec<u16>>(&bytes[..len]).unwrap();
    assert_eq!(decoded, array);
    let mut place = vec![0u16; 5];
    alkahest_core::deserialize_in_place::<List<u16>, _>(&mut place, &bytes[..len]).unwrap();
    assert_eq!(place, array);
}

#[test]
fn lazy_reads_and_fixed_size_packets_roundtrip() {
    let mut bytes = [0; 32];
    let value = 513u16;
    let len = alkahest_core::serialize::<u16, _>(&value, &mut bytes).unwrap();
    let lazy = alkahest_core::deserialize::<u16, Lazy<'_, u16>>(&bytes[..len]).unwrap();
    assert_eq!(lazy.read::<u16>().unwrap(), value);
    let mut place = 0u16;
    lazy.read_in_place(&mut place).unwrap();
    assert_eq!(place, value);

    let len = alkahest_core::serialize::<List<u16>, _>(&[value], &mut bytes).unwrap();
    let lazy = alkahest_core::deserialize::<List<u16>, Lazy<'_, List<u16>>>(&bytes[..len]).unwrap();
    {
        let mut iter = lazy.iter::<u16>().unwrap();
        assert_eq!(iter.next().unwrap().unwrap(), value);
        assert!(iter.next().is_none());
    }

    let len = alkahest_core::pack::<u16, _>(&value, &mut bytes).unwrap();
    assert_eq!(len, 2);
    assert_eq!(alkahest_core::pack_size::<u16, _>(&value), len);
    assert_eq!(alkahest_core::read_pack_size::<u16>(&bytes).unwrap(), len);
    let (decoded, consumed) = alkahest_core::unpack::<u16, u16>(&bytes).unwrap();
    assert_eq!((decoded, consumed), (value, len));
    alkahest_core::unpack_in_place::<u16, _>(&mut place, &bytes).unwrap();
    assert_eq!(place, value);
}

#[test]
#[cfg(feature = "alloc")]
fn variable_packet_and_nested_indirect_children_roundtrip() {
    let mut bytes = [0; 128];
    let values = [257u16, 514, 771];
    let len = alkahest_core::pack::<List<u16>, _>(&values, &mut bytes).unwrap();
    assert_eq!(alkahest_core::pack_size::<List<u16>, _>(&values), len);
    let (decoded, consumed) = alkahest_core::unpack::<List<u16>, Vec<u16>>(&bytes).unwrap();
    assert_eq!(decoded, values);
    assert_eq!(consumed, len);

    type Nested = (Indirect<List<Indirect<u16>>>, u8);
    let value = (values, 5u8);
    let len = alkahest_core::serialize::<Nested, _>(&value, &mut bytes).unwrap();
    let decoded = alkahest_core::deserialize::<Nested, (Vec<u16>, u8)>(&bytes[..len]).unwrap();
    assert_eq!(decoded, (values.to_vec(), 5));
}
