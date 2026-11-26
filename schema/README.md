# Formula source verification

`alkahest-verify` compares trusted published source with current authored
definitions. It does not link the application, export snapshots, or attach
descriptions to `Formula`.

```text
cargo run -p alkahest-verify -- check published.rs current.rs
cargo run -p alkahest-verify -- check published.alk current.alk --format github
```

Inputs are individual UTF-8 Rust or `.alk` files, up to 32 MiB. Rust inputs
contain `Formula`/`Mixture` derives or their attribute forms; inline modules
provide qualified identities. Include every referenced formula definition in
the same input. Use fully qualified derive/builtin names and local child names.
The Rust and DSL paths use the same attribute grammar as the derive macros.
At most 4096 retained revisions per formula are supported by this offline tool.

The checker rejects changes to retained published revisions, including nested
definitions and child-version pins. Dropping history requires a current-version
bump. Physical field deletion must exclude every retained revision containing
that field. Variant introductions are immutable; variants may only be added.

Compatibility intervals may overlap or be disjoint. Their starts and ends
strictly increase independently. Once the generated minimum reaches the next
interval's start, the obsolete earlier declaration must be removed. Published
promises remain valid: overlapping rollover needs a retained compatible witness
against the trusted baseline, while a disjoint successor beyond the old ceiling
does not. No minimum-reader packet header is introduced.

Forward checks preserve each retained field's identity, order, selected child
version, and storage mode. Equal resolved definitions are accepted. Record
prefix extensions are supported for fixed trivial elements, and for records
whose existing indirect string keeps the root complex. `String` means
`Indirect<Str>` and `Vec<E>` means `Indirect<List<E>>`; direct and indirect
storage are distinct. Other complex extensions, nested version changes, and
enum tag additions fail conservatively even when a stronger proof might accept
them. The derive's compiled size checks can support more layouts than this
source checker.

Generic/conditional/recursive definitions, manual codecs, item macros, external
modules, imports, aliases, unresolved types, and inhabitation-dependent `Never`
tags are unsupported and produce errors. The checker does not expand Rust
macros or resolve an application's dependency graph. Supply authored definition
excerpts rather than claiming unsupported application code has been verified.

Backward ranges are checked as publication declarations. Compile the actual
application to verify generated historical `Deserialize` implementations and
`Default` bounds. An explicit `#[alkahest(default = expression)]` avoids a
`Default` bound. Source comparison cannot prove custom decoder totality,
fallible numeric conversions, or that a custom default expression succeeds.

Exit codes: `0` passed, `1` publication/compatibility violations, `2` invalid or
unsupported input. `--format text|json|github` controls reporting. The command
only reads source and never updates the baseline.
