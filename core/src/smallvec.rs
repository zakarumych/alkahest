use crate::{
    Deserialize, DeserializeError, Deserializer, cold_err,
    element::{Element, Indirect, stack_size_versioned},
    formula::SizeBound,
    list::List,
    serialize::{Serialize, Serializer, Sizes},
};

use smallvec::SmallVec;

fn validate_length<'de, E: Element<0> + ?Sized, D: Deserializer<'de>>(
    deserializer: &D,
    len: usize,
) -> Result<(), DeserializeError> {
    with_size_bytes!(SIZE_BYTES = deserializer.size_bytes() => {
        {
            let required = match stack_size_versioned::<E, SIZE_BYTES, 0>() {
                SizeBound::Exact(size) => size.checked_mul(len),
                // Only the final element may omit trailing padding.
                SizeBound::Bounded(size) => size.checked_mul(len.saturating_sub(1)),
                SizeBound::Unbounded => Some(0),
            };
            match required {
                Some(required) if required <= deserializer.input().len() => Ok(()),
                _ => cold_err(DeserializeError::WrongLength),
            }
        }
    } else {
        cold_err(DeserializeError::Incompatible)
    })
}

impl<E, T, const N: usize> Serialize<List<E>, 0> for SmallVec<[T; N]>
where
    E: Element<0> + ?Sized,
    T: Serialize<E::Formula, 0>,
{
    #[inline(always)]
    fn serialize<S>(&self, serializer: S) -> Result<(), S::Error>
    where
        S: Serializer,
    {
        Serialize::<List<E>, 0>::serialize(self.as_slice(), serializer)
    }

    #[inline(always)]
    fn size_hint<const SIZE_BYTES: usize>(&self) -> Option<Sizes> {
        Serialize::<List<E>, 0>::size_hint::<SIZE_BYTES>(self.as_slice())
    }
}

impl<'de, E, T, const MIN: usize, const MAX: usize, const N: usize>
    Deserialize<'de, List<E, MIN, MAX>, 0> for SmallVec<[T; N]>
where
    E: Element<0> + ?Sized,
    T: Deserialize<'de, E::Formula, 0>,
{
    #[inline]
    fn deserialize<D>(mut deserializer: D) -> Result<Self, DeserializeError>
    where
        D: Deserializer<'de>,
    {
        let mut vec = SmallVec::new();
        let len = if MIN == MAX {
            debug_assert!(E::INHABITED || MIN == 0);
            MIN
        } else {
            let len = simple_try!(deserializer.read_usize());
            debug_assert!(E::INHABITED || len == 0);

            if len < MIN || len > MAX {
                return cold_err(DeserializeError::WrongLength);
            }

            len
        };

        simple_try!(validate_length::<E, _>(&deserializer, len));

        simple_try!(
            vec.try_reserve(len)
                .map_err(|_| DeserializeError::WrongLength)
        );

        simple_try!(E::deserialize_slice(&mut deserializer, len, |item| {
            vec.push(item);
        }));

        Ok(vec)
    }

    #[inline]
    fn deserialize_in_place<D>(&mut self, mut deserializer: D) -> Result<(), DeserializeError>
    where
        D: Deserializer<'de>,
    {
        let len = if MIN == MAX {
            debug_assert!(E::INHABITED || MIN == 0);
            MIN
        } else {
            let len = simple_try!(deserializer.read_usize());
            debug_assert!(E::INHABITED || len == 0);

            if len < MIN || len > MAX {
                return cold_err(DeserializeError::WrongLength);
            }

            len
        };

        simple_try!(validate_length::<E, _>(&deserializer, len));

        simple_try!(
            self.try_reserve(len.saturating_sub(self.len()))
                .map_err(|_| DeserializeError::WrongLength)
        );

        let mut i = 0;
        simple_try!(E::deserialize_slice(&mut deserializer, len, |item| {
            if i < self.len() {
                self[i] = item;
            } else {
                self.push(item);
            }
            i += 1;
        }));

        self.truncate(len);

        Ok(())
    }
}

// Vec is commonly used in compound types,
// so the alias makes it indirect.
element_alias!(for[E: Element<0>, const N: usize] SmallVec<[E; N]> as Indirect<List<E>>);
