use core::{fmt, str::Utf8Error};

use crate::{
    cold_err,
    element::{Element, stack_size_versioned},
    formula::{Formula, SizeBound},
    serialize::{trivial_padded_size, trivial_size},
};

/// Error that can occur during deserialization.
#[derive(Clone, Copy, Debug)]
pub enum DeserializeError {
    /// Indicates that input buffer is smaller than
    /// expected value length.
    OutOfBounds(usize),

    /// Relative address is invalid.
    WrongAddress,

    /// Incorrect expected value length.
    WrongLength,

    /// Size value exceeds the maximum `usize` for current platform.
    TooLarge(u128),

    /// Enum variant is invalid.
    WrongVariant(usize),

    /// Bytes slice is not UTF8 where `str` is expected.
    NonUtf8(Utf8Error),

    /// Signals that deserialization of integer value fails due to
    /// destination type being too small.
    ///
    /// This can happen when deserializing `Vlq` formula
    /// into fixed-size integer type.
    IntegerOverflow,

    /// Data is incompatible with the type to be deserialized.
    Incompatible,
}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DeserializeError {}

pub trait Deserializer<'de> {
    /// Whether values use forward layout within fully reserved stack slots.
    /// Wrappers must forward this constant from the wrapped deserializer.
    #[doc(hidden)]
    const IS_TRIVIAL: bool = false;

    #[doc(hidden)]
    const SIZE_BYTES: usize;

    fn read_bytes(&mut self, len: usize) -> Result<&'de [u8], DeserializeError>;

    fn read_byte(&mut self) -> Result<u8, DeserializeError>;

    fn read_byte_array<const N: usize>(&mut self) -> Result<&'de [u8; N], DeserializeError>;

    fn read_usize(&mut self) -> Result<usize, DeserializeError>;

    #[inline(always)]
    fn read_value<F, T>(&mut self) -> Result<T, DeserializeError>
    where
        F: Formula + ?Sized,
        T: Deserialize<'de, F>,
    {
        self.read_value_versioned::<F, T, 0>()
    }
    /// Uses the explicit formula version for this value or slice.
    fn read_value_versioned<F, T, const VERSION: u32>(&mut self) -> Result<T, DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>;

    #[inline(always)]
    fn read_slice<F, T>(&mut self, len: usize, push: impl FnMut(T)) -> Result<(), DeserializeError>
    where
        F: Formula + ?Sized,
        T: Deserialize<'de, F>,
    {
        self.read_slice_versioned::<F, T, 0>(len, push)
    }
    /// Uses the explicit formula version for this value or slice.
    fn read_slice_versioned<F, T, const VERSION: u32>(
        &mut self,
        len: usize,
        push: impl FnMut(T),
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>;

    /// Reads and deserializes field from the input buffer in-place.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_value_in_place<F, T>(&mut self, place: &mut T) -> Result<(), DeserializeError>
    where
        F: Formula + ?Sized,
        T: Deserialize<'de, F> + ?Sized,
    {
        self.read_value_in_place_versioned::<F, T, 0>(place)
    }
    /// Uses the explicit formula version for this value or slice.
    fn read_value_in_place_versioned<F, T, const VERSION: u32>(
        &mut self,
        place: &mut T,
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION> + ?Sized;

    #[doc(hidden)]
    fn input(&self) -> &'de [u8];

    #[doc(hidden)]
    fn at(&self, address: usize) -> Result<impl Deserializer<'de>, DeserializeError>;

    #[doc(hidden)]
    fn size_bytes(&self) -> usize;
}

/// Deserializes values using formula `F` at the selected `VERSION`.
///
/// The caller selects the version; no version tag is read from the byte stream.
/// Version zero is the default.
pub trait Deserialize<'de, F: Formula<VERSION> + ?Sized, const VERSION: u32 = 0> {
    /// Deserializes value provided deserializer.
    /// Returns deserialized value and the number of bytes consumed from
    /// the and of input.
    ///
    /// The value appears at the end of the slice.
    /// And referenced values are addressed from the beginning of the slice.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    fn deserialize<D>(deserializer: D) -> Result<Self, DeserializeError>
    where
        D: Deserializer<'de>,
        Self: Sized;

    /// Deserializes value in-place provided deserializer.
    /// Overwrites `self` with data from the `input`.
    ///
    /// The value appears at the end of the slice.
    /// And referenced values are addressed from the beginning of the slice.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    fn deserialize_in_place<D>(&mut self, deserializer: D) -> Result<(), DeserializeError>
    where
        D: Deserializer<'de>;
}

/// Deserializer from raw bytes.
/// Provides methods for deserialization of values.
#[must_use = "Deserializer should be used to deserialize values"]
#[derive(Clone)]
pub(crate) struct ComplexDeserializer<'de, const SIZE_BYTES: usize> {
    /// Input buffer sub-slice usable for deserialization.
    input: &'de [u8],

    #[cfg(debug_assertions)]
    debug_exhausted: bool,
}

impl<'de, const SIZE_BYTES: usize> ComplexDeserializer<'de, SIZE_BYTES> {
    /// Creates new deserializer from input buffer.
    #[inline(always)]
    pub const fn new(input: &'de [u8]) -> Self {
        ComplexDeserializer {
            input,
            #[cfg(debug_assertions)]
            debug_exhausted: false,
        }
    }

    #[cfg(debug_assertions)]
    #[inline(always)]
    fn debug_validate(&self) {
        assert!(!self.debug_exhausted, "Deserializer used after exhaustion");
    }

    #[inline(always)]
    fn skip_padding<F, const VERSION: u32>(&mut self, new_len: &mut usize)
    where
        F: Formula<VERSION> + ?Sized,
    {
        match const { stack_size_versioned::<F, SIZE_BYTES, VERSION>() } {
            SizeBound::Bounded(max_stack) => {
                debug_assert!(*new_len >= self.input.len().saturating_sub(max_stack));

                #[cfg(debug_assertions)]
                if self.input.len() < max_stack {
                    self.debug_exhausted = true;
                }

                *new_len = self.input.len().saturating_sub(max_stack);
            }
            SizeBound::Exact(exact_stack) => {
                debug_assert_eq!(self.input.len() - exact_stack, *new_len);
            }
            _ => {}
        }
    }
}

impl<'de, const SIZE_BYTES: usize> Deserializer<'de> for ComplexDeserializer<'de, SIZE_BYTES> {
    const SIZE_BYTES: usize = SIZE_BYTES;

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if not enough bytes on stack.
    #[inline(always)]
    fn read_bytes(&mut self, len: usize) -> Result<&'de [u8], DeserializeError> {
        #[cfg(debug_assertions)]
        self.debug_validate();

        if len > self.input.len() {
            return cold_err(DeserializeError::WrongLength);
        }
        let at = self.input.len() - len;
        let (head, tail) = self.input.split_at(at);
        self.input = head;
        Ok(tail)
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if stack is empty.
    #[inline(always)]
    fn read_byte(&mut self) -> Result<u8, DeserializeError> {
        #[cfg(debug_assertions)]
        self.debug_validate();

        if self.input.is_empty() {
            return cold_err(DeserializeError::WrongLength);
        }

        let [head @ .., last] = self.input else {
            unreachable!();
        };
        self.input = head;
        Ok(*last)
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if not enough bytes on stack.
    #[inline(always)]
    fn read_byte_array<const N: usize>(&mut self) -> Result<&'de [u8; N], DeserializeError> {
        #[cfg(debug_assertions)]
        self.debug_validate();

        if N > self.input.len() {
            return cold_err(DeserializeError::WrongLength);
        }

        let at = self.input.len() - N;

        let (head, tail) = self.input.split_at(at);
        self.input = head;

        Ok(tail.as_array().unwrap())
    }

    /// Reads and deserializes usize from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_usize(&mut self) -> Result<usize, DeserializeError> {
        #[cfg(debug_assertions)]
        self.debug_validate();

        let input = simple_try!(self.read_byte_array::<SIZE_BYTES>());
        read_usize::<SIZE_BYTES>(input)
    }

    /// Reads and deserializes field from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_value_versioned<F, T, const VERSION: u32>(&mut self) -> Result<T, DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        #[cfg(debug_assertions)]
        self.debug_validate();

        if let Some(trivial_size) = const { trivial_size::<F, SIZE_BYTES, VERSION>() } {
            // Switch to trivial layout deserialization.

            if trivial_size > self.input.len() {
                return cold_err(DeserializeError::WrongLength);
            }

            let at = self.input.len() - trivial_size;
            let tail = &self.input[at..][..trivial_size];

            let de = TrivialDeserializer::<SIZE_BYTES>::new(tail);
            let value = simple_try!(<T as Deserialize<F, VERSION>>::deserialize(de));

            self.input = &self.input[..at];

            return Ok(value);
        }

        let mut new_len: usize = 0;
        let de = TrackingDeserializer::<SIZE_BYTES>::new(self.input, &mut new_len);
        let value = simple_try!(<T as Deserialize<'de, F, VERSION>>::deserialize(de));

        self.skip_padding::<F, VERSION>(&mut new_len);

        self.input = &self.input[..new_len];
        Ok(value)
    }

    fn read_slice_versioned<F, T, const VERSION: u32>(
        &mut self,
        len: usize,
        mut push: impl FnMut(T),
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        if let Some(trivial_size) = const { trivial_padded_size::<F, SIZE_BYTES, VERSION>() } {
            let slice_size = trivial_size * len;

            let at = self.input.len() - slice_size;
            let slice_input = &self.input[at..];

            for chunk in slice_input.chunks_exact(trivial_size).rev() {
                let de = TrivialDeserializer::<SIZE_BYTES>::new(chunk);
                let item = simple_try!(<T as Deserialize<'de, F, VERSION>>::deserialize(de));
                push(item);
            }

            return Ok(());
        }

        for _ in 0..len {
            let value = simple_try!(self.read_value_versioned::<F, T, VERSION>());
            push(value);
        }

        Ok(())
    }

    /// Reads and deserializes field from the input buffer in-place.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline]
    fn read_value_in_place_versioned<F, T, const VERSION: u32>(
        &mut self,
        place: &mut T,
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION> + ?Sized,
    {
        #[cfg(debug_assertions)]
        self.debug_validate();

        if let Some(trivial_size) = const { trivial_size::<F, SIZE_BYTES, VERSION>() } {
            // Switch to trivial layout deserialization.

            if trivial_size > self.input.len() {
                return cold_err(DeserializeError::WrongLength);
            }

            let at = self.input.len() - trivial_size;
            let tail = &self.input[at..][..trivial_size];

            simple_try!(<T as Deserialize<F, VERSION>>::deserialize_in_place(
                place,
                TrivialDeserializer::<SIZE_BYTES>::new(tail),
            ));

            self.input = &self.input[..at];

            return Ok(());
        }

        let mut new_len: usize = 0;
        simple_try!(<T as Deserialize<'de, F, VERSION>>::deserialize_in_place(
            place,
            TrackingDeserializer::<SIZE_BYTES>::new(self.input, &mut new_len),
        ));

        self.skip_padding::<F, VERSION>(&mut new_len);

        self.input = &self.input[..new_len];
        Ok(())
    }

    #[allow(refining_impl_trait)]
    fn at(&self, address: usize) -> Result<impl Deserializer<'de>, DeserializeError> {
        if self.input.len() < address {
            cold_err(DeserializeError::WrongAddress)
        } else {
            Ok(ComplexDeserializer::<SIZE_BYTES>::new(
                &self.input[..address],
            ))
        }
    }

    #[allow(refining_impl_trait)]
    #[inline(always)]
    fn input(&self) -> &'de [u8] {
        self.input
    }

    #[doc(hidden)]
    #[inline(always)]
    fn size_bytes(&self) -> usize {
        SIZE_BYTES
    }
}

/// Deserializer from raw bytes.
/// Provides methods for deserialization of values.
#[must_use = "Deserializer should be used to deserialize values"]
pub struct TrackingDeserializer<'de, 'consumed, const SIZE_BYTES: usize> {
    /// Input buffer sub-slice usable for deserialization.
    inner: ComplexDeserializer<'de, SIZE_BYTES>,

    rest: &'consumed mut usize,
}

impl<'de, 'consumed, const SIZE_BYTES: usize> Drop
    for TrackingDeserializer<'de, 'consumed, SIZE_BYTES>
{
    fn drop(&mut self) {
        *self.rest = self.inner.input.len();
    }
}

impl<'de, 'consumed, const SIZE_BYTES: usize> TrackingDeserializer<'de, 'consumed, SIZE_BYTES> {
    #[inline(always)]
    pub const fn new(input: &'de [u8], rest: &'consumed mut usize) -> Self {
        TrackingDeserializer {
            inner: ComplexDeserializer::new(input),
            rest,
        }
    }
}

impl<'de, const SIZE_BYTES: usize> Deserializer<'de> for TrackingDeserializer<'de, '_, SIZE_BYTES> {
    const SIZE_BYTES: usize = SIZE_BYTES;

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if not enough bytes on stack.
    #[inline(always)]
    fn read_bytes(&mut self, len: usize) -> Result<&'de [u8], DeserializeError> {
        self.inner.read_bytes(len)
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if stack is empty.
    #[inline(always)]
    fn read_byte(&mut self) -> Result<u8, DeserializeError> {
        self.inner.read_byte()
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if not enough bytes on stack.
    #[inline(always)]
    fn read_byte_array<const N: usize>(&mut self) -> Result<&'de [u8; N], DeserializeError> {
        self.inner.read_byte_array::<N>()
    }

    /// Reads and deserializes usize from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_usize(&mut self) -> Result<usize, DeserializeError> {
        self.inner.read_usize()
    }

    /// Reads and deserializes field from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_value_versioned<F, T, const VERSION: u32>(&mut self) -> Result<T, DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        self.inner.read_value_versioned::<F, T, VERSION>()
    }

    fn read_slice_versioned<F, T, const VERSION: u32>(
        &mut self,
        len: usize,
        push: impl FnMut(T),
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        self.inner.read_slice_versioned::<F, T, VERSION>(len, push)
    }

    /// Reads and deserializes field from the input buffer in-place.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_value_in_place_versioned<F, T, const VERSION: u32>(
        &mut self,
        place: &mut T,
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION> + ?Sized,
    {
        self.inner
            .read_value_in_place_versioned::<F, T, VERSION>(place)
    }

    #[inline(always)]
    fn at(&self, address: usize) -> Result<impl Deserializer<'de>, DeserializeError> {
        self.inner.at(address)
    }

    #[allow(refining_impl_trait)]
    #[inline(always)]
    fn input(&self) -> &'de [u8] {
        self.inner.input
    }

    #[doc(hidden)]
    #[inline(always)]
    fn size_bytes(&self) -> usize {
        SIZE_BYTES
    }
}

/// Deserializer from raw bytes.
/// Provides methods for deserialization of values.
#[must_use = "Deserializer should be used to deserialize values"]
#[derive(Clone)]
pub(crate) struct TrivialDeserializer<'de, const SIZE_BYTES: usize> {
    /// Input buffer sub-slice usable for deserialization.
    input: &'de [u8],
}

impl<'de, const SIZE_BYTES: usize> TrivialDeserializer<'de, SIZE_BYTES> {
    /// Creates new deserializer from input buffer.
    #[inline(always)]
    pub const fn new(input: &'de [u8]) -> Self {
        TrivialDeserializer { input }
    }
}

impl<'de, const SIZE_BYTES: usize> Deserializer<'de> for TrivialDeserializer<'de, SIZE_BYTES> {
    const IS_TRIVIAL: bool = true;
    const SIZE_BYTES: usize = SIZE_BYTES;

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    #[inline(always)]
    fn read_bytes(&mut self, len: usize) -> Result<&'de [u8], DeserializeError> {
        let (head, tail) = self.input.split_at(len);
        self.input = tail;
        Ok(head)
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    #[inline(always)]
    fn read_byte(&mut self) -> Result<u8, DeserializeError> {
        let first = self.input[0];
        self.input = &self.input[1..];
        Ok(first)
    }

    /// Reads specified number of bytes from the input buffer.
    /// Returns slice of bytes.
    /// Advances the input buffer.
    #[inline(always)]
    fn read_byte_array<const N: usize>(&mut self) -> Result<&'de [u8; N], DeserializeError> {
        let (head, tail) = self.input.split_at(N);
        self.input = tail;
        Ok(head.as_array().unwrap())
    }

    /// Reads and deserializes usize from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    #[inline(always)]
    fn read_usize(&mut self) -> Result<usize, DeserializeError> {
        let input = simple_try!(self.read_byte_array::<SIZE_BYTES>());
        read_usize::<SIZE_BYTES>(input)
    }

    /// Reads and deserializes field from the input buffer.
    /// Advances the input buffer.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    fn read_value_versioned<F, T, const VERSION: u32>(&mut self) -> Result<T, DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        if let Some(trivial_size) = const { trivial_padded_size::<F, SIZE_BYTES, VERSION>() } {
            // Switch to trivial layout serialization.
            let (head, tail) = self.input.split_at(trivial_size);
            self.input = tail;

            let de = TrivialDeserializer::<SIZE_BYTES>::new(head);
            let value = simple_try!(<T as Deserialize<F, VERSION>>::deserialize(de));

            return Ok(value);
        }

        unreachable!()
    }

    fn read_slice_versioned<F, T, const VERSION: u32>(
        &mut self,
        len: usize,
        mut push: impl FnMut(T),
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION>,
    {
        if let Some(trivial_size) = const { trivial_padded_size::<F, SIZE_BYTES, VERSION>() } {
            let slice_size = trivial_size * len;

            let at = self.input.len() - slice_size;
            let slice_input = &self.input[at..];

            for chunk in slice_input.chunks_exact(trivial_size).rev() {
                let de = TrivialDeserializer::<SIZE_BYTES>::new(chunk);
                let item = simple_try!(<T as Deserialize<'de, F, VERSION>>::deserialize(de));
                push(item);
            }

            return Ok(());
        }

        for _ in 0..len {
            let value = simple_try!(self.read_value_versioned::<F, T, VERSION>());
            push(value);
        }

        Ok(())
    }

    /// Reads and deserializes field from the input buffer in-place.
    ///
    /// # Errors
    ///
    /// Returns `DeserializeError` if deserialization fails.
    fn read_value_in_place_versioned<F, T, const VERSION: u32>(
        &mut self,
        place: &mut T,
    ) -> Result<(), DeserializeError>
    where
        F: Formula<VERSION> + ?Sized,
        T: Deserialize<'de, F, VERSION> + ?Sized,
    {
        if let Some(trivial_size) = const { trivial_padded_size::<F, SIZE_BYTES, VERSION>() } {
            // Switch to trivial layout serialization.
            let (head, tail) = self.input.split_at(trivial_size);
            self.input = tail;

            let de = TrivialDeserializer::<SIZE_BYTES>::new(head);
            simple_try!(<T as Deserialize<F, VERSION>>::deserialize_in_place(
                place, de
            ));

            return Ok(());
        }

        unreachable!()
    }

    #[allow(refining_impl_trait)]
    fn at(
        &self,
        _address: usize,
    ) -> Result<ComplexDeserializer<'de, SIZE_BYTES>, DeserializeError> {
        unreachable!()
    }

    #[allow(refining_impl_trait)]
    #[inline(always)]
    fn input(&self) -> &'de [u8] {
        self.input
    }

    #[doc(hidden)]
    #[inline(always)]
    fn size_bytes(&self) -> usize {
        SIZE_BYTES
    }
}

/// Deserializes value from the input.
/// Returns deserialized value.
/// Input slice must be exactly the length returned by serialization function.
///
/// To use with streams where end of input is not known in advance use [`pack`] and [`unpack`] functions.
///
/// # Errors
///
/// Returns `DeserializeError` if deserialization fails.
///
/// [`pack`]: crate::pack
/// [`unpack`]: crate::unpack
#[inline(always)]
pub fn deserialize<'de, F, T, const SIZE_BYTES: usize>(
    input: &'de [u8],
) -> Result<T, DeserializeError>
where
    F: Formula + ?Sized,
    T: Deserialize<'de, F>,
{
    deserialize_at_version::<F, T, SIZE_BYTES, 0>(input)
}
/// Version-selecting form of [`deserialize`]. Uses `VERSION` without compatibility checks or a version tag.
#[inline(always)]
pub fn deserialize_at_version<'de, F, T, const SIZE_BYTES: usize, const VERSION: u32>(
    input: &'de [u8],
) -> Result<T, DeserializeError>
where
    F: Formula<VERSION> + ?Sized,
    T: Deserialize<'de, F, VERSION>,
{
    if let Some(trivial_size) = const { trivial_size::<F, SIZE_BYTES, VERSION>() } {
        if input.len() < trivial_size {
            return cold_err(DeserializeError::WrongLength);
        }
        let de = TrivialDeserializer::<SIZE_BYTES>::new(&input[..trivial_size]);
        return <T as Deserialize<F, VERSION>>::deserialize(de);
    }

    let de = ComplexDeserializer::<SIZE_BYTES>::new(input);
    <T as Deserialize<F, VERSION>>::deserialize(de)
}

/// Deserializes value from the input.
/// Updates value in-place.
/// Input slice must be exactly the length returned by serialization function.
///
/// To use with streams where end of input is not known in advance use [`pack`] and [`unpack`] functions.
///
/// # Errors
///
/// Returns `DeserializeError` if deserialization fails.
///
/// [`pack`]: crate::pack
/// [`unpack`]: crate::unpack
#[inline(always)]
pub fn deserialize_in_place<'de, F, T, const SIZE_BYTES: usize>(
    place: &mut T,
    input: &'de [u8],
) -> Result<(), DeserializeError>
where
    F: Formula + ?Sized,
    T: Deserialize<'de, F> + ?Sized,
{
    deserialize_in_place_at_version::<F, T, SIZE_BYTES, 0>(place, input)
}
/// Version-selecting form of [`deserialize_in_place`]. Uses `VERSION` without compatibility checks or a version tag.
#[inline(always)]
pub fn deserialize_in_place_at_version<'de, F, T, const SIZE_BYTES: usize, const VERSION: u32>(
    place: &mut T,
    input: &'de [u8],
) -> Result<(), DeserializeError>
where
    F: Formula<VERSION> + ?Sized,
    T: Deserialize<'de, F, VERSION> + ?Sized,
{
    if let Some(trivial_size) = const { trivial_size::<F, SIZE_BYTES, VERSION>() } {
        if input.len() < trivial_size {
            return cold_err(DeserializeError::WrongLength);
        }
        let de = TrivialDeserializer::<SIZE_BYTES>::new(&input[..trivial_size]);
        simple_try!(<T as Deserialize<F, VERSION>>::deserialize_in_place(
            place, de
        ));
        return Ok(());
    }

    let de = ComplexDeserializer::<SIZE_BYTES>::new(input);
    simple_try!(<T as Deserialize<F, VERSION>>::deserialize_in_place(
        place, de
    ));
    Ok(())
}

#[cold]
fn too_large_error<const SIZE_BYTES: usize>(input: &[u8; SIZE_BYTES]) -> DeserializeError {
    DeserializeError::TooLarge(u128::from_le_bytes({
        let mut arr = [0u8; 16];
        arr[..SIZE_BYTES].copy_from_slice(input);
        arr
    }))
}

#[inline]
pub fn read_usize<const SIZE_BYTES: usize>(
    input: &[u8; SIZE_BYTES],
) -> Result<usize, DeserializeError> {
    const {
        assert!(SIZE_BYTES > 0 && SIZE_BYTES <= 16);
    }

    const LEN: usize = size_of::<usize>();

    match () {
        () if SIZE_BYTES > LEN => {
            let zero_tail = input[LEN..] == [0u8; SIZE_BYTES][LEN..];
            if !zero_tail {
                return cold_err(too_large_error(input));
            }
            let mut bytes = [0u8; LEN];
            bytes.copy_from_slice(&input[..LEN]);
            Ok(usize::from_le_bytes(bytes))
        }
        () if SIZE_BYTES < LEN => {
            let mut bytes = [0u8; LEN];
            bytes[..SIZE_BYTES].copy_from_slice(input);
            Ok(usize::from_le_bytes(bytes))
        }
        () => {
            let mut bytes = [0u8; LEN];
            bytes.copy_from_slice(input);
            Ok(usize::from_le_bytes(bytes))
        }
    }
}

macro_rules! fixed_size_module {
    ($(#[$meta:meta])* $vis:vis mod $module:ident { $size_bytes:literal }) => {
        $(#[$meta])*
         $vis mod $module {
            use super::*;

            /// Deserializes value from the input.
            /// Returns deserialized value.
            ///
            /// # Errors
            ///
            /// Returns `DeserializeError` if deserialization fails.
            #[inline(always)]
pub fn deserialize<'de, E, T>(
                input: &'de [u8],
            ) -> Result<T, DeserializeError>
            where
                E: Element + ?Sized,
                T: Deserialize<'de, E::Formula>,
            {
    deserialize_at_version::<E, T, 0>(input)
}
            /// Version-selecting form of [`deserialize`]. Uses `VERSION` without compatibility checks or a version tag.
            #[inline(always)]
            pub fn deserialize_at_version<'de, E, T, const VERSION: u32>(
                input: &'de [u8],
            ) -> Result<T, DeserializeError>
            where
                E: Element<VERSION> + ?Sized,
                T: Deserialize<'de, E::Formula, VERSION>,
            {
                let mut de = ComplexDeserializer::<$size_bytes>::new(input);
                E::deserialize(&mut de)
            }

            /// Deserializes value from the input.
            /// Updates value in-place.
            ///
            /// # Errors
            ///
            /// Returns `DeserializeError` if deserialization fails.
            #[inline(always)]
pub fn deserialize_in_place<'de, E, T>(
                place: &mut T,
                input: &'de [u8],
            ) -> Result<(), DeserializeError>
            where
                E: Element + ?Sized,
                T: Deserialize<'de, E::Formula> + ?Sized,
            {
    deserialize_in_place_at_version::<E, T, 0>(place, input)
}
            /// Version-selecting form of [`deserialize_in_place`]. Uses `VERSION` without compatibility checks or a version tag.
            #[inline(always)]
            pub fn deserialize_in_place_at_version<'de, E, T, const VERSION: u32>(
                place: &mut T,
                input: &'de [u8],
            ) -> Result<(), DeserializeError>
            where
                E: Element<VERSION> + ?Sized,
                T: Deserialize<'de, E::Formula, VERSION> + ?Sized,
            {
                let mut de = ComplexDeserializer::<$size_bytes>::new(input);
                simple_try!(E::deserialize_in_place(place, &mut de));
                Ok(())
            }
        }
    };
}

fixed_size_module! {
    /// Deserialization functions for small data.
    ///
    /// They use only 1 byte to encode sizes and indirection,
    /// so max size is 255 bytes and max length of sequences is 255 elements,
    /// even if elements are zero-sized.
    pub mod small { 1 }
}

fixed_size_module! {
    /// Deserialization functions for medium data.
    ///
    /// They use only 2 bytes to encode sizes and indirection,
    /// so max size is 65535 bytes and max length of sequences is 65535 elements,
    /// even if elements are zero-sized.
    pub mod medium { 2 }
}

fixed_size_module! {
    /// Deserialization functions for large data.
    ///
    /// They use only 4 bytes to encode sizes and indirection,
    /// so max size is 4294967295 bytes and max length of sequences is 4294967295 elements,
    /// even if elements are zero-sized.
    pub mod large { 4 }
}

fixed_size_module! {
    /// Deserialization functions for huge data.
    ///
    /// They use 8 bytes to encode sizes and indirection,
    /// so max size is 18446744073709551615 bytes and max length of
    /// sequences is 18446744073709551615 elements, even if elements are zero-sized.
    pub mod huge { 8 }
}

fixed_size_module! {
    /// Deserialization functions for humongous data.
    ///
    /// They use 16 bytes to encode sizes and indirection,
    /// so max size is 340282366920938463463374607431768211455 bytes and max length of
    /// sequences is 340282366920938463463374607431768211455 elements, even if elements are zero-sized.
    pub mod humongous { 16 }
}
