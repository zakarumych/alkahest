use std::borrow::Cow;

use proc_macro2::TokenStream;

use crate::args::{DeserializeArgs, DeserializeDeriveArgs};

pub(crate) fn derive(item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);

    let args = match get_args(&input.attrs) {
        Ok(args) => DeserializeArgs::from_derive(args),
        Err(err) => {
            return proc_macro::TokenStream::from(err.to_compile_error());
        }
    };

    match derive_impl(input, args) {
        Ok(tokens) => tokens.into(),
        Err(err) => proc_macro::TokenStream::from(err.to_compile_error()),
    }
}

fn get_args(attrs: &[syn::Attribute]) -> syn::Result<DeserializeDeriveArgs> {
    crate::args::derive_args(attrs)
}

fn with_element(
    formula: &syn::Path,
    variant: Option<&syn::Ident>,
    idx: usize,
    field: &syn::Field,
) -> TokenStream {
    let helper = crate::formula::field_helper_name(variant, idx, field.ident.as_ref());
    quote::quote! { <#formula>::#helper() }
}

fn bind_self_fields(
    ty: &syn::Ident,
    variant: Option<&syn::Ident>,
    fields: &syn::Fields,
) -> TokenStream {
    let variant = variant.into_iter();
    match fields {
        syn::Fields::Named(fields) => {
            let iter = fields.named.iter().map(|f| f.ident.as_ref().unwrap());
            quote::quote! {
                #ty #(:: #variant)* { #(ref mut #iter),* }
            }
        }
        syn::Fields::Unnamed(fields) => {
            let iter = fields
                .unnamed
                .iter()
                .enumerate()
                .map(|(idx, _)| quote::format_ident!("__alkahest_field_{}", idx));
            quote::quote! {
                #ty #(:: #variant)* ( #(ref mut #iter),* )
            }
        }
        syn::Fields::Unit => quote::quote! {
            #ty #(:: #variant)*
        },
    }
}

fn build_self_fields(
    ty: &syn::Ident,
    variant: Option<&syn::Ident>,
    fields: &syn::Fields,
) -> TokenStream {
    let variant = variant.into_iter();
    match fields {
        syn::Fields::Named(fields) => {
            let iter = fields.named.iter().map(|f| f.ident.as_ref().unwrap());
            quote::quote! {
                #ty #(:: #variant)* { #(#iter),* }
            }
        }
        syn::Fields::Unnamed(fields) => {
            let iter = fields
                .unnamed
                .iter()
                .enumerate()
                .map(|(idx, _)| quote::format_ident!("__alkahest_field_{}", idx));
            quote::quote! {
                #ty #(:: #variant)* ( #(#iter),* )
            }
        }
        syn::Fields::Unit => quote::quote! {
            #ty #(:: #variant)*
        },
    }
}

fn bound_field(idx: usize, field: &syn::Field) -> Cow<'_, syn::Ident> {
    match &field.ident {
        Some(ident) => Cow::Borrowed(ident),
        None => Cow::Owned(quote::format_ident!("__alkahest_field_{}", idx)),
    }
}

fn field_reads(
    fields: &syn::Fields,
    formula: &syn::Path,
    variant: Option<&syn::Ident>,
) -> (TokenStream, TokenStream, TokenStream) {
    let mut reads = TokenStream::new();
    let mut in_place = TokenStream::new();
    let mut checks = TokenStream::new();
    for (idx, field) in fields.iter().enumerate() {
        let bound = bound_field(idx, field);
        if let Some(name) = &field.ident {
            let order = match variant {
                Some(variant) => quote::format_ident!("__ALKAHEST_ORDER_OF_{}_{}", variant, name),
                None => quote::format_ident!("__ALKAHEST_ORDER_OF_{}", name),
            };
            checks.extend(quote::quote! { const { assert!(<#formula>::#order == #idx); } });
        }
        let element = with_element(formula, variant, idx, field);
        reads.extend(quote::quote!(let #bound = ::alkahest::simple_try!(#element.deserialize(&mut __deserializer));));
        in_place.extend(quote::quote!(::alkahest::simple_try!(#element.deserialize_in_place(#bound, &mut __deserializer));));
    }
    (reads, in_place, checks)
}

pub fn derive_impl(input: syn::DeriveInput, args: DeserializeArgs) -> syn::Result<TokenStream> {
    crate::args::check_member_attributes(&input.data)?;
    let formula = &args.formula;
    let name = &input.ident;
    let mut generics = args.merge_generics(&input.generics);
    if formula.is_ident("Self") {
        crate::formula::add_formula_bounds(&input, &mut generics);
        let lifetime = args.deserializer_lifetime();
        for ty in crate::formula::generic_fields(&input) {
            generics.make_where_clause().predicates.push(syn::parse_quote!(#ty: ::alkahest::Deserialize<#lifetime, <#ty as ::alkahest::Element>::Formula>));
        }
    }
    let lifetime_generics = args.with_de_lifetime(&generics);
    let lifetime = args.deserializer_lifetime();
    let (_, ty_generics, _) = input.generics.split_for_impl();
    let (impl_generics, _, where_clause) = lifetime_generics.split_for_impl();
    match &input.data {
        syn::Data::Struct(data) => {
            let (reads, in_place, checks) = field_reads(&data.fields, formula, None);
            let build = build_self_fields(name, None, &data.fields);
            let bind = bind_self_fields(name, None, &data.fields);
            Ok(quote::quote! {
                impl #impl_generics ::alkahest::Deserialize<#lifetime, #formula> for #name #ty_generics #where_clause {
                    #[inline]
                    fn deserialize<__Deserializer>(mut __deserializer: __Deserializer) -> ::alkahest::private::Result<Self, ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        #checks
                        #reads
                        ::alkahest::private::Ok(#build)
                    }
                    #[inline]
                    fn deserialize_in_place<__Deserializer>(&mut self, mut __deserializer: __Deserializer) -> ::alkahest::private::Result<(), ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        #checks
                        let #bind = *self;
                        #in_place
                        ::alkahest::private::Ok(())
                    }
                }
            })
        }
        syn::Data::Enum(data) => {
            let coverage_check = if formula.is_ident("Self") {
                TokenStream::new()
            } else {
                let count = data.variants.len();
                let assertion = quote::quote! {
                    assert!(#count == <#formula>::__ALKAHEST_VARIANT_COUNT,
                        "data type omits a variant present in the formula");
                };
                let needs_impl_scope =
                    crate::formula::contains_token(quote::quote!(#formula), &|token| match token {
                        proc_macro2::TokenTree::Ident(ident) => {
                            ident == "Self"
                                || lifetime_generics.params.iter().any(|param| {
                                    let name = match param {
                                        syn::GenericParam::Type(param) => &param.ident,
                                        syn::GenericParam::Const(param) => &param.ident,
                                        syn::GenericParam::Lifetime(param) => &param.lifetime.ident,
                                    };
                                    ident == name
                                })
                        }
                        proc_macro2::TokenTree::Punct(punct) => punct.as_char() == '!',
                        _ => false,
                    });
                if needs_impl_scope {
                    quote::quote!(const { #assertion })
                } else {
                    quote::quote!(const _: () = { #assertion };)
                }
            };
            let mut decode_variants = TokenStream::new();
            let mut in_place_variants = TokenStream::new();
            for variant in &data.variants {
                let tag = quote::format_ident!("__ALKAHEST_DISCRIMINANT_OF_{}", variant.ident);
                let (reads, in_place, checks) =
                    field_reads(&variant.fields, formula, Some(&variant.ident));
                let build = build_self_fields(name, Some(&variant.ident), &variant.fields);
                let bind = bind_self_fields(name, Some(&variant.ident), &variant.fields);
                decode_variants.extend(quote::quote! {
                    if __discriminant == <#formula>::#tag {
                        #checks
                        #reads
                        return ::alkahest::private::Ok(#build);
                    }
                });
                in_place_variants.extend(quote::quote! {
                    #bind if __discriminant == <#formula>::#tag => {
                        #checks
                        #in_place
                        return ::alkahest::private::Ok(());
                    }
                });
            }
            Ok(quote::quote! {
                impl #impl_generics ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula> for #name #ty_generics #where_clause {
                    #[inline]
                    fn deserialize_enum_variant<__Deserializer>(__discriminant: usize, mut __deserializer: __Deserializer) -> ::alkahest::private::Result<Self, ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        #coverage_check
                        #decode_variants
                        ::alkahest::private::Err(::alkahest::DeserializeError::WrongVariant(__discriminant))
                    }
                }
                impl #impl_generics ::alkahest::Deserialize<#lifetime, #formula> for #name #ty_generics #where_clause {
                    #[inline]
                    fn deserialize<__Deserializer>(mut __deserializer: __Deserializer) -> ::alkahest::private::Result<Self, ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        let __discriminant = ::alkahest::simple_try!(::alkahest::private::deserialize_discriminant(<#formula>::__ALKAHEST_DISCRIMINANT_COUNT, &mut __deserializer));
                        <Self as ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula>>::deserialize_enum_variant(__discriminant, __deserializer)
                    }
                    #[inline]
                    fn deserialize_in_place<__Deserializer>(&mut self, mut __deserializer: __Deserializer) -> ::alkahest::private::Result<(), ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        let __discriminant = ::alkahest::simple_try!(::alkahest::private::deserialize_discriminant(<#formula>::__ALKAHEST_DISCRIMINANT_COUNT, &mut __deserializer));
                        match *self {
                            #in_place_variants
                            _ => {
                                *self = ::alkahest::simple_try!(<Self as ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula>>::deserialize_enum_variant(__discriminant, __deserializer));
                                ::alkahest::private::Ok(())
                            }
                        }
                    }
                }
            })
        }
        _ => Err(syn::Error::new_spanned(
            name,
            "Deserialize can only be derived for structs and enums",
        )),
    }
}
