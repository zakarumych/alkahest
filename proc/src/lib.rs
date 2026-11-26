use proc_macro::TokenStream;

use crate::args::TypeArgs;

extern crate proc_macro;

mod alk;
mod args;
mod deserialize;
mod formula;
mod include;
mod mixture;
mod module;
mod serialize;

/// Derives `Formula` implementation for the annotated type.
#[proc_macro_derive(Formula, attributes(alkahest))]
pub fn formula(item: TokenStream) -> TokenStream {
    formula::derive(item)
}

/// Derives `Serialize` implementation for the annotated type.
/// Attribute `#[alkahest(FormulaType))]` specifies to implement `Serialize<FormulaType>`.
/// Otherwise implements `Serialize<Self>`.
#[proc_macro_derive(Serialize, attributes(alkahest))]
pub fn serialize(item: TokenStream) -> TokenStream {
    serialize::derive(item)
}

/// Derives `Deserialize` implementation for the annotated type.
/// Attribute `#[alkahest(FormulaType))]` specifies to implement `Deserialize<FormulaType>`.
/// Otherwise implements `Deserialize<Self>`.
#[proc_macro_derive(Deserialize, attributes(alkahest))]
pub fn deserialize(item: TokenStream) -> TokenStream {
    deserialize::derive(item)
}

/// Derives `Mixture` implementation for the annotated type.
/// Mixture is a combination of `Formula`, `Serialize<Self>` and `Deserialize<Self>`.
#[proc_macro_derive(Mixture, attributes(alkahest))]
pub fn mixture(item: TokenStream) -> TokenStream {
    mixture::derive(item)
}

/// Includes formulas from a `.alk` file as specified in the input token stream.
#[proc_macro]
pub fn include_formulas(item: TokenStream) -> TokenStream {
    let path = syn::parse_macro_input!(item as syn::LitStr);
    include::include_formulas(path)
}

/// Proc-attribute with richer syntax than derive macros.
///
/// When applied to a module, expands to the generated module with formulas from a `.alk` file.
/// Usage:
///   `#[alkahest(path = "path/to/module.alk")] mod my_module {}`
///   `#[alkahest] mod my_module {}` // uses `my_module.alk`
///
/// When applied to a type definition, works like derive macro.
/// The difference is how arguments to derive macros are specified.
///
/// `#[alkahest(Formula)]` is equivalent to `#[derive(Formula)]`
/// `#[alkahest(Serialize<FormulaType>)]` is equivalent to `#[derive(Serialize)]#[alkahest(FormulaType)]`
/// `#[alkahest(Deserialize<FormulaType>)]` is equivalent to `#[derive(Deserialize)]#[alkahest<FormulaType>]`
/// `#[alkahest(Mixture)]` is equivalent to `#[derive(Mixture)]`
///
/// Any of `Formula`, `Serialize`, `Deserialize` and `Mixture` can be followed by where clause.
///
/// `#[alkahest(Formula where A: Formula)]`
///
/// `Serialize` and `Deserialize` can be prefixed with `for` to specify additional generic parameters not present on the type.
///
/// ```
/// #[alkahest(Formula)]
/// struct GenericFormula<T> {}
///
/// #[alkahest(for<A: Formula> Serialize<GenericFormula<A>> where T: Serialize<A>)]
/// struct GenericStruct<T> {}
/// ```
#[proc_macro_attribute]
pub fn alkahest(attr: TokenStream, item: TokenStream) -> TokenStream {
    if let Ok(item) = syn::parse::<module::ModuleItem>(item.clone()) {
        // return item;
        return module::alkahest(attr, item);
    }

    if let Ok(input) = syn::parse::<syn::DeriveInput>(item.clone()) {
        return type_alkahest(attr, input);
    }

    syn::Error::new_spanned(
        proc_macro2::TokenStream::from(item),
        "the #[alkahest] attribute can only be applied to modules or type definitions",
    )
    .to_compile_error()
    .into()
}

fn type_alkahest(attr: TokenStream, input: syn::DeriveInput) -> TokenStream {
    match type_alkahest_impl(attr.into(), input) {
        Ok(tokens) => tokens.into(),
        Err(err) => proc_macro::TokenStream::from(err.to_compile_error()),
    }
}

fn is_item_configuration(attribute: &syn::Attribute) -> bool {
    if !attribute.path().is_ident("alkahest") {
        return false;
    }
    let syn::Meta::List(list) = &attribute.meta else {
        return false;
    };
    matches!(list.tokens.clone().into_iter().next(), Some(proc_macro2::TokenTree::Ident(name)) if name == "version" || name == "versions" || name == "forward_compatible" || name == "backward_compatible" || name == "where")
}

fn has_pending_consumer(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        if attribute.path().is_ident("derive") {
            let paths = attribute.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            );
            return paths.is_ok_and(|paths| {
                paths.iter().any(|path| {
                    path.segments.last().is_some_and(|segment| {
                        matches!(segment.ident.to_string().as_str(), "Formula" | "Serialize" | "Deserialize" | "Mixture")
                    })
                })
            });
        }
        if attribute.path().segments.last().is_none_or(|segment| segment.ident != "alkahest")
            || is_item_configuration(attribute)
        {
            return false;
        }
        let syn::Meta::List(list) = &attribute.meta else {
            return false;
        };
        matches!(list.tokens.clone().into_iter().next(), Some(proc_macro2::TokenTree::Ident(name)) if name == "Formula" || name == "Serialize" || name == "Deserialize" || name == "Mixture" || name == "for")
    })
}

fn append_arguments(
    target: &mut proc_macro2::TokenStream,
    tokens: impl IntoIterator<Item = proc_macro2::TokenTree>,
) {
    let mut tokens: Vec<_> = tokens.into_iter().collect();
    if matches!(tokens.last(), Some(proc_macro2::TokenTree::Punct(punct)) if punct.as_char() == ',')
    {
        tokens.pop();
    }
    if !tokens.is_empty() {
        if !target.is_empty() {
            target.extend(quote::quote!(,));
        }
        target.extend(tokens);
    }
}

fn merge_type_arguments(
    invocation: proc_macro2::TokenStream,
    configurations: &[syn::Attribute],
) -> syn::Result<proc_macro2::TokenStream> {
    let mut head = proc_macro2::TokenStream::new();
    let mut predicates = proc_macro2::TokenStream::new();
    let mut where_token = None;
    let mut streams = vec![invocation];
    for attribute in configurations {
        streams.push(attribute.parse_args::<proc_macro2::TokenStream>()?);
    }
    for stream in streams {
        let mut before_where = Vec::new();
        let mut after_where = Vec::new();
        let mut in_where = false;
        for token in stream {
            if matches!(&token, proc_macro2::TokenTree::Ident(name) if name == "where") {
                where_token.get_or_insert(token);
                in_where = true;
            } else if in_where {
                after_where.push(token);
            } else {
                before_where.push(token);
            }
        }
        append_arguments(&mut head, before_where);
        append_arguments(&mut predicates, after_where);
    }
    if let Some(where_token) = where_token {
        head.extend([where_token]);
        head.extend(predicates);
    }
    Ok(head)
}

fn strip_timeline_annotations(data: &mut syn::Data) {
    match data {
        syn::Data::Struct(data) => {
            for field in &mut data.fields {
                field
                    .attrs
                    .retain(|attribute| !attribute.path().is_ident("alkahest"));
            }
        }
        syn::Data::Enum(data) => {
            for variant in &mut data.variants {
                variant
                    .attrs
                    .retain(|attribute| !attribute.path().is_ident("alkahest"));
                for field in &mut variant.fields {
                    field
                        .attrs
                        .retain(|attribute| !attribute.path().is_ident("alkahest"));
                }
            }
        }
        syn::Data::Union(_) => {}
    }
}

fn type_alkahest_impl(
    attr: proc_macro2::TokenStream,
    input: syn::DeriveInput,
) -> syn::Result<proc_macro2::TokenStream> {
    let configurations: Vec<_> = input
        .attrs
        .iter()
        .filter(|attribute| is_item_configuration(attribute))
        .cloned()
        .collect();
    let args = syn::parse2::<args::TypeArgs>(merge_type_arguments(attr, &configurations)?)?;
    let pending = has_pending_consumer(&input.attrs);
    let mut output = input.clone();
    output
        .attrs
        .retain(|attribute| !is_item_configuration(attribute));
    if pending {
        output.attrs.extend(configurations);
    } else {
        strip_timeline_annotations(&mut output.data);
    }
    let mut tokens = quote::quote! { #output };
    match args {
        TypeArgs::Formula(args) => tokens.extend(formula::derive_impl(input, args)?),
        TypeArgs::Serialize(args) => tokens.extend(serialize::derive_impl(input, args)?),
        TypeArgs::Deserialize(args) => tokens.extend(deserialize::derive_impl(input, args)?),
        TypeArgs::Mixture(args) => tokens.extend(mixture::derive_impl(input, args)?),
    }
    Ok(tokens)
}

#[cfg(test)]
mod attribute_tests {
    use super::*;

    fn definition(output: proc_macro2::TokenStream) -> syn::DeriveInput {
        let parser = |input: syn::parse::ParseStream| {
            let definition = input.parse::<syn::DeriveInput>()?;
            let _remaining = input.parse::<proc_macro2::TokenStream>()?;
            Ok(definition)
        };
        syn::parse::Parser::parse2(parser, output).unwrap()
    }

    fn field_attributes(input: &syn::DeriveInput) -> usize {
        let syn::Data::Struct(data) = &input.data else {
            panic!("struct expected")
        };
        data.fields
            .iter()
            .map(|field| {
                field
                    .attrs
                    .iter()
                    .filter(|attribute| attribute.path().is_ident("alkahest"))
                    .count()
            })
            .sum()
    }

    #[test]
    fn split_item_configuration_resolves_before_parsing_invocation() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(version = 3,)]
            struct Wire { byte: u8 }
        };
        let output = type_alkahest_impl(quote::quote!(Formula, versions = 1..,), input).unwrap();
        let generated = output.to_string();
        assert!(generated.contains("Formula < 1u32 >"));
        assert!(generated.contains("Formula < 3u32 >"));
        assert!(!generated.contains("Formula < 0u32 >"));
        assert!(definition(output).attrs.is_empty());
    }

    #[test]
    fn pending_attribute_consumers_keep_timelines_and_follow_shared_config() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(version = 2)]
            #[alkahest::alkahest(Serialize<Self>)]
            struct Wire { #[alkahest(removed in 2)] old: u8, byte: u8 }
        };
        let first = definition(type_alkahest_impl(quote::quote!(Formula), input).unwrap());
        assert_eq!(field_attributes(&first), 1);
        assert!(first.attrs[0].path().segments.len() == 2);
        assert!(is_item_configuration(&first.attrs[1]));
        let mut next = first;
        next.attrs.remove(0);
        let last = definition(type_alkahest_impl(quote::quote!(Serialize<Self>), next).unwrap());
        assert_eq!(field_attributes(&last), 0);
        assert!(last.attrs.is_empty());
    }

    #[test]
    fn pending_derives_keep_field_and_variant_introductions() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[derive(alkahest::Serialize, alkahest::Deserialize)]
            #[alkahest(version = 2)]
            enum Wire { Base, #[alkahest(added in 2)] Added(#[alkahest(added in 2)] u8) }
        };
        let output = definition(type_alkahest_impl(quote::quote!(Formula), input).unwrap());
        let syn::Data::Enum(data) = output.data else {
            panic!("enum expected")
        };
        assert!(has_pending_consumer(&output.attrs));
        assert_eq!(data.variants[1].attrs.len(), 1);
        assert_eq!(
            data.variants[1].fields.iter().next().unwrap().attrs.len(),
            1
        );
        assert!(output.attrs.iter().any(is_item_configuration));
    }

    #[test]
    fn pending_unqualified_type_macro_is_not_item_configuration() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(Serialize<Self>, version = 2)]
            struct Wire { #[alkahest(removed in 2)] old: u8, byte: u8 }
        };
        let output =
            definition(type_alkahest_impl(quote::quote!(Formula, version = 2), input).unwrap());
        assert_eq!(field_attributes(&output), 1);
        assert_eq!(output.attrs.len(), 1);
        assert!(!is_item_configuration(&output.attrs[0]));
    }

    #[test]
    fn pending_consumer_requires_its_own_or_shared_upper_bound() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest::alkahest(Serialize<Self>)]
            #[alkahest(versions = 2..)]
            struct Wire { byte: u8 }
        };
        let mut next =
            definition(type_alkahest_impl(quote::quote!(Formula, version = 3), input).unwrap());
        next.attrs.remove(0);
        let error = type_alkahest_impl(quote::quote!(Serialize<Self>), next).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("an open versions range requires version = CURRENT")
        );
    }

    #[test]
    fn split_where_clauses_merge_with_version_options() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(versions = 1..,)]
            #[alkahest(where T: Clone,)]
            struct Wire<T> { value: T }
        };
        let configurations: Vec<_> = input
            .attrs
            .iter()
            .filter(|attribute| is_item_configuration(attribute))
            .cloned()
            .collect();
        let args: TypeArgs = syn::parse2(
            merge_type_arguments(
                quote::quote!(Formula, version = 2 where T: Copy,),
                &configurations,
            )
            .unwrap(),
        )
        .unwrap();
        let TypeArgs::Formula(args) = args else {
            panic!("formula expected")
        };
        assert_eq!(
            args::formula_versions(&args.version, &args.versions).unwrap(),
            args::FormulaVersionRange { start: 1, end: 2 }
        );
        assert_eq!(args.where_clause.unwrap().predicates.len(), 2);
    }
}
