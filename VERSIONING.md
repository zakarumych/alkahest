# Explicit formula versions

Design reference for future implementation. The APIs, syntax and tools below
describe the proposed versioning contract. The current library uses unversioned
formulas and codecs.

`Formula<VERSION>`, `Serialize<F, VERSION>` and
`Deserialize<'de, F, VERSION>` select a wire contract at compile time. The
version is a `u32`, with `0` as the default. `Element`, `AsFormula`, `Mixture`
and `Component` carry the same parameter. A formula may implement more than
one version; each implementation supplies its own sizes and codecs.

The local codec version is a compile-time parameter. A received outer version
comes from a packet header or side channel. An accepted older version selects
its exact historical `Formula<V>` implementation; an accepted newer version
selects the local/latest implementation. Fields carry no version tags or generic
byte lengths. Static types, selected child versions and marker encodings
determine which bytes belong to each element.

## Deriving formula history

One declaration implements an inclusive range of versions of the same formula
type. With no item annotation, `Formula` implements only version `0`.
`#[alkahest(version = X)]` implements every version in `0..=X`.
Use `#[alkahest(versions = Y..=X)]` to retain only `Y..=X`. This is equivalent
to `#[alkahest(version = X)]` plus `#[alkahest(versions = Y..)]`, including
when these appear in separate attributes. The range end is the current version.
An open-ended range requires an explicit current `version`.

```rust
use alkahest::{Formula, Serialize, Deserialize};

#[derive(Formula, Serialize, Deserialize)]
#[alkahest(version = 1)]
struct Position {
    x: f32,
    y: f32,
}

#[derive(Formula, Serialize, Deserialize)]
#[alkahest(version = 2)]
struct Entity {
    id: u64,
    #[alkahest(0 in 0, 1 in 2)]
    position: Position,
}
```

Each field has a timeline. A mapping `X in Y` selects field version `X`
starting at outer version `Y`, until the next mapping. Before its first numeric
mapping, the field is absent. Missing annotations select field version **0**
for every outer version. Numeric field versions and outer thresholds must each
be strictly ascending. Mappings may span multiple attributes; entries are
assembled in source order.

`added in X` is shorthand for `0 in X`. `removed in X` is shorthand for
`! in X`, and removal must be the last entry. A removal-only annotation keeps
field version `0` before its removal threshold. For example:

```rust
# use alkahest::Formula;
#[derive(Formula)]
#[alkahest(version = 5)]
struct History {
    always: u8,
    #[alkahest(added in 1)]
    introduced: u32,
    #[alkahest(removed in 3)]
    obsolete: u16,
}
```

This declaration retains the older layouts containing `obsolete`. Physically
deleting that Rust field requires excluding all formula versions before its
removal: use `versions = 3..=5` here. Published revisions in the retained range
must remain unchanged, and dropping published history requires advancing the
current version. The source verifier checks these requirements against trusted baseline source. Changing a field-version mapping also requires an outer
formula version bump; parent and child version numbers are independent.

Tuple fields and enum payload fields use the same timelines. Enum variants
have no independent versions and may only be introduced with `added in X`.
Absent variants are excluded before calculating that revision's discriminants
and layouts.

Built-in scalar formulas, strings, lists, tuples, options, and their element
aliases implement only version **0**. Built-in containers select version **0**
for their elements. `Indirect<F>` selects the explicitly requested version of
`F`; it controls placement without introducing another formula version.
Every child version needed by the requested range must be implemented.

## Formula files

`.alk` files use prefix `@(expr)` annotations with the same contents as Rust
`#[alkahest(expr)]`. Place an annotation before its formula, field, tuple
element, or variant. Repeated annotations combine in source order.
`version(5)` is equivalent to `version = 5`; field mappings can be written
as `versions(1 in 5, 2 in 7, ! in 9)` or as flat entries.

```text
@(version = 5) // Equivalent to @(version(5)).
formula Pair = (u32, @(added in 1, removed in 3) string);

@(version(3))
formula Event =
    | Existing
    | @(added in 2) New { @(added in 3) value: u16 };
```

`Pair` implements versions `0..=5`. Its string exists in versions `1` and
`2`; the Rust formula declaration retains both fields so those older layouts
can still be generated. As with Rust formulas, select a lower `versions`
bound before physically deleting a field needed by older history.

Formula files generate the Rust formula type once and use the same history
generator as Rust derives. They do not generate data codecs automatically.
Annotations on a whole field can select its child version or presence;
annotations inside a built-in list, option, or inline tuple are unsupported
and produce a diagnostic. Use a named formula for independently versioned
nested structure.

## Selecting codecs and backward defaults

`Serialize` derives implement the selected local version, the item range end.
`Deserialize` normally implements that local version too. With a
`backward_compatible(...)` declaration containing the local version, it also
generates each retained historical codec sharing one declared interval with
that local version. Each codec reads the actual historical field layout and
constructs the current Rust object. It never labels current bytes as an older
revision.

A field missing from an enabled backward revision is constructed with
`Default::default()`, or with an explicit data-field expression:

```rust
# use alkahest::Mixture;
#[derive(Mixture)]
#[alkahest(version = 2, backward_compatible(0..=2))]
struct Message {
    id: u64,
    #[alkahest(added in 1, default = String::from("untitled"))]
    title: String,
    #[alkahest(added in 2)]
    enabled: bool,
}
```

Default expressions are evaluated lazily, only when that selected historical
revision omits the field. A present field is always decoded; its default
expression is never called. An explicit expression does not require the
field's type to implement `Default`. The same rules apply to retained Rust
fields marked removed from a formula. Inactive enum variants are never
constructed and impose no field default requirements. Ordinary local decoding
without a backward declaration still rejects absent declared fields unless
they carry explicit defaults.

For separate data and formula types, use
`#[alkahest(FormulaType, version = 2)]` on the data type's codec derives.
A data type with `versions = MIN..=LOCAL` requests an actual decoder for every
version in that range and a finite `BackwardDeserialize` dispatcher. It must
contain all formula fields present in each requested revision, in wire order;
full-object tuple data uses the formula declaration's source positions. Put
`default = expression` on the data field, not a `.alk` marker field such as
`Str`. Child version mappings and compatibility declarations remain on the
formula. Runtime backward reads still require the formula's policy.

Generated historical decoders establish codec availability and field/default
construction. They cannot prove that arbitrary manual decoders accept every
valid value, that a narrowing data representation is lossless, or that a custom
default expression succeeds. Those remain semantic obligations of the
implementation. For example, an available fallible integer narrowing decoder
is not evidence that every value of the wider formula can be represented.

Formula files generate wire marker types without data codecs; they reject
default expressions and require those expressions on the separate data type.
Self-serialization can omit fields absent at its selected revision. The
attribute macro accepts the same configuration as derives.

## Declaring compatibility

`forward_compatible(A..=B, C..=D)` and
`backward_compatible(A..=B, C..=D)` declare directional promises between
versions within each inclusive interval. Interval starts and ends must each
increase strictly; intervals may overlap or be disjoint. Sharing overlapping
intervals does not merge them into a larger promise. Once the generated
formula minimum reaches a following interval's start, remove the obsolete
leading interval.

Declarations do not replace wire-layout verification or establish the semantic
totality of a manual codec. Published wire revisions and their promises are
immutable. Pruning an interval from a newer build cannot withdraw the promise
made by an older published reader: a version-0 reader promised versions
`0..=10` must still read published version-7 bytes even after a later build
raises its minimum to 5. No compatibility floor is written into packets.

## Receiving a version

`Formula<V>` contains only layout sizes and inhabitation. There are no runtime
schemas, schema callbacks, revision tables or compatibility range arrays.
The derive emits a separate `VersionedFormula<LOCAL>` implementation whose
`compatible_version(wire)` method contains direct version comparisons:

- The local version selects `Some(LOCAL)`.
- An older version covered by one backward interval and retained by the formula
  selects `Some(wire)`.
- A newer version covered by one forward interval selects `Some(LOCAL)`.
- Any other version selects `None`.

`deserialize_versioned(input, wire)` accepts a version supplied separately.
`unpack_versioned(input)` obtains the same number from the packet header.
Both use the same selection and ordinary payload encoding. Their trailing const
parameter identifies the latest/local codec version for that reader.

Accepted historical reads call the generated finite `BackwardDeserialize`
dispatcher, which selects the actual `Deserialize<'de, F, V>` implementation.
They do not reinterpret old bytes with the current formula. Current and accepted
future reads use the local/latest decoder. Generic receive functions require
`F: VersionedFormula<LOCAL>` and `T: BackwardDeserialize<'de, F, LOCAL>`.
Separate data types must request the required historical codec range explicitly.

The fixed-width modules expose the same operations; `manual_size` accepts an
address width from 1 through 16. Input for bare decoding is the payload alone.
Exact-sized historical and local payloads reject extra bytes; accepted future
payloads may contain the verified extension. In-place reads complete decoding
before replacing their destination. Unsupported versions are rejected before
any decoder runs or destination changes.

## Versioned packets

`pack_versioned(value, wire_version, output)` writes:

```text
[4-byte little-endian actual outer wire version]
[SIZE_BYTES-byte little-endian payload length]
[ordinary payload]
```

The requested version must equal the local serializer's version. To write an
older version, select its actual serializer at compile time; relabeling current
bytes is rejected before touching output. The payload length excludes the
header, and indirect addresses are relative to the payload. There are no child
version tags, per-field lengths or minimum-reader values.

`unpack_versioned` returns `(value, consumed)`, so packets may be concatenated.
The forward and backward convenience packet APIs use this identical encoding.
Forward reads accept only equal/newer versions and need only the local decoder;
backward reads accept only equal/older versions and dispatch historical codecs.
Neither API defines a separate payload profile.

## Verification over definitions

Compatibility is declared in source and verified over formula definitions.
The derive checks retained forward reader/writer pairs without building runtime
schemas. Its conservative proof requires:

- Every existing field remains in the same prefix position, with the same field
  identity, type and selected child version. Nested changes needing a separate
  wire proof are rejected.
- Extensions preserve the root's trivial versus complex encoding mode for every
  supported address width. Appending an indirect field to a trivial root fails
  this requirement.
- The previous last field has exact stack size. Becoming a nonfinal field must
  not change its padding or consume bytes belonging to the extension.
- An inhabited writer cannot extend an uninhabited reader.
- Enum variants, payload fields and child selections remain unchanged under the
  conservative forward check; new emitted tags require a proof this check does
  not provide.

Generated unit constants perform the size and inhabitation checks. Version
selection and checked versioned writes instantiate these checks; no field
metadata or compatibility interval tables are stored in the application.
Unverified changes produce diagnostics rather than automatic compatibility.
Backward derives additionally require actual historical codecs and the missing
field defaults described above. Availability does not prove arbitrary manual
codec totality or lossless narrowing.

Published revisions and promises remain immutable after older implementations
are pruned from current source. Verification against trusted baseline source
must preserve retained histories and published promises. Source verification
runs separately from the initial receive-version comparison; receiving bytes
never traverses a schema graph.

When replacing a published forward interval with an overlapping successor,
each published reader in the old interval needs a retained compatible writer
in the overlap. A disjoint successor above the old interval needs no such
witness.

## Explicit codec entry points

Unsuffixed codec entry points select version 0. The `_at_version` operations
select the exact formula and codec through their trailing const parameter.
They perform no runtime compatibility check and require no version-selection
trait. Their raw payloads carry no outer version tag. Callers must already know
the exact version, payload extent and address width. Lazy decoding and lower
serializer/deserializer operations retain explicit const version parameters.
