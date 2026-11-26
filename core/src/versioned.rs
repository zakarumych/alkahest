//! Runtime version selection using generated compatibility comparisons.
//!
//! Bare functions accept a version supplied by the surrounding protocol.
//! Packet functions store `[u32 LE version][SIZE_BYTES LE payload length][payload]`.
//! All entry points use the ordinary formula encoding; payload addresses are
//! relative to the payload's first byte.

use crate::{
    Deserialize, DeserializeError, Formula, Serialize, SizeBound, advanced::BufferExhausted,
};
use core::{convert::Infallible, fmt};

/// Version acceptance generated from the formula's compatibility declarations.
///
/// Returns the exact historical revision for an accepted older version, or
/// `LOCAL` for the local revision and accepted future versions. Implementations
/// must reject every other version. Compatibility is verified from source, not
/// by inspecting a runtime description of the formula.
pub trait VersionedFormula<const LOCAL: u32>: Formula<LOCAL> {
    fn compatible_version(wire_version: u32) -> Option<u32>;
}

/// Failure to select a version, validate a frame, or run its codec.
#[derive(Clone, Copy, Debug)]
pub enum VersionError<E> {
    UndeclaredCompatibility {
        local_version: u32,
        wire_version: u32,
    },
    RelabeledVersion {
        local_version: u32,
        wire_version: u32,
    },
    UnknownVersion(u32),
    UnsupportedSizeBytes(usize),
    LengthOverflow,
    PayloadLength {
        expected: usize,
        actual: usize,
    },
    Truncated {
        needed: usize,
        available: usize,
    },
    Codec(E),
}

impl<E: fmt::Display> fmt::Display for VersionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndeclaredCompatibility {
                local_version,
                wire_version,
            } => write!(
                f,
                "compatibility between local version {local_version} and wire version {wire_version} is not declared"
            ),
            Self::RelabeledVersion {
                local_version,
                wire_version,
            } => write!(
                f,
                "cannot label local version {local_version} bytes as version {wire_version}"
            ),
            Self::UnknownVersion(v) => write!(f, "wire version {v} has no available decoder"),
            Self::UnsupportedSizeBytes(w) => write!(f, "unsupported address/length width: {w}"),
            Self::LengthOverflow => {
                f.write_str("packet length exceeds the selected width or platform capacity")
            }
            Self::PayloadLength { expected, actual } => write!(
                f,
                "formula requires {expected} payload bytes; received {actual}"
            ),
            Self::Truncated { needed, available } => {
                write!(f, "packet needs {needed} bytes; only {available} available")
            }
            Self::Codec(error) => error.fmt(f),
        }
    }
}
impl<E: fmt::Debug + fmt::Display> core::error::Error for VersionError<E> {}

fn validate_width<E>(width: usize) -> Result<(), VersionError<E>> {
    if (1..=16).contains(&width) {
        Ok(())
    } else {
        Err(VersionError::UnsupportedSizeBytes(width))
    }
}

fn accepted<F: VersionedFormula<V> + ?Sized, const V: u32, E>(
    wire: u32,
) -> Result<u32, VersionError<E>> {
    let selected = F::compatible_version(wire);
    if selected == Some(wire.min(V)) {
        Ok(wire.min(V))
    } else {
        Err(VersionError::UndeclaredCompatibility {
            local_version: V,
            wire_version: wire,
        })
    }
}

fn writing<const V: u32, E>(wire: u32, width: usize) -> Result<(), VersionError<E>> {
    validate_width(width)?;
    if wire == V {
        Ok(())
    } else {
        Err(VersionError::RelabeledVersion {
            local_version: V,
            wire_version: wire,
        })
    }
}

/// Check the known exact size of a selected historical payload.
#[doc(hidden)]
pub fn validate_payload_length<F: Formula<V> + ?Sized, const W: usize, const V: u32>(
    input: &[u8],
) -> Result<(), VersionError<DeserializeError>> {
    validate_width(W)?;
    with_size_bytes!(WIDTH = W => {{
        let exact = |bound| match bound { SizeBound::Exact(n) => Some(n), SizeBound::Bounded(0) => Some(0), _ => None };
        if let (Some(stack), Some(heap)) = (exact(crate::stack_size_versioned::<F, WIDTH, V>()), exact(crate::heap_size_versioned::<F, WIDTH, V>())) {
            let expected = stack.checked_add(heap).ok_or(VersionError::LengthOverflow)?;
            if input.len() != expected { return Err(VersionError::PayloadLength { expected, actual: input.len() }); }
        }
        Ok(())
    }} else { Err(VersionError::UnsupportedSizeBytes(W)) })
}

/// Validate version acceptance before a generated historical dispatch.
#[doc(hidden)]
pub fn validate_backward_payload<F: VersionedFormula<V> + ?Sized, const W: usize, const V: u32>(
    wire: u32,
    _input: &[u8],
) -> Result<(), VersionError<DeserializeError>> {
    validate_width(W)?;
    accepted::<F, V, _>(wire)?;
    if wire > V {
        return Err(VersionError::UndeclaredCompatibility {
            local_version: V,
            wire_version: wire,
        });
    }
    Ok(())
}

/// Decode an accepted historical revision into the same local object type.
/// Implementations dispatch to that revision's exact `Deserialize` implementation.
pub trait BackwardDeserialize<'de, F: Formula<LOCAL> + ?Sized, const LOCAL: u32>:
    Deserialize<'de, F, LOCAL> + Sized
{
    fn deserialize_backward<const SIZE_BYTES: usize>(
        wire_version: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>>;
}

fn encode<F: Formula<V> + ?Sized, T: Serialize<F, V>, const V: u32>(
    value: &T,
    output: &mut [u8],
    width: usize,
) -> Result<usize, VersionError<BufferExhausted>> {
    with_size_bytes!(WIDTH = width => { crate::serialize::serialize_at_version::<F,T,WIDTH,V>(value,output).map_err(VersionError::Codec) } else { Err(VersionError::UnsupportedSizeBytes(width)) })
}
fn size<F: Formula<V> + ?Sized, T: Serialize<F, V>, const V: u32, E>(
    value: &T,
    width: usize,
) -> Result<usize, VersionError<E>> {
    with_size_bytes!(WIDTH = width => { Ok(crate::serialize::serialized_size_at_version::<F,T,WIDTH,V>(value)) } else { Err(VersionError::UnsupportedSizeBytes(width)) })
}
fn decode_local<
    'de,
    F: Formula<V> + ?Sized,
    T: Deserialize<'de, F, V>,
    const W: usize,
    const V: u32,
>(
    input: &'de [u8],
    exact: bool,
) -> Result<T, VersionError<DeserializeError>> {
    validate_width(W)?;
    if exact {
        validate_payload_length::<F, W, V>(input)?;
    }
    with_size_bytes!(WIDTH = W => { crate::deserialize::deserialize_at_version::<F,T,WIDTH,V>(input).map_err(VersionError::Codec) } else { Err(VersionError::UnsupportedSizeBytes(W)) })
}

/// Serialize the local revision, rejecting an incorrect externally supplied tag.
pub fn serialize_versioned<F, T, const W: usize, const V: u32>(
    value: &T,
    wire_version: u32,
    output: &mut [u8],
) -> Result<usize, VersionError<BufferExhausted>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    writing::<V, _>(wire_version, W)?;
    accepted::<F, V, _>(V)?;
    encode::<F, T, V>(value, output, W)
}
/// Size of the local payload with an externally supplied version tag.
pub fn serialized_size_versioned<F, T, const W: usize, const V: u32>(
    value: &T,
    wire_version: u32,
) -> Result<usize, VersionError<Infallible>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    writing::<V, _>(wire_version, W)?;
    accepted::<F, V, _>(V)?;
    size::<F, T, V, _>(value, W)
}
/// Decode a bare payload whose actual version is supplied by the protocol.
pub fn deserialize_versioned<'de, F, T, const W: usize, const V: u32>(
    input: &'de [u8],
    wire_version: u32,
) -> Result<T, VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    validate_width(W)?;
    accepted::<F, V, _>(wire_version)?;
    if wire_version < V {
        T::deserialize_backward::<W>(wire_version, input)
    } else {
        decode_local::<F, T, W, V>(input, wire_version == V)
    }
}
/// Decode completely before replacing the destination.
pub fn deserialize_in_place_versioned<'de, F, T, const W: usize, const V: u32>(
    place: &mut T,
    input: &'de [u8],
    wire_version: u32,
) -> Result<(), VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    *place = deserialize_versioned::<F, T, W, V>(input, wire_version)?;
    Ok(())
}
fn frame_size<E>(payload: usize, width: usize) -> Result<usize, VersionError<E>> {
    validate_width(width)?;
    if width < 16 && (payload as u128) >= (1u128 << (width * 8)) {
        return Err(VersionError::LengthOverflow);
    }
    payload
        .checked_add(4 + width)
        .ok_or(VersionError::LengthOverflow)
}
/// Size of a versioned packet containing the local revision's ordinary payload.
pub fn pack_size_versioned<F, T, const W: usize, const V: u32>(
    value: &T,
    wire_version: u32,
) -> Result<usize, VersionError<Infallible>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    writing::<V, _>(wire_version, W)?;
    accepted::<F, V, _>(V)?;
    frame_size(size::<F, T, V, _>(value, W)?, W)
}
/// Write `[u32 LE actual version][W bytes LE payload length][ordinary payload]`.
pub fn pack_versioned<F, T, const W: usize, const V: u32>(
    value: &T,
    wire_version: u32,
    output: &mut [u8],
) -> Result<usize, VersionError<BufferExhausted>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    writing::<V, _>(wire_version, W)?;
    accepted::<F, V, _>(V)?;
    let payload = size::<F, T, V, _>(value, W)?;
    let total = frame_size(payload, W)?;
    if output.len() < total {
        return Err(VersionError::Codec(BufferExhausted));
    }
    let header = 4 + W;
    let written = encode::<F, T, V>(value, &mut output[header..total], W)?;
    if written != payload {
        return Err(VersionError::PayloadLength {
            expected: payload,
            actual: written,
        });
    }
    output[..4].copy_from_slice(&wire_version.to_le_bytes());
    output[4..header].copy_from_slice(&(payload as u128).to_le_bytes()[..W]);
    Ok(total)
}
fn frame<const W: usize, E>(input: &[u8]) -> Result<(u32, &[u8], usize), VersionError<E>> {
    validate_width(W)?;
    let header = 4 + W;
    if input.len() < header {
        return Err(VersionError::Truncated {
            needed: header,
            available: input.len(),
        });
    }
    let version = u32::from_le_bytes(input[..4].try_into().unwrap());
    let mut length = [0u8; 16];
    length[..W].copy_from_slice(&input[4..header]);
    let payload =
        usize::try_from(u128::from_le_bytes(length)).map_err(|_| VersionError::LengthOverflow)?;
    let total = payload
        .checked_add(header)
        .ok_or(VersionError::LengthOverflow)?;
    if input.len() < total {
        return Err(VersionError::Truncated {
            needed: total,
            available: input.len(),
        });
    }
    Ok((version, &input[header..total], total))
}
/// Decode one packet and return its entire framed length.
pub fn unpack_versioned<'de, F, T, const W: usize, const V: u32>(
    input: &'de [u8],
) -> Result<(T, usize), VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    let (wire, payload, consumed) = frame::<W, _>(input)?;
    Ok((
        deserialize_versioned::<F, T, W, V>(payload, wire)?,
        consumed,
    ))
}
/// Decode one packet completely before replacing the destination.
pub fn unpack_in_place_versioned<'de, F, T, const W: usize, const V: u32>(
    place: &mut T,
    input: &'de [u8],
) -> Result<usize, VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    let (value, consumed) = unpack_versioned::<F, T, W, V>(input)?;
    *place = value;
    Ok(consumed)
}

/// Size of a forward-compatible packet; uses the ordinary payload encoding.
pub fn pack_size_forward_compatible<F, T, const W: usize, const V: u32>(
    value: &T,
) -> Result<usize, VersionError<Infallible>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    pack_size_versioned::<F, T, W, V>(value, V)
}
/// Write the actual local revision using the ordinary payload encoding.
pub fn pack_forward_compatible<F, T, const W: usize, const V: u32>(
    value: &T,
    output: &mut [u8],
) -> Result<usize, VersionError<BufferExhausted>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    pack_versioned::<F, T, W, V>(value, V, output)
}
/// Decode an accepted local or future packet using the local formula.
pub fn unpack_forward_compatible<'de, F, T, const W: usize, const V: u32>(
    input: &'de [u8],
) -> Result<(T, usize), VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Deserialize<'de, F, V>,
{
    let (wire, payload, consumed) = frame::<W, _>(input)?;
    accepted::<F, V, _>(wire)?;
    if wire < V {
        return Err(VersionError::UndeclaredCompatibility {
            local_version: V,
            wire_version: wire,
        });
    }
    Ok((decode_local::<F, T, W, V>(payload, wire == V)?, consumed))
}
/// Decode completely before replacing the destination.
pub fn unpack_in_place_forward_compatible<'de, F, T, const W: usize, const V: u32>(
    place: &mut T,
    input: &'de [u8],
) -> Result<usize, VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Deserialize<'de, F, V>,
{
    let (value, consumed) = unpack_forward_compatible::<F, T, W, V>(input)?;
    *place = value;
    Ok(consumed)
}
/// Size of a packet readable through historical dispatch.
pub fn pack_size_backward_compatible<F, T, const W: usize, const V: u32>(
    value: &T,
) -> Result<usize, VersionError<Infallible>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    pack_size_versioned::<F, T, W, V>(value, V)
}
/// Write the local revision using the ordinary payload encoding.
pub fn pack_backward_compatible<F, T, const W: usize, const V: u32>(
    value: &T,
    output: &mut [u8],
) -> Result<usize, VersionError<BufferExhausted>>
where
    F: VersionedFormula<V> + ?Sized,
    T: Serialize<F, V>,
{
    pack_versioned::<F, T, W, V>(value, V, output)
}
/// Decode an accepted historical or local packet using its exact formula.
pub fn unpack_backward_compatible<'de, F, T, const W: usize, const V: u32>(
    input: &'de [u8],
) -> Result<(T, usize), VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    let (wire, payload, consumed) = frame::<W, _>(input)?;
    validate_backward_payload::<F, W, V>(wire, payload)?;
    let value = if wire == V {
        decode_local::<F, T, W, V>(payload, true)?
    } else {
        T::deserialize_backward::<W>(wire, payload)?
    };
    Ok((value, consumed))
}
/// Decode completely before replacing the destination.
pub fn unpack_in_place_backward_compatible<'de, F, T, const W: usize, const V: u32>(
    place: &mut T,
    input: &'de [u8],
) -> Result<usize, VersionError<DeserializeError>>
where
    F: VersionedFormula<V> + ?Sized,
    T: BackwardDeserialize<'de, F, V>,
{
    let (value, consumed) = unpack_backward_compatible::<F, T, W, V>(input)?;
    *place = value;
    Ok(consumed)
}

macro_rules! compatible_fixed_width {
    ($width:literal,$pack:ident,$size:ident,$unpack:ident,$in_place:ident,$decode:ident) => {
        pub fn $pack<F, T, const V: u32>(
            value: &T,
            output: &mut [u8],
        ) -> Result<usize, VersionError<BufferExhausted>>
        where
            F: VersionedFormula<V> + ?Sized,
            T: Serialize<F, V>,
        {
            super::$pack::<F, T, $width, V>(value, output)
        }
        pub fn $size<F, T, const V: u32>(value: &T) -> Result<usize, VersionError<Infallible>>
        where
            F: VersionedFormula<V> + ?Sized,
            T: Serialize<F, V>,
        {
            super::$size::<F, T, $width, V>(value)
        }
        pub fn $unpack<'de, F, T, const V: u32>(
            input: &'de [u8],
        ) -> Result<(T, usize), VersionError<DeserializeError>>
        where
            F: VersionedFormula<V> + ?Sized,
            T: $decode<'de, F, V>,
        {
            super::$unpack::<F, T, $width, V>(input)
        }
        pub fn $in_place<'de, F, T, const V: u32>(
            place: &mut T,
            input: &'de [u8],
        ) -> Result<usize, VersionError<DeserializeError>>
        where
            F: VersionedFormula<V> + ?Sized,
            T: $decode<'de, F, V>,
        {
            super::$in_place::<F, T, $width, V>(place, input)
        }
    };
}
macro_rules! fixed_width {
    ($name:ident,$width:literal) => {
        /// Runtime version APIs using this module's address/length width.
        pub mod $name {
            use super::*;
            compatible_fixed_width!(
                $width,
                pack_forward_compatible,
                pack_size_forward_compatible,
                unpack_forward_compatible,
                unpack_in_place_forward_compatible,
                Deserialize
            );
            compatible_fixed_width!(
                $width,
                pack_backward_compatible,
                pack_size_backward_compatible,
                unpack_backward_compatible,
                unpack_in_place_backward_compatible,
                BackwardDeserialize
            );
            pub fn serialize_versioned<F, T, const V: u32>(
                value: &T,
                wire: u32,
                output: &mut [u8],
            ) -> Result<usize, VersionError<BufferExhausted>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: Serialize<F, V>,
            {
                super::serialize_versioned::<F, T, $width, V>(value, wire, output)
            }
            pub fn serialized_size_versioned<F, T, const V: u32>(
                value: &T,
                wire: u32,
            ) -> Result<usize, VersionError<Infallible>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: Serialize<F, V>,
            {
                super::serialized_size_versioned::<F, T, $width, V>(value, wire)
            }
            pub fn deserialize_versioned<'de, F, T, const V: u32>(
                input: &'de [u8],
                wire: u32,
            ) -> Result<T, VersionError<DeserializeError>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: BackwardDeserialize<'de, F, V>,
            {
                super::deserialize_versioned::<F, T, $width, V>(input, wire)
            }
            pub fn deserialize_in_place_versioned<'de, F, T, const V: u32>(
                place: &mut T,
                input: &'de [u8],
                wire: u32,
            ) -> Result<(), VersionError<DeserializeError>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: BackwardDeserialize<'de, F, V>,
            {
                super::deserialize_in_place_versioned::<F, T, $width, V>(place, input, wire)
            }
            pub fn pack_versioned<F, T, const V: u32>(
                value: &T,
                wire: u32,
                output: &mut [u8],
            ) -> Result<usize, VersionError<BufferExhausted>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: Serialize<F, V>,
            {
                super::pack_versioned::<F, T, $width, V>(value, wire, output)
            }
            pub fn pack_size_versioned<F, T, const V: u32>(
                value: &T,
                wire: u32,
            ) -> Result<usize, VersionError<Infallible>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: Serialize<F, V>,
            {
                super::pack_size_versioned::<F, T, $width, V>(value, wire)
            }
            pub fn unpack_versioned<'de, F, T, const V: u32>(
                input: &'de [u8],
            ) -> Result<(T, usize), VersionError<DeserializeError>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: BackwardDeserialize<'de, F, V>,
            {
                super::unpack_versioned::<F, T, $width, V>(input)
            }
            pub fn unpack_in_place_versioned<'de, F, T, const V: u32>(
                place: &mut T,
                input: &'de [u8],
            ) -> Result<usize, VersionError<DeserializeError>>
            where
                F: VersionedFormula<V> + ?Sized,
                T: BackwardDeserialize<'de, F, V>,
            {
                super::unpack_in_place_versioned::<F, T, $width, V>(place, input)
            }
        }
    };
}
fixed_width!(small, 1);
fixed_width!(medium, 2);
fixed_width!(large, 4);
fixed_width!(huge, 8);
fixed_width!(humongous, 16);

macro_rules! builtin_version {
    ($($ty:ty),* $(,)?) => { $(
        impl VersionedFormula<0> for $ty {
            #[inline(always)]
            fn compatible_version(wire: u32) -> Option<u32> { if wire == 0 { Some(0) } else { None } }
        }
    )* };
}
builtin_version!(
    u8,
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128,
    f32,
    f64,
    bool,
    (),
    crate::Str,
    crate::Never
);

impl<E: crate::Element<0>> VersionedFormula<0> for Option<E> {
    #[inline(always)]
    fn compatible_version(wire: u32) -> Option<u32> {
        if wire == 0 { Some(0) } else { None }
    }
}
impl<E: crate::Element<0> + ?Sized, const MIN: usize, const MAX: usize> VersionedFormula<0>
    for crate::List<E, MIN, MAX>
{
    #[inline(always)]
    fn compatible_version(wire: u32) -> Option<u32> {
        if wire == 0 { Some(0) } else { None }
    }
}

macro_rules! exact_builtin_decode {
    ($($ty:ty),* $(,)?) => { $(
        impl<'de> BackwardDeserialize<'de,$ty,0> for $ty {
            fn deserialize_backward<const W:usize>(wire:u32,input:&'de[u8])->Result<Self,VersionError<DeserializeError>> {
                validate_backward_payload::<$ty,W,0>(wire,input)?;
                decode_local::<$ty,Self,W,0>(input,true)
            }
        }
    )* };
}
exact_builtin_decode!(
    u8,
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128,
    f32,
    f64,
    bool,
    ()
);

impl<'de, E: crate::Element<0>, T> BackwardDeserialize<'de, Option<E>, 0> for Option<T>
where
    Self: Deserialize<'de, Option<E>, 0>,
{
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        validate_backward_payload::<Option<E>, W, 0>(wire, input)?;
        decode_local::<Option<E>, Self, W, 0>(input, true)
    }
}
macro_rules! tuple_backward {
    (,) => {};
    ($($a:ident)*,$($b:ident)*) => {
        impl<'de,$($a:crate::Element<0>,)*$($b,)*> BackwardDeserialize<'de,($($a,)*),0> for ($($b,)*)
        where Self:Deserialize<'de,($($a,)*),0> {
            fn deserialize_backward<const W:usize>(wire:u32,input:&'de[u8])->Result<Self,VersionError<DeserializeError>> {
                validate_backward_payload::<($($a,)*),W,0>(wire,input)?;
                decode_local::<($($a,)*),Self,W,0>(input,true)
            }
        }
    };
}
for_tuple_2!(tuple_backward);

#[cfg(feature = "alloc")]
impl<'de, E: crate::Element<0> + ?Sized, T, const MIN: usize, const MAX: usize>
    BackwardDeserialize<'de, crate::List<E, MIN, MAX>, 0> for alloc::vec::Vec<T>
where
    Self: Deserialize<'de, crate::List<E, MIN, MAX>, 0>,
{
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        validate_backward_payload::<crate::List<E, MIN, MAX>, W, 0>(wire, input)?;
        decode_local::<crate::List<E, MIN, MAX>, Self, W, 0>(input, true)
    }
}
impl<'de, E: crate::Element<0> + ?Sized, T, const MIN: usize, const MAX: usize, const N: usize>
    BackwardDeserialize<'de, crate::List<E, MIN, MAX>, 0> for [T; N]
where
    Self: Deserialize<'de, crate::List<E, MIN, MAX>, 0>,
{
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        validate_backward_payload::<crate::List<E, MIN, MAX>, W, 0>(wire, input)?;
        decode_local::<crate::List<E, MIN, MAX>, Self, W, 0>(input, true)
    }
}
#[cfg(feature = "alloc")]
impl<'de> BackwardDeserialize<'de, crate::Str, 0> for alloc::string::String {
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        validate_backward_payload::<crate::Str, W, 0>(wire, input)?;
        decode_local::<crate::Str, Self, W, 0>(input, true)
    }
}
impl<'de> BackwardDeserialize<'de, crate::Str, 0> for &'de str {
    fn deserialize_backward<const W: usize>(
        wire: u32,
        input: &'de [u8],
    ) -> Result<Self, VersionError<DeserializeError>> {
        validate_backward_payload::<crate::Str, W, 0>(wire, input)?;
        decode_local::<crate::Str, Self, W, 0>(input, true)
    }
}
