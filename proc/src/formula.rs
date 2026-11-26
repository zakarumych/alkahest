use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream};
use quote::{ToTokens, TokenStreamExt};
use syn::punctuated::Punctuated;

use crate::args::{FormulaArgs, FormulaDeriveArgs};

struct SizeFields<'a>(&'a syn::Generics);

impl ToTokens for SizeFields<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        if self.0.type_params().next().is_none() {
            return;
        }

        tokens.append(Group::new(Delimiter::Parenthesis, {
            let mut tokens = TokenStream::new();

            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Joint));
            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Alone));
            tokens.append(Ident::new("alkahest", Span::call_site()));
            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Joint));
            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Alone));
            tokens.append(Ident::new("private", Span::call_site()));
            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Joint));
            tokens.append(proc_macro2::Punct::new(':', proc_macro2::Spacing::Alone));
            tokens.append(Ident::new("PhantomData", Span::call_site()));

            self.0.lt_token.to_tokens(&mut tokens);

            tokens.append(Group::new(Delimiter::Parenthesis, {
                let mut tokens = TokenStream::new();
                for param in self.0.params.pairs() {
                    if let syn::GenericParam::Type(ty_param) = param.value() {
                        ty_param.ident.to_tokens(&mut tokens);
                        param.punct().to_tokens(&mut tokens);
                    }
                }
                tokens
            }));

            self.0.gt_token.to_tokens(&mut tokens);

            tokens
        }));
    }
}

fn make_formula_generics(
    generics: &syn::Generics,
    generate_type_definition: bool,
) -> syn::Generics {
    let mut result = generics.clone();
    if generate_type_definition {
        for param in generics.type_params() {
            let ident = &param.ident;
            result
                .make_where_clause()
                .predicates
                .push(syn::parse_quote!(#ident: ::alkahest::Element));
        }
    }
    result
}

pub(crate) fn contains_token(
    tokens: TokenStream,
    matches: &impl Fn(&proc_macro2::TokenTree) -> bool,
) -> bool {
    tokens.into_iter().any(|token| match token {
        proc_macro2::TokenTree::Group(group) => contains_token(group.stream(), matches),
        token => matches(&token),
    })
}

pub(crate) fn needs_field_bound(
    ty: &syn::Type,
    generics: &syn::Generics,
    self_name: &Ident,
) -> bool {
    let tokens = ty.to_token_stream();
    let contains = |name: &Ident| {
        contains_token(
            tokens.clone(),
            &|token| matches!(token, proc_macro2::TokenTree::Ident(ident) if ident == name),
        )
    };
    !contains(self_name)
        && !contains(&Ident::new("Self", Span::call_site()))
        && generics.type_params().any(|param| contains(&param.ident))
}

pub(crate) fn field_helper_name(
    version: u32,
    variant: Option<&Ident>,
    idx: usize,
    name: Option<&Ident>,
) -> Ident {
    let field = name
        .map(ToString::to_string)
        .unwrap_or_else(|| idx.to_string());
    match variant {
        Some(variant) => {
            quote::format_ident!("__alkahest_field_v{}_{}_{}", version, variant, field)
        }
        None => quote::format_ident!("__alkahest_field_v{}_{}", version, field),
    }
}

pub(crate) fn full_field_helper_name(
    version: u32,
    variant: Option<&Ident>,
    idx: usize,
    name: Option<&Ident>,
) -> Ident {
    let field = name
        .map(ToString::to_string)
        .unwrap_or_else(|| idx.to_string());
    match variant {
        Some(variant) => {
            quote::format_ident!("__alkahest_full_field_v{}_{}_{}", version, variant, field)
        }
        None => quote::format_ident!("__alkahest_full_field_v{}_{}", version, field),
    }
}

pub(crate) fn full_presence_name(
    version: u32,
    variant: Option<&Ident>,
    idx: usize,
    name: Option<&Ident>,
) -> Ident {
    let field = name
        .map(ToString::to_string)
        .unwrap_or_else(|| idx.to_string());
    match variant {
        Some(variant) => {
            quote::format_ident!("__ALKAHEST_FULL_V{}_PRESENT_{}_{}", version, variant, field)
        }
        None => quote::format_ident!("__ALKAHEST_FULL_V{}_PRESENT_{}", version, field),
    }
}

pub(crate) fn full_order_name(
    version: u32,
    variant: Option<&Ident>,
    idx: usize,
    name: Option<&Ident>,
) -> Ident {
    let field = name
        .map(ToString::to_string)
        .unwrap_or_else(|| idx.to_string());
    match variant {
        Some(variant) => {
            quote::format_ident!("__ALKAHEST_FULL_V{}_ORDER_{}_{}", version, variant, field)
        }
        None => quote::format_ident!("__ALKAHEST_FULL_V{}_ORDER_{}", version, field),
    }
}

pub(crate) fn full_count_name(version: u32, variant: Option<&Ident>) -> Ident {
    match variant {
        Some(variant) => {
            quote::format_ident!("__ALKAHEST_FULL_V{}_FIELD_COUNT_{}", version, variant)
        }
        None => quote::format_ident!("__ALKAHEST_FULL_V{}_FIELD_COUNT", version),
    }
}

pub(crate) fn full_discriminant_name(version: u32, variant: &Ident) -> Ident {
    quote::format_ident!("__ALKAHEST_FULL_V{}_DISCRIMINANT_OF_{}", version, variant)
}

pub(crate) fn variant_presence_name(version: u32, variant: &Ident) -> Ident {
    quote::format_ident!("__ALKAHEST_V{}_VARIANT_PRESENT_{}", version, variant)
}

pub(crate) fn variant_count_name(version: u32) -> Ident {
    quote::format_ident!("__ALKAHEST_V{}_VARIANT_COUNT", version)
}

pub(crate) fn order_name(version: u32, variant: Option<&Ident>, name: &Ident) -> Ident {
    match variant {
        Some(variant) => {
            quote::format_ident!("__ALKAHEST_V{}_ORDER_OF_{}_{}", version, variant, name)
        }
        None => quote::format_ident!("__ALKAHEST_V{}_ORDER_OF_{}", version, name),
    }
}

pub(crate) fn discriminant_name(version: u32, variant: &Ident) -> Ident {
    quote::format_ident!("__ALKAHEST_V{}_DISCRIMINANT_OF_{}", version, variant)
}

pub(crate) fn discriminant_count_name(version: u32) -> Ident {
    quote::format_ident!("__ALKAHEST_V{}_DISCRIMINANT_COUNT", version)
}

fn field_count_name(version: u32) -> Ident {
    quote::format_ident!("__ALKAHEST_V{}_FIELD_COUNT", version)
}

pub(crate) fn validate_annotations(data: &syn::Data) -> syn::Result<()> {
    let fields: Vec<_> = match data {
        syn::Data::Struct(data) => data.fields.iter().collect(),
        syn::Data::Enum(data) => {
            for variant in &data.variants {
                crate::args::variant_added_in(&variant.attrs)?;
            }
            data.variants.iter().flat_map(|v| v.fields.iter()).collect()
        }
        syn::Data::Union(_) => Vec::new(),
    };
    for field in fields {
        crate::args::field_timeline(&field.attrs)?;
    }
    Ok(())
}

pub(crate) fn reject_field_annotations(data: &syn::Data) -> syn::Result<()> {
    let fields: Vec<_> = match data {
        syn::Data::Struct(data) => data.fields.iter().collect(),
        syn::Data::Enum(data) => data.variants.iter().flat_map(|v| v.fields.iter()).collect(),
        syn::Data::Union(_) => Vec::new(),
    };
    for field in fields {
        if crate::args::field_has_version_mappings(&field.attrs)? {
            return Err(syn::Error::new_spanned(
                field,
                "child versions must be declared on the formula fields",
            ));
        }
    }
    Ok(())
}

fn field_helpers(
    version: u32,
    variant: Option<&Ident>,
    fields: impl Iterator<Item = (Option<Ident>, syn::Type, u32, usize)>,
) -> TokenStream {
    let helpers = fields.enumerate().map(|(idx, (name, ty, child, _source))| {
        let helper = field_helper_name(version, variant, idx, name.as_ref());
        quote::quote! {
            #[doc(hidden)]
            #[allow(non_snake_case)]
            pub fn #helper() -> ::alkahest::private::WithElement<#ty, #child> {
                ::alkahest::private::with_element_versioned::<(), #ty, #child>(|_| unreachable!())
            }
        }
    });
    quote::quote!(#(#helpers)*)
}

fn make_size_generics(formula_generics: &syn::Generics) -> syn::Generics {
    let mut size_generics = formula_generics.clone();

    size_generics.lt_token.get_or_insert_default();
    size_generics.gt_token.get_or_insert_default();

    size_generics
        .params
        .push(syn::GenericParam::Const(syn::ConstParam {
            attrs: Vec::new(),
            const_token: syn::Token![const](Span::call_site()),
            ident: syn::Ident::new("__SIZE_BYTES", Span::call_site()),
            colon_token: syn::Token![:](Span::call_site()),
            ty: syn::Type::Path(syn::TypePath {
                attrs: Vec::new(),
                qself: None,
                path: syn::Path {
                    leading_colon: None,
                    segments: std::iter::once(syn::PathSegment {
                        ident: syn::Ident::new("usize", Span::call_site()),
                        arguments: syn::PathArguments::None,
                    })
                    .collect(),
                },
            }),
            default: None,
        }));

    size_generics
}

enum VariantInhabited {
    True,
    Expr(proc_macro2::TokenStream),
}

pub fn derive_unit(
    ident: syn::Ident,
    generics: syn::Generics,
    version: u32,
    generate_type_definition: bool,
    tokens: &mut TokenStream,
) {
    let field_count = field_count_name(version);
    let formula_generics = make_formula_generics(&generics, generate_type_definition);

    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        formula_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    if generate_type_definition {
        tokens.extend(quote::quote! {
            pub struct #ident #generics #size_fields;
        });
    }

    tokens.extend(quote::quote! {
        #[doc(hidden)]
        impl #impl_generics #ident #ty_generics #where_clause {
            const #field_count: usize = 0;

        }

        impl #formula_impl_generics ::alkahest::Formula<#version> for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = ::alkahest::ExactSize<0>;
            type HeapSize<const __SIZE_BYTES: usize> = ::alkahest::ExactSize<0>;

            const INHABITED: bool = true;
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn derive_tuple(
    ident: syn::Ident,
    generics: syn::Generics,
    fields: impl Iterator<Item = syn::Type>,
    version: u32,
    field_versions: &[u32],
    source_indices: &[usize],
    generate_type_definition: bool,
    tokens: &mut TokenStream,
) {
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSizeV{}", ident, version);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSizeV{}", ident, version);

    let field_count = field_count_name(version);
    let formula_generics = make_formula_generics(&generics, generate_type_definition);
    let size_generics = make_size_generics(&formula_generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        formula_generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    // Extract information about each field
    let fields = fields.enumerate().map(|(idx, element)| {
        let child = field_versions.get(idx).copied().unwrap_or(0);
        let stack_size = quote::quote! {
            ::alkahest::stack_size_versioned::<#element, __SIZE_BYTES, #child>()
        };

        let heap_size = quote::quote! {
            ::alkahest::heap_size_versioned::<#element, __SIZE_BYTES, #child>()
        };

        let inhabited = quote::quote! {
            ::alkahest::inhabited_versioned::<#element, #child>()
        };

        (element, stack_size, heap_size, inhabited)
    });

    let (field_tys, field_stack_sizes, field_heap_sizes, field_inhabiteds): (
        Vec<_>,
        Vec<_>,
        Vec<_>,
        Vec<_>,
    ) = fields.collect();

    let mut field_stack_sizes = field_stack_sizes.iter();
    let mut field_heap_sizes = field_heap_sizes.iter();
    let mut field_inhabiteds = field_inhabiteds.iter();

    // Generate stack size expression.
    let stack_size = match field_stack_sizes.len() {
        0 => quote::quote! {::alkahest::SizeBound::Exact(0)},
        1 => {
            let first = field_stack_sizes.next().unwrap();
            quote::quote! { #first }
        }
        _ => {
            let first = field_stack_sizes.next().unwrap();
            quote::quote! {{
                let mut total = #first;

                #(
                    let next = #field_stack_sizes;
                    if total.is_unbounded() && !next.is_zero() {
                        panic!("Composite formula contains stack-unbounded element that is not the last one");
                    }
                    total = total.padded().add(next);
                )*

                total
            }}
        }
    };

    // Generate heap size expression.
    let heap_size = match field_heap_sizes.next() {
        None => quote::quote! {::alkahest::SizeBound::Exact(0)},
        Some(first) => {
            quote::quote! { #first #( .add(#field_heap_sizes) )* }
        }
    };

    // Generate inhabited expression.
    let inhabited = match field_inhabiteds.next() {
        None => quote::quote! { true },
        Some(first) => {
            quote::quote! { #first #( && #field_inhabiteds )* }
        }
    };

    let fields_count = field_tys.len();

    if generate_type_definition {
        tokens.extend(quote::quote! {
        pub struct #ident #generics ( #(pub #field_tys,)* );
        });
    }

    let field_helpers = field_helpers(
        version,
        None,
        field_tys.iter().cloned().enumerate().map(|(idx, ty)| {
            (
                None,
                ty,
                field_versions.get(idx).copied().unwrap_or(0),
                source_indices[idx],
            )
        }),
    );

    tokens.extend(quote::quote! {
        #[allow(non_camel_case_types)]
        pub struct #stack_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #stack_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #stack_size;
        }

        #[allow(non_camel_case_types)]
        pub struct #heap_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #heap_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #heap_size;
        }

        impl #formula_impl_generics #ident #formula_ty_generics #formula_where_clause {
            #field_helpers
            const #field_count: usize = #fields_count;

        }

        impl #formula_impl_generics ::alkahest::Formula<#version> for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = #stack_size_ident #size_ty_generics;
            type HeapSize<const __SIZE_BYTES: usize> = #heap_size_ident #size_ty_generics;

            const INHABITED: bool = #inhabited;
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn derive_record(
    ident: syn::Ident,
    generics: syn::Generics,
    fields: impl Iterator<Item = (Ident, syn::Type)>,
    version: u32,
    field_versions: &[u32],
    generate_type_definition: bool,
    tokens: &mut TokenStream,
) {
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSizeV{}", ident, version);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSizeV{}", ident, version);

    let field_count = field_count_name(version);
    let formula_generics = make_formula_generics(&generics, generate_type_definition);
    let size_generics = make_size_generics(&formula_generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        formula_generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    // Extract information about each field
    let fields = fields.enumerate().map(|(idx, (name, element))| {
        let child = field_versions.get(idx).copied().unwrap_or(0);
        let stack_size = quote::quote! {
            ::alkahest::stack_size_versioned::<#element, __SIZE_BYTES, #child>()
        };

        let heap_size = quote::quote! {
            ::alkahest::heap_size_versioned::<#element, __SIZE_BYTES, #child>()
        };

        let inhabited = quote::quote! {
            ::alkahest::inhabited_versioned::<#element, #child>()
        };

        (name, element, stack_size, heap_size, inhabited)
    });

    let (field_names, field_tys, field_stack_sizes, field_heap_sizes, field_inhabiteds): (
        Vec<_>,
        Vec<_>,
        Vec<_>,
        Vec<_>,
        Vec<_>,
    ) = fields.collect();

    let mut field_stack_sizes = field_stack_sizes.iter();
    let mut field_heap_sizes = field_heap_sizes.iter();
    let mut field_inhabiteds = field_inhabiteds.iter();

    // Generate stack size expression.
    let stack_size = match field_stack_sizes.len() {
        0 => quote::quote! {::alkahest::SizeBound::Exact(0)},
        1 => {
            let first = field_stack_sizes.next().unwrap();
            quote::quote! { #first }
        }
        _ => {
            let first = field_stack_sizes.next().unwrap();
            quote::quote! {{
                let mut total = #first;

                #(
                    let next = #field_stack_sizes;
                    if total.is_unbounded() && !next.is_zero() {
                        panic!("Composite formula contains stack-unbounded element that is not the last one");
                    }
                    total = total.padded().add(next);
                )*

                total
            }}
        }
    };

    // Generate heap size expression.
    let heap_size = match field_heap_sizes.next() {
        None => quote::quote! {::alkahest::SizeBound::Exact(0)},
        Some(first) => {
            quote::quote! { #first #( .add(#field_heap_sizes) )* }
        }
    };

    // Generate inhabited expression.
    let inhabited = match field_inhabiteds.next() {
        None => quote::quote! { true },
        Some(first) => {
            quote::quote! { #first #( && #field_inhabiteds )* }
        }
    };

    let field_order_names = field_names
        .iter()
        .map(|name| order_name(version, None, name));

    let fields_order = (0..field_names.len()).map(proc_macro2::Literal::usize_unsuffixed);

    let fields_count = field_names.len();

    if generate_type_definition {
        tokens.extend(quote::quote! {
            pub struct #ident #generics { #(pub #field_names: #field_tys,)* }
        });
    }

    let field_helpers = field_helpers(
        version,
        None,
        field_tys.iter().cloned().enumerate().map(|(idx, ty)| {
            (
                Some(field_names[idx].clone()),
                ty,
                field_versions.get(idx).copied().unwrap_or(0),
                idx,
            )
        }),
    );

    tokens.extend(quote::quote! {
        #[allow(non_camel_case_types)]
        pub struct #stack_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #stack_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #stack_size;
        }

        #[allow(non_camel_case_types)]
        pub struct #heap_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #heap_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #heap_size;
        }

        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        impl #formula_impl_generics #ident #formula_ty_generics #formula_where_clause {
            #(
                pub const #field_order_names: usize = #fields_order;
            )*

            #field_helpers
            pub const #field_count: usize = #fields_count;

        }

        impl #formula_impl_generics ::alkahest::Formula<#version> for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = #stack_size_ident #size_ty_generics;
            type HeapSize<const __SIZE_BYTES: usize> = #heap_size_ident #size_ty_generics;
            const INHABITED: bool = #inhabited;
        }
    });
}

pub enum VarianFormula<T, S> {
    Unit,
    Tuple(T),
    Record(S),
}

#[allow(clippy::too_many_arguments)]
pub fn derive_enum<T, S>(
    ident: syn::Ident,
    generics: syn::Generics,
    variants: impl Iterator<Item = (Ident, VarianFormula<T, S>)>,
    version: u32,
    field_versions: &[Vec<u32>],
    source_indices: &[Vec<usize>],
    generate_type_definition: bool,
    tokens: &mut TokenStream,
) where
    T: Iterator<Item = syn::Type>,
    S: Iterator<Item = (Ident, syn::Type)>,
{
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSizeV{}", ident, version);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSizeV{}", ident, version);

    let discriminant_count_name = discriminant_count_name(version);
    let formula_generics = make_formula_generics(&generics, generate_type_definition);
    let size_generics = make_size_generics(&formula_generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        formula_generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    // Extract information about each variant
    let variants = variants.enumerate().map(|(variant_idx, (name, variant))| {
        let field_versions = field_versions
            .get(variant_idx)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let variant_name = name;

        // Extract information about each field of the variant
        let (fields, stack_size, heap_size, inhabited, fields_order) = match variant {
            VarianFormula::Unit => (
                syn::Fields::Unit,
                quote::quote! { ::alkahest::SizeBound::Exact(0) },
                quote::quote! { ::alkahest::SizeBound::Exact(0) },
                VariantInhabited::True,
                None,
            ),
            VarianFormula::Tuple(tuple) => {
                // Extract information about each field
                let fields = tuple.enumerate().map(|(idx, element)| {
                    let child = field_versions.get(idx).copied().unwrap_or(0);
                    let stack_size = quote::quote! {
                        ::alkahest::stack_size_versioned::<#element, __SIZE_BYTES, #child>()
                    };

                    let heap_size = quote::quote! {
                        ::alkahest::heap_size_versioned::<#element, __SIZE_BYTES, #child>()
                    };

                    let inhabited = quote::quote! {
                        ::alkahest::inhabited_versioned::<#element, #child>()
                    };

                    let field = syn::Field {
                        attrs: Vec::new(),
                        vis: syn::Visibility::Inherited,
                        modifiers: syn::FieldModifiers::default(),
                        ident: None,
                        colon_token: None,
                        ty: element,
                        default: None,
                    };

                    (field, stack_size, heap_size, inhabited)
                });

                let (fields, field_stack_sizes, field_heap_sizes, field_inhabiteds): (
                    Punctuated<_, syn::Token![,]>,
                    Vec<_>,
                    Vec<_>,
                    Vec<_>,
                ) = fields.collect();

                let mut field_stack_sizes = field_stack_sizes.iter();
                let mut field_heap_sizes = field_heap_sizes.iter();
                let mut field_inhabiteds = field_inhabiteds.iter();

                // Generate stack size expression.
                let stack_size = match field_stack_sizes.next() {
                    None => quote::quote! {::alkahest::SizeBound::Exact(0)},
                    Some(first) => {
                        quote::quote! { #first #( .add(#field_stack_sizes) )* }
                    }
                };

                // Generate heap size expression.
                let heap_size = match field_heap_sizes.next() {
                    None => quote::quote! {::alkahest::SizeBound::Exact(0)},
                    Some(first) => {
                        quote::quote! { #first #( .add(#field_heap_sizes) )* }
                    }
                };

                // Generate inhabited expression.
                let inhabited = match field_inhabiteds.next() {
                    None => VariantInhabited::True,
                    Some(first) => {
                        VariantInhabited::Expr(quote::quote! { #first #( && #field_inhabiteds )* })
                    }
                };

                let fields = syn::Fields::Unnamed(syn::FieldsUnnamed {
                    paren_token: syn::token::Paren(Span::call_site()),
                    unnamed: fields,
                });

                (fields, stack_size, heap_size, inhabited, None)
            }
            VarianFormula::Record(record) => {
                // Extract information about each field
                let fields = record.enumerate().map(|(idx, (name, element))| {
                    let child = field_versions.get(idx).copied().unwrap_or(0);
                    let stack_size = quote::quote! {
                        ::alkahest::stack_size_versioned::<#element, __SIZE_BYTES, #child>()
                    };

                    let heap_size = quote::quote! {
                        ::alkahest::heap_size_versioned::<#element, __SIZE_BYTES, #child>()
                    };

                    let inhabited = quote::quote! {
                        ::alkahest::inhabited_versioned::<#element, #child>()
                    };

                    let field = syn::Field {
                        attrs: Vec::new(),
                        vis: syn::Visibility::Inherited,
                        modifiers: syn::FieldModifiers::default(),
                        ident: Some(name),
                        colon_token: Some(syn::Token![:](Span::call_site())),
                        ty: element,
                        default: None,
                    };

                    (field, stack_size, heap_size, inhabited)
                });

                let (fields, field_stack_sizes, field_heap_sizes, field_inhabiteds): (
                    Punctuated<_, syn::Token![,]>,
                    Vec<_>,
                    Vec<_>,
                    Vec<_>,
                ) = fields.collect();

                let mut field_stack_sizes = field_stack_sizes.iter();
                let mut field_heap_sizes = field_heap_sizes.iter();
                let mut field_inhabiteds = field_inhabiteds.iter();

                // Generate stack size expression.
                let stack_size = match field_stack_sizes.next() {
                    None => quote::quote! {::alkahest::SizeBound::Exact(0)},
                    Some(first) => {
                        quote::quote! { #first #( .add(#field_stack_sizes) )* }
                    }
                };

                // Generate heap size expression.
                let heap_size = match field_heap_sizes.next() {
                    None => quote::quote! {::alkahest::SizeBound::Exact(0)},
                    Some(first) => {
                        quote::quote! { #first #( .add(#field_heap_sizes) )* }
                    }
                };

                // Generate inhabited expression.
                let inhabited = match field_inhabiteds.next() {
                    None => VariantInhabited::True,
                    Some(first) => {
                        VariantInhabited::Expr(quote::quote! { #first #( && #field_inhabiteds )* })
                    }
                };

                let fields = syn::Fields::Named(syn::FieldsNamed {
                    brace_token: syn::token::Brace(Span::call_site()),
                    named: fields,
                });

                let field_order_names = fields.iter().map(|field| {
                    order_name(version, Some(&variant_name), field.ident.as_ref().unwrap())
                });

                let fields_order = (0..fields.len()).map(proc_macro2::Literal::usize_unsuffixed);

                let fields_order = quote::quote! {#(
                    pub const #field_order_names: usize = #fields_order;
                )*};

                (fields, stack_size, heap_size, inhabited, Some(fields_order))
            }
        };

        (
            variant_name,
            fields,
            stack_size,
            heap_size,
            inhabited,
            fields_order,
        )
    });

    let (
        variant_names,
        variant_fields,
        variant_stack_sizes,
        variant_heap_sizes,
        variant_inhabiteds,
        variant_fields_orders,
    ): (Vec<_>, Vec<_>, Vec<_>, Vec<_>, Vec<_>, Vec<_>) = variants.collect();

    let variant_helpers = variant_names.iter().zip(&variant_fields).enumerate().map(
        |(variant_idx, (name, fields))| {
            let versions = field_versions
                .get(variant_idx)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            field_helpers(
                version,
                Some(name),
                fields.iter().enumerate().map(|(idx, field)| {
                    (
                        field.ident.clone(),
                        field.ty.clone(),
                        versions.get(idx).copied().unwrap_or(0),
                        source_indices[variant_idx][idx],
                    )
                }),
            )
        },
    );

    let discriminant_count = match variant_stack_sizes.len() {
        0 => {
            quote::quote! {0usize}
        }
        _ => {
            let base = variant_inhabiteds
                .iter()
                .filter(|inhabited| match inhabited {
                    VariantInhabited::True => true,
                    VariantInhabited::Expr(_) => false,
                })
                .count();

            let variant_inhabiteds =
                variant_inhabiteds
                    .iter()
                    .filter_map(|inhabited| match inhabited {
                        VariantInhabited::True => None,
                        VariantInhabited::Expr(expr) => {
                            Some(quote::quote! { if #expr { 1 } else { 0 } })
                        }
                    });

            if base == 0 {
                quote::quote! {{
                    // Count number of inhabitated variants
                    let __inhabited_count: usize = #(#variant_inhabiteds)+*;

                    /// Calculates the number of bytes required to store the discriminant
                    __inhabited_count
                }}
            } else {
                quote::quote! {{
                    // Count number of inhabitated variants
                    let __inhabited_count: usize = #base #(+ #variant_inhabiteds)*;

                    /// Calculates the number of bytes required to store the discriminant
                    __inhabited_count
                }}
            }
        }
    };

    let stack_size = match variant_stack_sizes.len() {
        0 => {
            quote::quote! {::alkahest::SizeBound::Exact(0)}
        }
        _ => {
            // Take max size among inhabitated variants
            // Defaulting to Exact(0) if none are inhabitated

            let sizes = variant_inhabiteds.iter().zip(&variant_stack_sizes).map(
                |(inhabited, stack_size)| match inhabited {
                    VariantInhabited::True => quote::quote! {
                        let __size = #stack_size;
                        __max_size = match __max_size {
                            ::alkahest::private::None => ::alkahest::private::Some(__size),
                            ::alkahest::private::Some(current_max) => ::alkahest::private::Some(current_max.max(__size)),
                        };
                    },
                    VariantInhabited::Expr(expr) => quote::quote! {
                        if #expr {
                            let __size = #stack_size;
                            __max_size = match __max_size {
                                ::alkahest::private::None => ::alkahest::private::Some(__size),
                                ::alkahest::private::Some(current_max) => ::alkahest::private::Some(current_max.max(__size)),
                            };
                        }
                    },
                },
            );

            quote::quote! {{
                let mut __max_size = ::alkahest::private::None;

                #(#sizes)*

                match __max_size {
                    ::alkahest::private::None => ::alkahest::SizeBound::Exact(::alkahest::private::discriminant_size(<#ident #formula_ty_generics>::#discriminant_count_name)),
                    ::alkahest::private::Some(size) => size.add(::alkahest::SizeBound::Exact(::alkahest::private::discriminant_size(<#ident #formula_ty_generics>::#discriminant_count_name))),
                }
            }}
        }
    };

    let heap_size = match variant_heap_sizes.len() {
        0 => {
            quote::quote! {::alkahest::SizeBound::Exact(0)}
        }
        _ => {
            // Take max size among inhabitated variants

            let sizes = variant_inhabiteds.iter().zip(&variant_heap_sizes).map(
                |(inhabited, heap_size)| match inhabited {
                    VariantInhabited::True => quote::quote! {
                        let __size = #heap_size;
                        __max_size = match __max_size {
                            ::alkahest::private::None => ::alkahest::private::Some(__size),
                            ::alkahest::private::Some(current_max) => ::alkahest::private::Some(current_max.max(__size)),
                        };
                    },
                    VariantInhabited::Expr(expr) => quote::quote! {
                        if #expr {
                            let __size = #heap_size;
                            __max_size = match __max_size {
                                ::alkahest::private::None => ::alkahest::private::Some(__size),
                                ::alkahest::private::Some(current_max) => ::alkahest::private::Some(current_max.max(__size)),
                            };
                        }
                    },
                },
            );

            quote::quote! {{
                let mut __max_size = ::alkahest::private::None;

                #(#sizes)*

                match __max_size {
                    ::alkahest::private::None => ::alkahest::SizeBound::Exact(0),
                    ::alkahest::private::Some(size) => size,
                }
            }}
        }
    };

    let mut variant_inhabited_iter = variant_inhabiteds.iter().peekable();

    let inhabited = match variant_inhabited_iter.peek() {
        None => quote::quote! { false },
        Some(_) => {
            if variant_inhabited_iter
                .clone()
                .any(|inhabited| matches!(inhabited, VariantInhabited::True))
            {
                // If any variant is unconditionally inhabited, the whole enum is inhabited
                quote::quote! { true }
            } else {
                let variant_inhabited_iter =
                    variant_inhabited_iter.map(|inhabited| match inhabited {
                        VariantInhabited::True => {
                            unreachable!("This case is handled by the outer condition")
                        }
                        VariantInhabited::Expr(expr) => expr,
                    });

                quote::quote! { #((#variant_inhabited_iter))&&* }
            }
        }
    };

    let variant_discriminant_names = variant_names
        .iter()
        .map(|name| discriminant_name(version, name));

    let variant_discriminants = (0..variant_names.len()).map(|idx| {
        let inhabited = &variant_inhabiteds[idx];

        match (inhabited, idx) {
            (VariantInhabited::True, 0) => {
                quote::quote! {0usize}
            }
            (VariantInhabited::Expr(expr), 0) => {
                quote::quote! {if #expr { 0 } else { usize::MAX }}
            }
            _ => {
                let base = variant_inhabiteds[..idx]
                    .iter()
                    .filter(|inhabited| match inhabited {
                        VariantInhabited::True => true,
                        VariantInhabited::Expr(_) => false,
                    })
                    .count();

                let variant_inhabiteds =
                    variant_inhabiteds[..idx]
                        .iter()
                        .filter_map(|inhabited| match inhabited {
                            VariantInhabited::True => None,
                            VariantInhabited::Expr(expr) => {
                                Some(quote::quote! { if #expr { 1 } else { 0 } })
                            }
                        });

                match (inhabited, base) {
                    (VariantInhabited::True, 0) => {
                        quote::quote! {{
                            let __inhabited_predecessors: usize = #(#variant_inhabiteds)+*;
                            __inhabited_predecessors
                        }}
                    }
                    (VariantInhabited::True, _) => {
                        quote::quote! {{
                            let __inhabited_predecessors: usize = #base #(+ #variant_inhabiteds)*;
                            __inhabited_predecessors
                        }}
                    }
                    (VariantInhabited::Expr(expr), 0) => {
                        quote::quote! {{
                            if #expr {
                                let __inhabited_predecessors: usize = #(#variant_inhabiteds)+*;
                                __inhabited_predecessors
                            } else {
                                usize::MAX
                            }
                        }}
                    }
                    (VariantInhabited::Expr(expr), _) => {
                        quote::quote! {{
                            if #expr {
                                let __inhabited_predecessors: usize = #base #(+ #variant_inhabiteds)*;
                                __inhabited_predecessors
                            } else {
                                usize::MAX
                            }
                        }}
                    }
                }
            }
        }
    });

    if generate_type_definition {
        tokens.extend(quote::quote! {
            pub enum #ident #generics {#(
                #variant_names #variant_fields,
            )*}
        });
    }

    tokens.extend(quote::quote! {
        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        impl #formula_impl_generics #ident #formula_ty_generics #formula_where_clause {
            #(
                pub const #variant_discriminant_names: usize = #variant_discriminants;
            )*

            #(#variant_fields_orders)*
            #(#variant_helpers)*

            pub const #discriminant_count_name: usize = #discriminant_count;
        }

        #[allow(non_camel_case_types)]
        pub struct #stack_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #stack_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #stack_size;
        }

        #[allow(non_camel_case_types)]
        pub struct #heap_size_ident #size_generics #size_fields;

        impl #size_impl_generics ::alkahest::SizeType for #heap_size_ident #size_ty_generics #size_where_clause {
            const VALUE: ::alkahest::SizeBound = #heap_size;
        }

        impl #formula_impl_generics ::alkahest::Formula<#version> for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = #stack_size_ident #size_ty_generics;
            type HeapSize<const __SIZE_BYTES: usize> = #heap_size_ident #size_ty_generics;
            const INHABITED: bool = #inhabited;
        }
    });
}

pub(crate) fn derive(item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);

    let args = match get_args(&input.attrs) {
        Ok(args) => FormulaArgs::from_derive(args),
        Err(err) => {
            return proc_macro::TokenStream::from(err.to_compile_error());
        }
    };

    match derive_impl(input, args) {
        Ok(tokens) => tokens.into(),
        Err(err) => proc_macro::TokenStream::from(err.to_compile_error()),
    }
}

fn get_args(attrs: &[syn::Attribute]) -> syn::Result<FormulaDeriveArgs> {
    crate::args::derive_args(attrs)
}

pub(crate) fn resolve_fields(
    fields: &syn::Fields,
    version: u32,
) -> syn::Result<(syn::Fields, Vec<u32>)> {
    let mut result = fields.clone();
    let mut versions = Vec::new();
    let mut active = Punctuated::new();
    for field in fields {
        if let Some(child) = crate::args::field_timeline(&field.attrs)?.version_at(version) {
            active.push(field.clone());
            versions.push(child);
        }
    }
    match &mut result {
        syn::Fields::Named(fields) => fields.named = active,
        syn::Fields::Unnamed(fields) => fields.unnamed = active,
        syn::Fields::Unit => {}
    }
    Ok((result, versions))
}

fn resolve_data(data: &syn::Data, version: u32) -> syn::Result<(syn::Data, Vec<Vec<u32>>)> {
    let mut result = data.clone();
    let mut versions = Vec::new();
    match &mut result {
        syn::Data::Struct(data) => {
            let (fields, children) = resolve_fields(&data.fields, version)?;
            data.fields = fields;
            versions.push(children);
        }
        syn::Data::Enum(data) => {
            let mut variants = Punctuated::new();
            for variant in &data.variants {
                if crate::args::variant_added_in(&variant.attrs)? <= version {
                    let mut variant = variant.clone();
                    let (fields, children) = resolve_fields(&variant.fields, version)?;
                    variant.fields = fields;
                    variants.push(variant);
                    versions.push(children);
                }
            }
            data.variants = variants;
        }
        syn::Data::Union(data) => {
            return Err(syn::Error::new_spanned(
                data.union_token,
                "Alkahest does not support unions",
            ));
        }
    }
    Ok((result, versions))
}

pub(crate) fn formula_generics(
    input: &syn::DeriveInput,
    range: crate::args::FormulaVersionRange,
) -> syn::Result<syn::Generics> {
    let mut generics = input.generics.clone();
    for param in input.generics.type_params() {
        let ident = &param.ident;
        generics
            .make_where_clause()
            .predicates
            .push(syn::parse_quote!(#ident: 'static));
    }
    let mut required = std::collections::BTreeSet::new();
    for version in range.iter() {
        let (data, children) = resolve_data(&input.data, version)?;
        let fields: Vec<_> = match &data {
            syn::Data::Struct(data) => vec![&data.fields],
            syn::Data::Enum(data) => data.variants.iter().map(|v| &v.fields).collect(),
            syn::Data::Union(_) => unreachable!(),
        };
        for (fields, children) in fields.iter().zip(&children) {
            for (field, child) in fields.iter().zip(children) {
                if needs_field_bound(&field.ty, &input.generics, &input.ident) {
                    let ty = &field.ty;
                    if required.insert((ty.to_token_stream().to_string(), *child)) {
                        generics
                            .make_where_clause()
                            .predicates
                            .push(syn::parse_quote!(#ty: ::alkahest::Element<#child>));
                    }
                }
            }
        }
    }
    Ok(generics)
}

fn full_field_helpers(input: &syn::DeriveInput, version: u32) -> syn::Result<TokenStream> {
    let groups: Vec<(Option<&Ident>, &syn::Fields, bool)> = match &input.data {
        syn::Data::Struct(data) => vec![(None, &data.fields, true)],
        syn::Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| {
                Ok((
                    Some(&variant.ident),
                    &variant.fields,
                    crate::args::variant_added_in(&variant.attrs)? <= version,
                ))
            })
            .collect::<syn::Result<_>>()?,
        syn::Data::Union(_) => unreachable!(),
    };
    let mut tokens = TokenStream::new();
    if matches!(input.data, syn::Data::Enum(_)) {
        let count = variant_count_name(version);
        let active = groups.iter().filter(|(_, _, present)| *present).count();
        tokens.extend(quote::quote!(pub const #count: usize = #active;));
    }
    for (variant, fields, variant_present) in groups {
        let mut active = 0usize;
        for (source, field) in fields.iter().enumerate() {
            let helper = full_field_helper_name(version, variant, source, field.ident.as_ref());
            let presence = full_presence_name(version, variant, source, field.ident.as_ref());
            let order = full_order_name(version, variant, source, field.ident.as_ref());
            let child = crate::args::field_timeline(&field.attrs)?.version_at(version);
            let present = variant_present && child.is_some();
            let ordinal = if present {
                let ordinal = active;
                active += 1;
                ordinal
            } else {
                usize::MAX
            };
            let (ty, value) = if !variant_present {
                (
                    quote::quote!(::alkahest::private::UnavailableVariantField),
                    quote::quote!(::alkahest::private::UnavailableVariantField),
                )
            } else if let Some(child) = child {
                let field_ty = &field.ty;
                (
                    quote::quote!(::alkahest::private::WithElement<#field_ty, #child>),
                    quote::quote!(::alkahest::private::with_element_versioned::<(), #field_ty, #child>(|_| unreachable!())),
                )
            } else {
                (
                    quote::quote!(::alkahest::private::AbsentField),
                    quote::quote!(::alkahest::private::AbsentField),
                )
            };
            tokens.extend(quote::quote! {
                #[doc(hidden)]
                #[allow(non_snake_case)]
                pub fn #helper() -> #ty { #value }
                pub const #presence: bool = #present;
                pub const #order: usize = #ordinal;
            });
        }
        let count = full_count_name(version, variant);
        tokens.extend(quote::quote!(pub const #count: usize = #active;));
        if let Some(variant) = variant {
            let presence = variant_presence_name(version, variant);
            let full_tag = full_discriminant_name(version, variant);
            let tag = if variant_present {
                let active_tag = discriminant_name(version, variant);
                quote::quote!(Self::#active_tag)
            } else {
                quote::quote!(usize::MAX)
            };
            tokens.extend(quote::quote! {
                pub const #presence: bool = #variant_present;
                pub const #full_tag: usize = #tag;
            });
        }
    }
    Ok(tokens)
}

fn source_indices(data: &syn::Data, version: u32) -> syn::Result<Vec<Vec<usize>>> {
    let fields: Vec<&syn::Fields> = match data {
        syn::Data::Struct(data) => vec![&data.fields],
        syn::Data::Enum(data) => data
            .variants
            .iter()
            .filter_map(
                |variant| match crate::args::variant_added_in(&variant.attrs) {
                    Ok(added) if added <= version => Some(Ok(&variant.fields)),
                    Ok(_) => None,
                    Err(error) => Some(Err(error)),
                },
            )
            .collect::<syn::Result<_>>()?,
        syn::Data::Union(_) => unreachable!(),
    };
    fields
        .iter()
        .map(|fields| {
            fields
                .iter()
                .enumerate()
                .filter_map(
                    |(index, field)| match crate::args::field_timeline(&field.attrs) {
                        Ok(timeline) if timeline.version_at(version).is_some() => Some(Ok(index)),
                        Ok(_) => None,
                        Err(error) => Some(Err(error)),
                    },
                )
                .collect()
        })
        .collect()
}

fn active_fields(
    fields: &syn::Fields,
    version: u32,
) -> syn::Result<Vec<(usize, &syn::Field, u32)>> {
    fields
        .iter()
        .enumerate()
        .filter_map(
            |(index, field)| match crate::args::field_timeline(&field.attrs) {
                Ok(timeline) => timeline
                    .version_at(version)
                    .map(|child| Ok((index, field, child))),
                Err(error) => Some(Err(error)),
            },
        )
        .collect()
}

fn same_field(left: &(usize, &syn::Field, u32), right: &(usize, &syn::Field, u32)) -> bool {
    left.0 == right.0
        && left.2 == right.2
        && left.1.ident.as_ref().map(ToString::to_string)
            == right.1.ident.as_ref().map(ToString::to_string)
        && left.1.ty.to_token_stream().to_string() == right.1.ty.to_token_stream().to_string()
}

fn forward_checks(input: &syn::DeriveInput, old: u32, new: u32) -> syn::Result<TokenStream> {
    let incompatible = || {
        syn::Error::new_spanned(
            &input.ident,
            format!(
                "forward compatibility {old} -> {new} cannot preserve the declared field layout"
            ),
        )
    };
    match &input.data {
        syn::Data::Struct(data) => {
            let older = active_fields(&data.fields, old)?;
            let newer = active_fields(&data.fields, new)?;
            if older.len() > newer.len() || !older.iter().zip(&newer).all(|(a, b)| same_field(a, b))
            {
                return Err(incompatible());
            }
            if older.len() == newer.len() {
                return Ok(TokenStream::new());
            }
            let checks = (1usize..=16).map(|width| {
                let last = older.last().map(|(_, field, child)| {
                    let ty = &field.ty;
                    quote::quote! {
                        assert!(matches!(::alkahest::stack_size_versioned::<#ty, #width, #child>(), ::alkahest::SizeBound::Exact(_)),
                            "forward extension requires an exact stack size for the previous last field");
                    }
                });
                quote::quote! {
                    assert!(<Self as ::alkahest::Formula<#old>>::INHABITED || !<Self as ::alkahest::Formula<#new>>::INHABITED,
                        "forward compatibility cannot add values to an uninhabited reader");
                    assert!(
                        (matches!(<<Self as ::alkahest::Formula<#old>>::StackSize<#width> as ::alkahest::SizeType>::VALUE, ::alkahest::SizeBound::Exact(_))
                            && matches!(<<Self as ::alkahest::Formula<#old>>::HeapSize<#width> as ::alkahest::SizeType>::VALUE, ::alkahest::SizeBound::Exact(0)))
                        == (matches!(<<Self as ::alkahest::Formula<#new>>::StackSize<#width> as ::alkahest::SizeType>::VALUE, ::alkahest::SizeBound::Exact(_))
                            && matches!(<<Self as ::alkahest::Formula<#new>>::HeapSize<#width> as ::alkahest::SizeType>::VALUE, ::alkahest::SizeBound::Exact(0))),
                        "forward compatibility requires the same root encoding mode");
                    #last
                }
            });
            Ok(quote::quote!(#(#checks)*))
        }
        syn::Data::Enum(data) => {
            let variants = |version| {
                data.variants
                    .iter()
                    .filter_map(
                        |variant| match crate::args::variant_added_in(&variant.attrs) {
                            Ok(added) if added <= version => Some(Ok(variant)),
                            Ok(_) => None,
                            Err(error) => Some(Err(error)),
                        },
                    )
                    .collect::<syn::Result<Vec<_>>>()
            };
            let older = variants(old)?;
            let newer = variants(new)?;
            if older.len() != newer.len() {
                return Err(incompatible());
            }
            for (a, b) in older.iter().zip(&newer) {
                let af = active_fields(&a.fields, old)?;
                let bf = active_fields(&b.fields, new)?;
                if a.ident != b.ident
                    || af.len() != bf.len()
                    || !af.iter().zip(&bf).all(|(a, b)| same_field(a, b))
                {
                    return Err(incompatible());
                }
            }
            Ok(TokenStream::new())
        }
        syn::Data::Union(_) => Err(incompatible()),
    }
}

fn version_selection(
    input: &syn::DeriveInput,
    generics: &syn::Generics,
    args: &FormulaArgs,
    range: crate::args::FormulaVersionRange,
) -> syn::Result<TokenStream> {
    let mut checks = TokenStream::new();
    let mut checked = std::collections::BTreeSet::new();
    for interval in &args.forward_compatible {
        for old in range
            .iter()
            .filter(|v| interval.start <= *v && *v <= interval.end)
        {
            for new in range.iter().filter(|v| old < *v && *v <= interval.end) {
                if checked.insert((old, new)) {
                    checks.extend(forward_checks(input, old, new)?);
                }
            }
        }
    }
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let implementations = range.iter().map(|local| {
        let backward = args.backward_compatible.iter().filter(|r| r.start <= local && local <= r.end).map(|r| {
            let start = r.start.max(range.start);
            quote::quote!(if #start <= wire && wire < #local { return ::alkahest::private::Some(wire); })
        });
        let forward = args.forward_compatible.iter().filter(|r| r.start <= local && local <= r.end).map(|r| {
            let end = r.end;
            quote::quote!(if #local < wire && wire <= #end { return ::alkahest::private::Some(#local); })
        });
        quote::quote! {
            impl #impl_generics ::alkahest::VersionedFormula<#local> for #name #ty_generics #where_clause {
                fn compatible_version(wire: u32) -> ::alkahest::private::Option<u32> {
                    const { Self::__ALKAHEST_VERIFY_FORWARD }
                    if wire == #local { return ::alkahest::private::Some(#local); }
                    #(#backward)*
                    #(#forward)*
                    ::alkahest::private::None
                }
            }
        }
    });
    Ok(quote::quote! {
        #[doc(hidden)]
        impl #impl_generics #name #ty_generics #where_clause {
            const __ALKAHEST_VERIFY_FORWARD: () = { #checks };
        }
        #(#implementations)*
    })
}

pub fn derive_impl(input: syn::DeriveInput, args: FormulaArgs) -> syn::Result<TokenStream> {
    let range = crate::args::formula_versions(&args.version, &args.versions)?;
    validate_annotations(&input.data)?;
    let revisions = range
        .iter()
        .map(|version| {
            resolve_data(&input.data, version).map(|(data, children)| (version, data, children))
        })
        .collect::<syn::Result<Vec<_>>>()?;
    let mut generics = formula_generics(&input, range)?;
    if let Some(where_clause) = &args.where_clause {
        generics
            .make_where_clause()
            .predicates
            .extend(where_clause.predicates.iter().cloned());
    }
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let mut tokens = version_selection(&input, &generics, &args, range)?;
    for (version, data, children) in revisions {
        let source_indices = source_indices(&input.data, version)?;
        let full_helpers = full_field_helpers(&input, version)?;
        tokens.extend(quote::quote! {
            #[doc(hidden)]
            #[allow(non_upper_case_globals)]
            impl #impl_generics #ident #ty_generics #where_clause { #full_helpers }
        });
        match data {
            syn::Data::Struct(data) => match data.fields {
                syn::Fields::Unit => derive_unit(
                    input.ident.clone(),
                    generics.clone(),
                    version,
                    false,
                    &mut tokens,
                ),
                syn::Fields::Unnamed(fields) => derive_tuple(
                    input.ident.clone(),
                    generics.clone(),
                    fields.unnamed.into_iter().map(|f| f.ty),
                    version,
                    &children[0],
                    &source_indices[0],
                    false,
                    &mut tokens,
                ),
                syn::Fields::Named(fields) => derive_record(
                    input.ident.clone(),
                    generics.clone(),
                    fields.named.into_iter().map(|f| (f.ident.unwrap(), f.ty)),
                    version,
                    &children[0],
                    false,
                    &mut tokens,
                ),
            },
            syn::Data::Enum(data) => derive_enum(
                input.ident.clone(),
                generics.clone(),
                data.variants.into_iter().map(|variant| {
                    let name = variant.ident;
                    match variant.fields {
                        syn::Fields::Unit => (name, VarianFormula::Unit),
                        syn::Fields::Unnamed(fields) => (
                            name,
                            VarianFormula::Tuple(fields.unnamed.into_iter().map(|f| f.ty)),
                        ),
                        syn::Fields::Named(fields) => (
                            name,
                            VarianFormula::Record(
                                fields.named.into_iter().map(|f| (f.ident.unwrap(), f.ty)),
                            ),
                        ),
                    }
                }),
                version,
                &children,
                &source_indices,
                false,
                &mut tokens,
            ),
            syn::Data::Union(_) => unreachable!(),
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod history_tests {
    use crate::args::{DeserializeArgs, DeserializeDeriveArgs, SerializeArgs, SerializeDeriveArgs};

    #[test]
    fn absent_self_fields_require_explicit_data_representation() {
        for input in [
            syn::parse_quote!(
                struct Data {
                    first: u8,
                    #[alkahest(removed in 1)]
                    old: u8,
                }
            ),
            syn::parse_quote!(
                struct Data(u8, #[alkahest(added in 2)] u8);
            ),
            syn::parse_quote!(
                enum Data {
                    Value {
                        #[alkahest(removed in 1)]
                        old: u8,
                    },
                }
            ),
        ] {
            let args: DeserializeDeriveArgs = syn::parse_quote!(version = 1);
            let err = crate::deserialize::derive_impl(input, DeserializeArgs::from_derive(args))
                .unwrap_err();
            assert!(err.to_string().contains("requires a separate data type"));
        }
    }

    #[test]
    fn self_serializer_rejects_variants_outside_selected_revision() {
        let input = syn::parse_quote!(
            enum Data {
                Active,
                #[alkahest(added in 2)]
                Future,
            }
        );
        let args: SerializeDeriveArgs = syn::parse_quote!(version = 1);
        let err =
            crate::serialize::derive_impl(input, SerializeArgs::from_derive(args)).unwrap_err();
        assert!(
            err.to_string()
                .contains("a variant absent from the selected formula version")
        );
    }
}
