use alkahest_core::{
    BackwardDeserialize, Deserialize, DeserializeError, Deserializer, ExactSize, Formula,
    Serialize, Serializer, Sizes, VersionError, VersionedFormula, manual_size,
};

pub struct Word;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value(pub u16);

macro_rules! formula {
    ($v:literal,$size:literal) => {
        impl Formula<$v> for Word {
            type StackSize<const W: usize> = ExactSize<$size>;
            type HeapSize<const W: usize> = ExactSize<0>;
            const INHABITED: bool = true;
        }
    };
}
formula!(0, 1);
formula!(1, 2);
formula!(2, 3);
impl VersionedFormula<0> for Word {
    fn compatible_version(wire: u32) -> Option<u32> {
        if wire == 0 { Some(0) } else { None }
    }
}
impl VersionedFormula<1> for Word {
    fn compatible_version(wire: u32) -> Option<u32> {
        match wire {
            0 => Some(0),
            1..=3 => Some(1),
            _ => None,
        }
    }
}
impl VersionedFormula<2> for Word {
    fn compatible_version(wire: u32) -> Option<u32> {
        if wire == 2 { Some(2) } else { None }
    }
}
impl Serialize<Word, 0> for Value {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u8, _>(&u8::try_from(self.0).unwrap())
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(1))
    }
}
impl Serialize<Word, 1> for Value {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u16, _>(&self.0)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(2))
    }
}
impl Serialize<Word, 2> for Value {
    fn serialize<S: Serializer>(&self, mut s: S) -> Result<(), S::Error> {
        s.write_direct::<u8, _>(&(self.0 as u8))?;
        s.write_direct::<u8, _>(&((self.0 >> 8) as u8))?;
        s.write_direct::<u8, _>(&99u8)
    }
    fn size_hint<const W: usize>(&self) -> Option<Sizes> {
        Some(Sizes::with_stack(3))
    }
}
impl<'de> Deserialize<'de, Word, 0> for Value {
    fn deserialize<D: Deserializer<'de>>(mut d: D) -> Result<Self, DeserializeError> {
        d.read_value::<u8, u8>().map(|v| Self(v.into()))
    }
    fn deserialize_in_place<D: Deserializer<'de>>(&mut self, d: D) -> Result<(), DeserializeError> {
        *self = <Self as Deserialize<Word, 0>>::deserialize(d)?;
        Ok(())
    }
}
impl<'de> Deserialize<'de, Word, 1> for Value {
    fn deserialize<D: Deserializer<'de>>(mut d: D) -> Result<Self, DeserializeError> {
        d.read_value::<u16, u16>().map(Self)
    }
    fn deserialize_in_place<D: Deserializer<'de>>(&mut self, d: D) -> Result<(), DeserializeError> {
        *self = <Self as Deserialize<Word, 1>>::deserialize(d)?;
        Ok(())
    }
}
macro_rules! read_revision {
    ($w:expr,$v:literal,$input:expr) => {
        match $w {
            1 => manual_size::deserialize_at_version::<Word, Self, 1, $v>($input),
            2 => manual_size::deserialize_at_version::<Word, Self, 2, $v>($input),
            3 => manual_size::deserialize_at_version::<Word, Self, 3, $v>($input),
            4 => manual_size::deserialize_at_version::<Word, Self, 4, $v>($input),
            5 => manual_size::deserialize_at_version::<Word, Self, 5, $v>($input),
            6 => manual_size::deserialize_at_version::<Word, Self, 6, $v>($input),
            7 => manual_size::deserialize_at_version::<Word, Self, 7, $v>($input),
            8 => manual_size::deserialize_at_version::<Word, Self, 8, $v>($input),
            9 => manual_size::deserialize_at_version::<Word, Self, 9, $v>($input),
            10 => manual_size::deserialize_at_version::<Word, Self, 10, $v>($input),
            11 => manual_size::deserialize_at_version::<Word, Self, 11, $v>($input),
            12 => manual_size::deserialize_at_version::<Word, Self, 12, $v>($input),
            13 => manual_size::deserialize_at_version::<Word, Self, 13, $v>($input),
            14 => manual_size::deserialize_at_version::<Word, Self, 14, $v>($input),
            15 => manual_size::deserialize_at_version::<Word, Self, 15, $v>($input),
            16 => manual_size::deserialize_at_version::<Word, Self, 16, $v>($input),
            _ => unreachable!(),
        }
        .map_err(VersionError::Codec)
    };
}
impl<'de> BackwardDeserialize<'de, Word, 1> for Value {
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        alkahest_core::versioned::validate_backward_payload::<Word, W, 1>(wire, input)?;
        match wire {
            0 => {
                alkahest_core::versioned::validate_payload_length::<Word, W, 0>(input)?;
                read_revision!(W, 0, input)
            }
            1 => {
                alkahest_core::versioned::validate_payload_length::<Word, W, 1>(input)?;
                read_revision!(W, 1, input)
            }
            _ => Err(VersionError::UnknownVersion(wire)),
        }
    }
}
