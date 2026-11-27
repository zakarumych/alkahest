use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream};
use quote::{ToTokens, TokenStreamExt};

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

pub(crate) fn contains_token(
    tokens: TokenStream,
    matches: &impl Fn(&proc_macro2::TokenTree) -> bool,
) -> bool {
    tokens.into_iter().any(|token| match token {
        proc_macro2::TokenTree::Group(group) => contains_token(group.stream(), matches),
        token => matches(&token),
    })
}

fn needs_field_bound(ty: &syn::Type, generics: &syn::Generics, self_name: &Ident) -> bool {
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
    variant: Option<&Ident>,
    idx: usize,
    name: Option<&Ident>,
) -> Ident {
    let field = name
        .map(ToString::to_string)
        .unwrap_or_else(|| idx.to_string());
    match variant {
        Some(variant) => {
            quote::format_ident!("__alkahest_field_{}_{}", variant, field)
        }
        None => quote::format_ident!("__alkahest_field_{}", field),
    }
}

pub(crate) fn generic_fields(input: &syn::DeriveInput) -> impl Iterator<Item = &syn::Type> {
    crate::args::fields(&input.data)
        .into_iter()
        .map(|field| &field.ty)
        .filter(|ty| needs_field_bound(ty, &input.generics, &input.ident))
}

pub(crate) fn add_formula_bounds(input: &syn::DeriveInput, generics: &mut syn::Generics) {
    for param in input.generics.type_params() {
        let ident = &param.ident;
        generics
            .make_where_clause()
            .predicates
            .push(syn::parse_quote!(#ident: 'static));
    }
    for ty in generic_fields(input) {
        generics
            .make_where_clause()
            .predicates
            .push(syn::parse_quote!(#ty: ::alkahest::Element));
    }
}

fn field_helpers(variant: Option<&Ident>, fields: &syn::Fields) -> TokenStream {
    let helpers = fields.iter().enumerate().map(|(idx, field)| {
        let name = field_helper_name(variant, idx, field.ident.as_ref());
        let ty = &field.ty;
        quote::quote! {
            #[doc(hidden)]
            #[allow(non_snake_case)]
            pub fn #name() -> ::alkahest::private::WithElement<#ty> {
                ::alkahest::private::with_element::<(), #ty>(|_| unreachable!())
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

fn derive_unit(ident: syn::Ident, generics: syn::Generics, tokens: &mut TokenStream) {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    tokens.extend(quote::quote! {
        impl #impl_generics ::alkahest::Formula for #ident #ty_generics #where_clause {
            type StackSize<const __SIZE_BYTES: usize> = ::alkahest::ExactSize<0>;
            type HeapSize<const __SIZE_BYTES: usize> = ::alkahest::ExactSize<0>;

            const INHABITED: bool = true;
        }
    });
}

fn derive_tuple(
    ident: syn::Ident,
    generics: syn::Generics,
    fields: impl Iterator<Item = syn::Type>,
    tokens: &mut TokenStream,
) {
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSize", ident);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSize", ident);

    let size_generics = make_size_generics(&generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    // Extract information about each field
    let fields = fields.map(|element| {
        let stack_size = quote::quote! {
            ::alkahest::stack_size::<#element, __SIZE_BYTES>()
        };

        let heap_size = quote::quote! {
            ::alkahest::heap_size::<#element, __SIZE_BYTES>()
        };

        let inhabited = quote::quote! {
            ::alkahest::inhabited::<#element>()
        };

        (stack_size, heap_size, inhabited)
    });

    let (field_stack_sizes, field_heap_sizes, field_inhabiteds): (Vec<_>, Vec<_>, Vec<_>) =
        fields.collect();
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

        impl #formula_impl_generics ::alkahest::Formula for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = #stack_size_ident #size_ty_generics;
            type HeapSize<const __SIZE_BYTES: usize> = #heap_size_ident #size_ty_generics;

            const INHABITED: bool = #inhabited;
        }
    });
}

fn derive_record(
    ident: syn::Ident,
    generics: syn::Generics,
    fields: impl Iterator<Item = (Ident, syn::Type)>,
    tokens: &mut TokenStream,
) {
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSize", ident);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSize", ident);

    let size_generics = make_size_generics(&generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    // Extract information about each field
    let fields = fields.map(|(name, element)| {
        let stack_size = quote::quote! {
            ::alkahest::stack_size::<#element, __SIZE_BYTES>()
        };

        let heap_size = quote::quote! {
            ::alkahest::heap_size::<#element, __SIZE_BYTES>()
        };

        let inhabited = quote::quote! {
            ::alkahest::inhabited::<#element>()
        };

        (name, stack_size, heap_size, inhabited)
    });

    let (field_names, field_stack_sizes, field_heap_sizes, field_inhabiteds): (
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
        .map(|name| quote::format_ident!("__ALKAHEST_ORDER_OF_{}", name));

    let fields_order = (0..field_names.len()).map(proc_macro2::Literal::usize_unsuffixed);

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

        }

        impl #formula_impl_generics ::alkahest::Formula for #ident #formula_ty_generics #formula_where_clause {
            type StackSize<const __SIZE_BYTES: usize> = #stack_size_ident #size_ty_generics;
            type HeapSize<const __SIZE_BYTES: usize> = #heap_size_ident #size_ty_generics;
            const INHABITED: bool = #inhabited;
        }
    });
}

fn derive_enum(
    ident: syn::Ident,
    generics: syn::Generics,
    data: &syn::DataEnum,
    tokens: &mut TokenStream,
) {
    let stack_size_ident = quote::format_ident!("__Alkahest_{}StackSize", ident);
    let heap_size_ident = quote::format_ident!("__Alkahest_{}HeapSize", ident);

    let size_generics = make_size_generics(&generics);

    let (formula_impl_generics, formula_ty_generics, formula_where_clause) =
        generics.split_for_impl();

    let (size_impl_generics, size_ty_generics, size_where_clause) = size_generics.split_for_impl();

    let size_fields = SizeFields(&generics);

    let variants = data.variants.iter().map(|variant| {
        let name = &variant.ident;
        let mut elements = variant.fields.iter().map(|field| &field.ty);
        let (stack_size, heap_size, inhabited) = match elements.next() {
            None => (
                quote::quote!(::alkahest::SizeBound::Exact(0)),
                quote::quote!(::alkahest::SizeBound::Exact(0)),
                VariantInhabited::True,
            ),
            Some(first) => {
                let rest: Vec<_> = elements.collect();
                (
                    quote::quote! { ::alkahest::stack_size::<#first, __SIZE_BYTES>() #(.add(::alkahest::stack_size::<#rest, __SIZE_BYTES>()))* },
                    quote::quote! { ::alkahest::heap_size::<#first, __SIZE_BYTES>() #(.add(::alkahest::heap_size::<#rest, __SIZE_BYTES>()))* },
                    VariantInhabited::Expr(quote::quote!(::alkahest::inhabited::<#first>() #(&& ::alkahest::inhabited::<#rest>())*)),
                )
            }
        };
        let orders: TokenStream = variant.fields.iter().enumerate().filter_map(|(idx, field)| {
            let field = field.ident.as_ref()?;
            let order = quote::format_ident!("__ALKAHEST_ORDER_OF_{}_{}", name, field);
            Some(quote::quote!(pub const #order: usize = #idx;))
        }).collect();
        (name, stack_size, heap_size, inhabited, orders)
    });
    let (
        variant_names,
        variant_stack_sizes,
        variant_heap_sizes,
        variant_inhabiteds,
        variant_fields_orders,
    ): (Vec<_>, Vec<_>, Vec<_>, Vec<_>, Vec<_>) = variants.collect();

    let variant_count = variant_names.len();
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
                    ::alkahest::private::None => ::alkahest::SizeBound::Exact(::alkahest::private::discriminant_size(<#ident #formula_ty_generics>::__ALKAHEST_DISCRIMINANT_COUNT)),
                    ::alkahest::private::Some(size) => size.add(::alkahest::SizeBound::Exact(::alkahest::private::discriminant_size(<#ident #formula_ty_generics>::__ALKAHEST_DISCRIMINANT_COUNT))),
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
        .map(|name| quote::format_ident!("__ALKAHEST_DISCRIMINANT_OF_{}", name));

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

    tokens.extend(quote::quote! {
        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        impl #formula_impl_generics #ident #formula_ty_generics #formula_where_clause {
            #(
                pub const #variant_discriminant_names: usize = #variant_discriminants;
            )*

            #(#variant_fields_orders)*

            pub const __ALKAHEST_VARIANT_COUNT: usize = #variant_count;
            pub const __ALKAHEST_DISCRIMINANT_COUNT: usize = #discriminant_count;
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

        impl #formula_impl_generics ::alkahest::Formula for #ident #formula_ty_generics #formula_where_clause {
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

pub fn derive_impl(
    input: syn::DeriveInput,
    args: FormulaArgs,
) -> syn::Result<proc_macro2::TokenStream> {
    crate::args::check_member_attributes(&input.data)?;
    let mut generics = input.generics.clone();
    add_formula_bounds(&input, &mut generics);
    if let Some(clause) = args.where_clause {
        generics
            .make_where_clause()
            .predicates
            .extend(clause.predicates);
    }
    let helpers = match &input.data {
        syn::Data::Struct(data) => field_helpers(None, &data.fields),
        syn::Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| field_helpers(Some(&variant.ident), &variant.fields))
            .collect(),
        syn::Data::Union(_) => TokenStream::new(),
    };
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let ident = &input.ident;
    let mut tokens = quote::quote! {
        #[doc(hidden)]
        impl #impl_generics #ident #ty_generics #where_clause { #helpers }
    };
    match input.data {
        syn::Data::Union(union) => Err(syn::Error::new_spanned(
            union.union_token,
            "Alkahest does not support unions",
        )),
        syn::Data::Struct(data) => match data.fields {
            syn::Fields::Unit => {
                derive_unit(input.ident, generics, &mut tokens);
                Ok(tokens)
            }
            syn::Fields::Unnamed(fields) => {
                derive_tuple(
                    input.ident,
                    generics,
                    fields.unnamed.into_iter().map(|f| f.ty),
                    &mut tokens,
                );
                Ok(tokens)
            }
            syn::Fields::Named(fields) => {
                derive_record(
                    input.ident,
                    generics,
                    fields.named.into_iter().map(|f| (f.ident.unwrap(), f.ty)),
                    &mut tokens,
                );
                Ok(tokens)
            }
        },
        syn::Data::Enum(data) => {
            derive_enum(input.ident, generics, &data, &mut tokens);
            Ok(tokens)
        }
    }
}
