use alkahest_parse::{ElementKind, Formula, Span, Variant, parse_module};

#[test]
fn formula_and_tuple_field_prefixes_parse() {
    let module = parse_module(
        "@(version = 5) formula Pair = (u32, @(added in 1, removed in 3) string);".into(),
    )
    .unwrap();
    assert_eq!(
        module.definitions[0].annotations[0].arguments.as_ref(),
        "version = 5"
    );
    let Formula::Tuple(tuple) = &module.definitions[0].formula else {
        panic!("tuple")
    };
    assert!(tuple.elements[0].annotations.is_empty());
    assert_eq!(
        tuple.elements[1].annotations[0].arguments.as_ref(),
        "added in 1, removed in 3"
    );
}

#[test]
fn repeated_named_field_prefixes_retain_source_order() {
    let module = parse_module(
        "@(version(9)) @(versions = 2..=9) formula Record a = {
            @(added in 2) @(versions(1 in 5, 2 in 7)) value: @(removed in 9) a,
        };"
        .into(),
    )
    .unwrap();
    let definition = &module.definitions[0];
    assert_eq!(definition.generics[0].as_str(), "a");
    assert_eq!(definition.annotations.len(), 2);
    let Formula::Record(record) = &definition.formula else {
        panic!("record")
    };
    let arguments = record.fields[0]
        .element
        .annotations
        .iter()
        .map(|annotation| annotation.arguments.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(
        arguments,
        ["added in 2", "versions(1 in 5, 2 in 7)", "removed in 9"]
    );
}

#[test]
fn variant_and_payload_annotations_are_separate() {
    let module = parse_module(
        "@(version = 5) formula Event =
            | Existing
            | @(added in 2) Tuple(@(added in 3) u32)
            @(added in 4) | Record { @(removed in 5) old: u8, current: u16 };"
            .into(),
    )
    .unwrap();
    let Formula::Variants(variants) = &module.definitions[0].formula else {
        panic!("variants")
    };
    assert!(variants.0[0].annotations.is_empty());
    assert_eq!(
        variants.0[1].annotations[0].arguments.as_ref(),
        "added in 2"
    );
    let Variant::Tuple(tuple) = &variants.0[1].variant else {
        panic!("tuple")
    };
    assert_eq!(
        tuple.elements[0].annotations[0].arguments.as_ref(),
        "added in 3"
    );
    assert_eq!(
        variants.0[2].annotations[0].arguments.as_ref(),
        "added in 4"
    );
    let Variant::Record(record) = &variants.0[2].variant else {
        panic!("record")
    };
    assert_eq!(
        record.fields[0].element.annotations[0].arguments.as_ref(),
        "removed in 5"
    );
}

#[test]
fn unit_formulas_and_unannotated_sources_remain_usable() {
    let module = parse_module(
        "formula Empty; @(version(5)) formula History; formula Pair = (u8, u16);".into(),
    )
    .unwrap();
    assert!(module.definitions[0].annotations.is_empty());
    assert!(matches!(module.definitions[1].formula, Formula::Unit));
    assert_eq!(
        module.definitions[1].annotations[0].arguments.as_ref(),
        "version(5)"
    );
    assert!(module.definitions[2].annotations.is_empty());
}

#[test]
fn annotation_source_and_utf8_byte_spans_are_exact() {
    let prefix = "// αβ\n";
    let arguments = r##" /* ) [ */ version(5), text = ")]}", character = '(', lifetime = 'static,
        raw = r#") }]"#, nested = /* /* ) */ ] */ 2 "##;
    let source = format!("{prefix}@({arguments}) formula Foo;");
    let module = parse_module(source.clone()).unwrap();
    let annotation = &module.definitions[0].annotations[0];
    assert_eq!(annotation.arguments.as_ref(), arguments);
    assert_eq!(
        annotation.span,
        Span::new(prefix.len(), prefix.len() + arguments.len() + 3)
    );
    assert_eq!(
        &source[annotation.span.start..annotation.span.end],
        format!("@({arguments})")
    );
}

#[test]
fn delimiters_in_line_comments_and_escaped_literals_are_ignored() {
    let arguments = "version(5), // )]}\n text = \"escaped \\\" )\", character = '\\''";
    let module = parse_module(format!("@({arguments}) formula Foo;")).unwrap();
    assert_eq!(
        module.definitions[0].annotations[0].arguments.as_ref(),
        arguments
    );
}

#[test]
fn nested_element_annotations_are_preserved_for_generator_validation() {
    let module =
        parse_module("formula Nested = (?@(added in 2) u8, [@(removed in 3) u16]);".into())
            .unwrap();
    let Formula::Tuple(tuple) = &module.definitions[0].formula else {
        panic!("tuple")
    };
    let ElementKind::Option(optional) = &tuple.elements[0].kind else {
        panic!("option")
    };
    assert_eq!(optional.annotations[0].arguments.as_ref(), "added in 2");
    let ElementKind::List(list) = &tuple.elements[1].kind else {
        panic!("list")
    };
    assert_eq!(
        list.element.annotations[0].arguments.as_ref(),
        "removed in 3"
    );
}

#[test]
fn malformed_annotations_and_unsupported_positions_return_errors() {
    for source in [
        "@version(5) formula Foo;",
        "@[version = 5] formula Foo;",
        "@(version = 5] formula Foo;",
        "@(version = 5) import Other;",
        "@(version = 5)",
        "formula Foo @(version = 5);",
        "formula Foo = { value: u8 @(added in 2) };",
        "@(text = \"unclosed) formula Foo;",
        "@(version = /* unclosed) formula Foo;",
    ] {
        assert!(parse_module(source.into()).is_err(), "{source}");
    }
}
