use crate::{
    deserialize::{Deserialize, DeserializeError, Deserializer},
    formula::{ExactSize, Formula},
    serialize::{Serialize, Serializer, Sizes},
};

/// A type that can never be constructed, used to represent a formula that is never inhabited.
pub type Never = core::convert::Infallible;

impl Formula for Never {
    type StackSize<const SIZE_BYTES: usize> = ExactSize<0>;
    type HeapSize<const SIZE_BYTES: usize> = ExactSize<0>;

    const INHABITED: bool = false;
}

/// `Never` satisfies the serialization bound for any formula. For example,
/// an `Option<Never>` can encode the `None` case of an `Option<u16>` formula.
///
/// ```
/// use alkahest_core::{Never, small};
///
/// let mut bytes = [0xff; 1];
/// let written = small::serialize::<Option<u16>, _>(&None::<Never>, &mut bytes);
/// assert_eq!(written, Ok(1));
/// assert_eq!(bytes, [0]);
/// ```
impl<F: Formula + ?Sized> Serialize<F> for Never {
    #[inline]
    fn serialize<S>(&self, _serializer: S) -> Result<(), S::Error>
    where
        S: Serializer,
    {
        match *self {}
    }

    #[inline]
    fn size_hint<const SIZE_BYTES: usize>(&self) -> Option<Sizes> {
        match *self {}
    }
}

/// Anything can be deserialized from `Never` formula,
/// because it is never exists in data, so deserialization of it never happens.
impl<'de> Deserialize<'de, Never> for Never {
    #[inline]
    fn deserialize<D>(_deserializer: D) -> Result<Self, DeserializeError>
    where
        D: Deserializer<'de>,
    {
        unreachable!("Never formula should never be deserialized")
    }

    #[inline]
    fn deserialize_in_place<D>(&mut self, _deserializer: D) -> Result<(), DeserializeError>
    where
        D: Deserializer<'de>,
    {
        unreachable!("Never formula should never be deserialized")
    }
}
