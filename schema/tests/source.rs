use alkahest_verify::{Source, check};

fn source(text: &str) -> Source {
    Source::parse("input.rs", text).unwrap()
}
fn passes(old: &str, new: &str) -> bool {
    check(&source(old), &source(new)).unwrap().is_empty()
}

#[test]
fn immutable_child_pins_require_outer_bump() {
    let old = "#[derive(Formula)] #[alkahest(version=1)] struct Child{v:u8} #[derive(Formula)] struct Parent{v:Child}";
    let bad = "#[derive(Formula)] #[alkahest(version=1)] struct Child{v:u8} #[derive(Formula)] struct Parent{#[alkahest(1 in 0)] v:Child}";
    assert!(!passes(old, bad));
    let good = "#[derive(Formula)] #[alkahest(version=1)] struct Child{v:u8} #[derive(Formula)] #[alkahest(version=1)] struct Parent{#[alkahest(0 in 0,1 in 1)] v:Child}";
    assert!(passes(old, good));
}

#[test]
fn physical_deletion_excludes_field_history_and_bumps_current() {
    let old =
        "#[derive(Formula)] #[alkahest(version=1)] struct F{a:u8,#[alkahest(removed in 2)] old:u8}";
    assert!(!passes(
        old,
        "#[derive(Formula)] #[alkahest(version=2)] struct F{a:u8}"
    ));
    assert!(passes(
        old,
        "#[derive(Formula)] #[alkahest(versions=2..=2)] struct F{a:u8}"
    ));
    assert!(!passes(
        old,
        "#[derive(Formula)] #[alkahest(versions=1..=1)] struct F{a:u8}"
    ));
    let tombstone =
        "#[derive(Formula)] #[alkahest(version=2)] struct F{a:u8,#[alkahest(removed in 2)] old:u8}";
    assert!(passes(
        tombstone,
        "#[derive(Formula)] #[alkahest(versions=2..=3)] struct F{a:u8}"
    ));
}

#[test]
fn forward_fixed_record_extension_and_reorder() {
    let good = "#[derive(Formula)] #[alkahest(version=2,forward_compatible(0..=3))] struct F{a:u8,#[alkahest(added in 1)] b:u16,#[alkahest(added in 2)] c:u32}";
    assert!(passes(good, good));
    let bad = "#[derive(Formula)] #[alkahest(version=1,forward_compatible(0..=3))] struct F{#[alkahest(added in 1)] b:u16,a:u8}";
    assert!(!passes(bad, bad));
}

#[test]
fn future_promises_survive_overlap_pruning() {
    let old = "#[derive(Formula)] #[alkahest(version=7,forward_compatible(0..=10,5..=20))] struct F{a:u8}";
    let new =
        "#[derive(Formula)] #[alkahest(versions=5..=8,forward_compatible(5..=20))] struct F{a:u8}";
    assert!(passes(old, new));
    let changed =
        "#[derive(Formula)] #[alkahest(versions=8..=8,forward_compatible(5..=20))] struct F{b:u16}";
    assert!(!passes(old, changed));
    let withdrawn = "#[derive(Formula)] #[alkahest(versions=5..=8)] struct F{a:u8}";
    assert!(!passes(old, withdrawn));
}

#[test]
fn disjoint_ranges_allow_wire_break_after_expiry() {
    let old = "#[derive(Formula)] #[alkahest(version=2,forward_compatible(0..=3))] struct F{a:u8}";
    let new =
        "#[derive(Formula)] #[alkahest(versions=5..=6,forward_compatible(5..=9))] struct F{b:u32}";
    assert!(passes(old, new));
}

#[test]
fn stale_ranges_rejected_using_generated_minimum() {
    assert!(Source::parse("input.rs","#[derive(Formula)] #[alkahest(versions=5..=8,forward_compatible(0..=10,5..=20))] struct F{a:u8}").is_err());
}

#[test]
fn variants_only_added_and_new_tags_break_forward() {
    let old = "#[derive(Formula)] #[alkahest(version=1)] enum F{A,#[alkahest(added in 1)] B}";
    assert!(!passes(
        old,
        "#[derive(Formula)] #[alkahest(versions=2..=2)] enum F{A}"
    ));
    let future = "#[derive(Formula)] #[alkahest(version=1,forward_compatible(0..=2))] enum F{A,#[alkahest(added in 1)] B}";
    assert!(!passes(future, future));
}

#[test]
fn nested_definition_changes_detected() {
    let old = "#[derive(Formula)] struct Child{a:u8} #[derive(Formula)] struct Parent{c:Child}";
    let new = "#[derive(Formula)] struct Child{a:u16} #[derive(Formula)] struct Parent{c:Child}";
    let violations = check(&source(old), &source(new)).unwrap();
    assert!(violations.iter().any(|v| v.id == "Parent"));
}

#[test]
fn storage_aliases_remain_distinct() {
    assert!(!passes(
        "#[derive(Formula)] struct F{v:String}",
        "#[derive(Formula)] struct F{v:Str}"
    ));
    assert!(!passes(
        "#[derive(Formula)] struct F{v:Vec<u8>}",
        "#[derive(Formula)] struct F{v:List<u8>}"
    ));
    assert!(passes(
        "#[derive(Formula)] struct F{v:String}",
        "#[derive(Formula)] struct F{v:Indirect<Str>}"
    ));
}

#[test]
fn known_indirect_string_extension_keeps_complex_root() {
    let good = "#[derive(Formula)] #[alkahest(version=1,forward_compatible(0..=3))] struct F{text:String,#[alkahest(added in 1)] tail:u8}";
    assert!(passes(good, good));
    let bad = "#[derive(Formula)] #[alkahest(version=1,forward_compatible(0..=3))] struct F{a:u8,#[alkahest(added in 1)] text:String}";
    assert!(!passes(bad, bad));
}

#[test]
fn rust_and_alk_share_version_grammar_and_layout() {
    let rust = source(
        "#[derive(Formula)] #[alkahest(version(5))] struct Pair(u32,#[alkahest(added in 1,removed in 3)] Str);",
    );
    let alk = Source::parse(
        "input.alk",
        "@(version = 5) formula Pair = (u32, @(versions(0 in 1,! in 3)) string);",
    )
    .unwrap();
    assert!(check(&rust, &alk).unwrap().is_empty());
    let nested = Source::parse(
        "input.alk",
        "formula Child = (u8); formula Parent = (Child);",
    )
    .unwrap();
    assert!(check(&nested, &nested).unwrap().is_empty());
}

#[test]
fn attributes_and_inline_modules_are_supported() {
    let input =
        "mod m{#[alkahest::alkahest(Formula,version=2)] #[alkahest(versions=1..)] struct F{a:u8}}";
    assert!(passes(input, input));
}

#[test]
fn aliases_shadowing_unresolved_and_manual_code_fail_closed() {
    for input in [
        "use custom::Thing as String; #[derive(Formula)] struct F{v:String}",
        "type Alias=u8; #[derive(Formula)] struct F{v:Alias}",
        "#[derive(Formula)] struct String{v:u16} #[derive(Formula)] struct F{v:String}",
        "#[derive(Formula)] struct r#String{v:u16} #[derive(Formula)] struct F{v:String}",
        "#[derive(Formula)] struct F{v:custom::Option<u8>}",
        "#[derive(Formula)] struct F{v:Unknown}",
        "#[derive(Formula)] struct F<T>{v:T}",
        "#[derive(Formula)] struct F{v:u8} impl Formula for F{}",
        "#[derive(Formula)] struct F{#[cfg(feature=\"x\")] v:u8}",
    ] {
        assert!(Source::parse("input.rs", input).is_err(), "{input}");
    }
}

#[test]
fn source_model_rejects_unsupported_nested_extension() {
    let input = "#[derive(Formula)] #[alkahest(version=1)] struct Child{a:u8,#[alkahest(added in 1)] b:u8} #[derive(Formula)] #[alkahest(version=1,forward_compatible(0..=2))] struct Parent{#[alkahest(0 in 0,1 in 1)] c:Child}";
    assert!(!passes(input, input));
}
