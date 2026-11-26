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
    version: u32,
    variant: Option<&syn::Ident>,
    idx: usize,
    field: &syn::Field,
) -> TokenStream {
    let helper = crate::formula::field_helper_name(version, variant, idx, field.ident.as_ref());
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

fn revision_generics(
    input: &syn::DeriveInput,
    args: &DeserializeArgs,
    version: u32,
) -> syn::Result<syn::Generics> {
    let mut generics = args.merge_generics(&input.generics);
    if args.formula.is_ident("Self") {
        let range = crate::args::formula_versions(&args.version, &args.versions)?;
        if let Some(where_clause) = crate::formula::formula_generics(input, range)?.where_clause {
            generics
                .make_where_clause()
                .predicates
                .extend(where_clause.predicates);
        }
        let lifetime = args.deserializer_lifetime();
        let fields: Vec<&syn::Fields> = match &input.data {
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
            syn::Data::Union(_) => Vec::new(),
        };
        for fields in fields {
            for field in fields {
                let ty = &field.ty;
                if let Some(child) = crate::args::field_timeline(&field.attrs)?.version_at(version)
                {
                    if crate::formula::needs_field_bound(ty, &input.generics, &input.ident) {
                        generics.make_where_clause().predicates.push(syn::parse_quote!(#ty: ::alkahest::Deserialize<#lifetime, <#ty as ::alkahest::Element<#child>>::Formula, #child>));
                    }
                } else if crate::args::field_default(&field.attrs)?.is_none() {
                    generics
                        .make_where_clause()
                        .predicates
                        .push(syn::parse_quote!(#ty: ::core::default::Default));
                }
            }
        }
    }
    Ok(generics)
}

fn field_reads(
    fields: &syn::Fields,
    formula: &syn::Path,
    version: u32,
    variant: Option<&syn::Ident>,
    full: bool,
    own_formula: bool,
) -> syn::Result<(TokenStream, TokenStream, TokenStream)> {
    let mut reads = TokenStream::new();
    let mut in_place = TokenStream::new();
    let mut checks = TokenStream::new();
    let mut prior_presence = Vec::new();
    for (idx, field) in fields.iter().enumerate() {
        let bound = bound_field(idx, field);
        if full {
            let helper =
                crate::formula::full_field_helper_name(version, variant, idx, field.ident.as_ref());
            let presence =
                crate::formula::full_presence_name(version, variant, idx, field.ident.as_ref());
            let order =
                crate::formula::full_order_name(version, variant, idx, field.ident.as_ref());
            let expected = quote::quote!(0usize #(+ (<#formula>::#prior_presence as usize))*);
            checks.extend(quote::quote! {
                const { assert!(!<#formula>::#presence || <#formula>::#order == #expected, "data fields must follow formula wire order"); }
            });
            prior_presence.push(presence);
            let fallback = crate::args::field_default(&field.attrs)?;
            let decode = match fallback {
                Some(expression) => {
                    quote::quote!(<#formula>::#helper().deserialize_or_else(&mut __deserializer, || { #expression }))
                }
                None => {
                    quote::quote!(<#formula>::#helper().deserialize_or_default(&mut __deserializer))
                }
            };
            reads.extend(quote::quote!(let #bound = ::alkahest::simple_try!(#decode);));
            if own_formula
                && crate::args::field_timeline(&field.attrs)?
                    .version_at(version)
                    .is_some()
            {
                in_place.extend(quote::quote!(::alkahest::simple_try!(<#formula>::#helper().deserialize_in_place(#bound, &mut __deserializer));));
            } else {
                in_place.extend(quote::quote!(*#bound = ::alkahest::simple_try!(#decode);));
            }
        } else {
            if let Some(name) = &field.ident {
                let order = crate::formula::order_name(version, variant, name);
                checks.extend(quote::quote!(
                    const {
                        assert!(<#formula>::#order == #idx);
                    }
                ));
            }
            let element = with_element(formula, version, variant, idx, field);
            reads.extend(quote::quote!(let #bound = ::alkahest::simple_try!(#element.deserialize(&mut __deserializer));));
            in_place.extend(quote::quote!(::alkahest::simple_try!(#element.deserialize_in_place(#bound, &mut __deserializer));));
        }
    }
    if full {
        let count = crate::formula::full_count_name(version, variant);
        checks.extend(quote::quote! {
            const { assert!(0usize #(+ (<#formula>::#prior_presence as usize))* == <#formula>::#count, "data type omits a field present in the selected formula version"); }
        });
    }
    Ok((reads, in_place, checks))
}

fn emit_revision(
    input: &syn::DeriveInput,
    args: &DeserializeArgs,
    version: u32,
    full: bool,
) -> syn::Result<TokenStream> {
    let formula = &args.formula;
    let name = &input.ident;
    let generics = revision_generics(input, args, version)?;
    let lifetime_generics = args.with_de_lifetime(&generics);
    let lifetime = args.deserializer_lifetime();
    let (_, ty_generics, _) = input.generics.split_for_impl();
    let (impl_generics, _, where_clause) = lifetime_generics.split_for_impl();
    match &input.data {
        syn::Data::Struct(data) => {
            let (reads, in_place, checks) = field_reads(
                &data.fields,
                formula,
                version,
                None,
                full,
                formula.is_ident("Self"),
            )?;
            let build = build_self_fields(name, None, &data.fields);
            let bind = bind_self_fields(name, None, &data.fields);
            Ok(quote::quote! {
                impl #impl_generics ::alkahest::Deserialize<#lifetime, #formula, #version> for #name #ty_generics #where_clause {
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
            let count = crate::formula::discriminant_count_name(version);
            let coverage_check = if formula.is_ident("Self") {
                TokenStream::new()
            } else {
                let count = crate::formula::variant_count_name(version);
                let present = data
                    .variants
                    .iter()
                    .map(|variant| crate::formula::variant_presence_name(version, &variant.ident));
                let assertion = quote::quote! {
                    assert!(0usize #(+ (<#formula>::#present as usize))* == <#formula>::#count,
                        "data type omits a variant present in the selected formula version");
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
                if formula.is_ident("Self")
                    && crate::args::variant_added_in(&variant.attrs)? > version
                {
                    continue;
                }
                let tag = if full {
                    crate::formula::full_discriminant_name(version, &variant.ident)
                } else {
                    crate::formula::discriminant_name(version, &variant.ident)
                };
                let (reads, in_place, checks) = field_reads(
                    &variant.fields,
                    formula,
                    version,
                    Some(&variant.ident),
                    full,
                    formula.is_ident("Self"),
                )?;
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
                impl #impl_generics ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula, #version> for #name #ty_generics #where_clause {
                    #[inline]
                    fn deserialize_enum_variant<__Deserializer>(__discriminant: usize, mut __deserializer: __Deserializer) -> ::alkahest::private::Result<Self, ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        #coverage_check
                        #decode_variants
                        ::alkahest::private::Err(::alkahest::DeserializeError::WrongVariant(__discriminant))
                    }
                }
                impl #impl_generics ::alkahest::Deserialize<#lifetime, #formula, #version> for #name #ty_generics #where_clause {
                    #[inline]
                    fn deserialize<__Deserializer>(mut __deserializer: __Deserializer) -> ::alkahest::private::Result<Self, ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        let __discriminant = ::alkahest::simple_try!(::alkahest::private::deserialize_discriminant(<#formula>::#count, &mut __deserializer));
                        <Self as ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula, #version>>::deserialize_enum_variant(__discriminant, __deserializer)
                    }
                    #[inline]
                    fn deserialize_in_place<__Deserializer>(&mut self, mut __deserializer: __Deserializer) -> ::alkahest::private::Result<(), ::alkahest::DeserializeError>
                    where __Deserializer: ::alkahest::Deserializer<#lifetime> {
                        let __discriminant = ::alkahest::simple_try!(::alkahest::private::deserialize_discriminant(<#formula>::#count, &mut __deserializer));
                        match *self {
                            #in_place_variants
                            _ => {
                                *self = ::alkahest::simple_try!(<Self as ::alkahest::private::DeserializeEnumVariant<#lifetime, #formula, #version>>::deserialize_enum_variant(__discriminant, __deserializer));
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

fn emit_backward_dispatch(
    input: &syn::DeriveInput,
    args: &DeserializeArgs,
    versions: &[u32],
    local: u32,
) -> syn::Result<TokenStream> {
    let formula = &args.formula;
    let name = &input.ident;
    let lifetime = args.deserializer_lifetime();
    let mut generics = args.merge_generics(&input.generics);
    generics
        .make_where_clause()
        .predicates
        .push(syn::parse_quote!(#formula: ::alkahest::VersionedFormula<#local>));
    for version in versions {
        generics
            .make_where_clause()
            .predicates
            .push(syn::parse_quote!(#formula: ::alkahest::Formula<#version>));
        generics
            .make_where_clause()
            .predicates
            .push(syn::parse_quote!(Self: ::alkahest::Deserialize<#lifetime, #formula, #version>));
    }
    let generics = args.with_de_lifetime(&generics);
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let (_, ty_generics, _) = input.generics.split_for_impl();
    let widths = (1usize..=16).map(|width| {
        let revisions = versions.iter().map(|version| quote::quote! {
            #version => {
                ::alkahest::versioned::validate_payload_length::<#formula, #width, #version>(input)?;
                ::alkahest::manual_size::deserialize_at_version::<#formula, Self, #width, #version>(input).map_err(::alkahest::VersionError::Codec)
            },
        });
        quote::quote!(#width => match wire_version { #(#revisions)* _ => ::alkahest::private::Err(::alkahest::VersionError::UnknownVersion(wire_version)) },)
    });
    Ok(quote::quote! {
        impl #impl_generics ::alkahest::BackwardDeserialize<#lifetime, #formula, #local> for #name #ty_generics #where_clause {
            fn deserialize_backward<const SIZE_BYTES: usize>(wire_version: u32, input: &#lifetime [u8]) -> ::alkahest::private::Result<Self, ::alkahest::VersionError<::alkahest::DeserializeError>> {
                ::alkahest::versioned::validate_backward_payload::<#formula, SIZE_BYTES, #local>(wire_version, input)?;
                match SIZE_BYTES {
                    #(#widths)*
                    _ => ::alkahest::private::Err(::alkahest::VersionError::UnsupportedSizeBytes(SIZE_BYTES)),
                }
            }
        }
    })
}

pub fn derive_impl(input: syn::DeriveInput, args: DeserializeArgs) -> syn::Result<TokenStream> {
    let range = crate::args::formula_versions(&args.version, &args.versions)?;
    let local = range.end;
    let own = args.formula.is_ident("Self");
    crate::formula::validate_annotations(&input.data)?;
    if !own {
        if !args.forward_compatible.is_empty() || !args.backward_compatible.is_empty() {
            return Err(syn::Error::new_spanned(
                &args.formula,
                "compatibility declarations belong on the formula",
            ));
        }
        crate::formula::reject_field_annotations(&input.data)?;
    }
    let mut versions: Vec<u32> = if own {
        range
            .iter()
            .filter(|version| {
                *version == local
                    || args.backward_compatible.iter().any(|interval| {
                        interval.start <= *version
                            && *version <= interval.end
                            && interval.start <= local
                            && local <= interval.end
                    })
            })
            .collect()
    } else if matches!(args.versions, proc_easy::EasyMaybe::Just(_)) {
        range.iter().collect()
    } else {
        vec![local]
    };
    versions.sort();
    let has_defaults = match &input.data {
        syn::Data::Struct(data) => data.fields.iter().any(|field| {
            crate::args::field_default(&field.attrs)
                .ok()
                .flatten()
                .is_some()
        }),
        syn::Data::Enum(data) => data
            .variants
            .iter()
            .flat_map(|variant| &variant.fields)
            .any(|field| {
                crate::args::field_default(&field.attrs)
                    .ok()
                    .flatten()
                    .is_some()
            }),
        syn::Data::Union(_) => false,
    };
    let full = own || matches!(args.versions, proc_easy::EasyMaybe::Just(_)) || has_defaults;
    if own
        && !args
            .backward_compatible
            .iter()
            .any(|interval| interval.start <= local && local <= interval.end)
    {
        let groups: Vec<&syn::Fields> = match &input.data {
            syn::Data::Struct(data) => vec![&data.fields],
            syn::Data::Enum(data) => data
                .variants
                .iter()
                .filter(|variant| {
                    crate::args::variant_added_in(&variant.attrs)
                        .expect("validated variant introduction")
                        <= local
                })
                .map(|variant| &variant.fields)
                .collect(),
            syn::Data::Union(_) => Vec::new(),
        };
        for fields in groups {
            for field in fields {
                if crate::args::field_timeline(&field.attrs)?
                    .version_at(local)
                    .is_none()
                    && crate::args::field_default(&field.attrs)?.is_none()
                {
                    return Err(syn::Error::new_spanned(
                        field,
                        "deserializing a declared field absent from the selected formula version requires a separate data type or explicit default",
                    ));
                }
            }
        }
    }
    let mut tokens = TokenStream::new();
    for version in &versions {
        tokens.extend(emit_revision(&input, &args, *version, full)?);
    }
    tokens.extend(emit_backward_dispatch(&input, &args, &versions, local)?);
    Ok(tokens)
}
