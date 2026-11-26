use std::borrow::Cow;

use proc_easy::EasyMaybe;
use proc_macro2::TokenStream;

use crate::args::{SerializeArgs, SerializeDeriveArgs};

pub(crate) fn derive(item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);

    let args = match get_args(&input.attrs) {
        Ok(args) => SerializeArgs::from_derive(args),
        Err(err) => {
            return proc_macro::TokenStream::from(err.to_compile_error());
        }
    };

    match derive_impl(input, args) {
        Ok(tokens) => tokens.into(),
        Err(err) => proc_macro::TokenStream::from(err.to_compile_error()),
    }
}

fn get_args(attrs: &[syn::Attribute]) -> syn::Result<SerializeDeriveArgs> {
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
    version: u32,
    own_formula: bool,
) -> TokenStream {
    let variant = variant.into_iter();
    match fields {
        syn::Fields::Named(fields) => {
            let iter = fields
                .named
                .iter()
                .filter(|field| {
                    !own_formula
                        || crate::args::field_timeline(&field.attrs)
                            .expect("validated field timeline")
                            .version_at(version)
                            .is_some()
                })
                .map(|f| f.ident.as_ref().unwrap());
            quote::quote! {
                #ty #(:: #variant)* { #(ref #iter,)* .. }
            }
        }
        syn::Fields::Unnamed(fields) => {
            let iter = fields.unnamed.iter().enumerate().map(|(idx, field)| {
                if own_formula
                    && crate::args::field_timeline(&field.attrs)
                        .expect("validated field timeline")
                        .version_at(version)
                        .is_none()
                {
                    quote::quote!(_)
                } else {
                    let name = quote::format_ident!("__alkahest_field_{}", idx);
                    quote::quote!(ref #name)
                }
            });
            quote::quote! {
                #ty #(:: #variant)* ( #(#iter),* )
            }
        }
        syn::Fields::Unit => quote::quote! {
            #ty #(:: #variant)*
        },
    }
}

fn active_fields(
    fields: &syn::Fields,
    version: u32,
    own_formula: bool,
) -> syn::Result<Vec<(usize, &syn::Field)>> {
    fields
        .iter()
        .enumerate()
        .filter_map(|(idx, field)| {
            if !own_formula {
                return Some(Ok((idx, field)));
            }
            match crate::args::field_timeline(&field.attrs) {
                Ok(timeline) if timeline.version_at(version).is_some() => Some(Ok((idx, field))),
                Ok(_) => None,
                Err(err) => Some(Err(err)),
            }
        })
        .collect()
}

fn bound_field(idx: usize, field: &syn::Field) -> Cow<'_, syn::Ident> {
    match &field.ident {
        Some(ident) => Cow::Borrowed(ident),
        None => Cow::Owned(quote::format_ident!("__alkahest_field_{}", idx)),
    }
}

pub fn derive_impl(
    input: syn::DeriveInput,
    args: SerializeArgs,
) -> syn::Result<proc_macro2::TokenStream> {
    let version = crate::args::local_version(&args.version, &args.versions)?;
    crate::formula::validate_annotations(&input.data)?;
    if !args.formula.is_ident("Self") {
        if !args.forward_compatible.is_empty() || !args.backward_compatible.is_empty() {
            return Err(syn::Error::new_spanned(
                &args.formula,
                "compatibility declarations belong on the formula",
            ));
        }
        crate::formula::reject_field_annotations(&input.data)?;
    }
    let formula = &args.formula;
    let name = &input.ident;
    let discriminant_count = crate::formula::discriminant_count_name(version);
    if formula.is_ident("Self") {
        if let syn::Data::Enum(data) = &input.data {
            for variant in &data.variants {
                if crate::args::variant_added_in(&variant.attrs)? > version {
                    return Err(syn::Error::new_spanned(
                        variant,
                        "a variant absent from the selected formula version requires a separate data type",
                    ));
                }
            }
        }
    }
    let variant = match &args.variant {
        EasyMaybe::Nothing => None,
        EasyMaybe::Just(variant) => Some(&variant.ident),
    };

    let mut serialize_generics = args.merge_generics(&input.generics);
    if args.formula.is_ident("Self") {
        let range = crate::args::formula_versions(&args.version, &args.versions)?;
        if let Some(where_clause) = crate::formula::formula_generics(&input, range)?.where_clause {
            serialize_generics
                .make_where_clause()
                .predicates
                .extend(where_clause.predicates);
        }
    }

    let (_impl_generics, ty_generics, _where_clause) = input.generics.split_for_impl();
    let (impl_generics, _ty_generics, where_clause) = serialize_generics.split_for_impl();

    match input.data {
        syn::Data::Struct(data) => {
            let variant_idx_serialize = variant.map(|variant| {
                let idx = crate::formula::discriminant_name(version, variant);
                quote::quote! {
                    ::alkahest::simple_try!(::alkahest::private::serialize_discriminant(<#formula>::#idx, <#formula>::#discriminant_count, &mut __serializer));
                }
            });

            let add_discriminant_size = if variant.is_some() {
                quote::quote! {
                    __total_size.add_stack(::alkahest::private::discriminant_size(<#formula>::#discriminant_count));
                }
            } else {
                quote::quote! {}
            };

            let bind_self_fields =
                bind_self_fields(name, None, &data.fields, version, formula.is_ident("Self"));
            let active = active_fields(&data.fields, version, formula.is_ident("Self"))?;
            let fields = active.iter().enumerate().map(|(idx, &(source_idx, field))| {
                let check_idx = field.ident.as_ref().map(|name| {
                    let ident = match variant {
                        None => crate::formula::order_name(version, None, name),
                        Some(variant) => {
                            crate::formula::order_name(version, Some(variant), name)
                        }
                    };

                    quote::quote! {
                        const { assert!(<#formula>::#ident == #idx); }
                    }
                });

                let with_element = with_element(formula, version, variant, idx, field);
                let bound_field = bound_field(source_idx, field);

                let serialize = quote::quote! {
                    ::alkahest::simple_try!(#with_element .serialize(#bound_field, &mut __serializer));
                };

                let size_hint = if idx + 1 == active.len() {
                    quote::quote!(size_hint)
                } else {
                    quote::quote!(size_hint_padded)
                };
                let add_size_hint = quote::quote! {
                    __total_size += ::alkahest::simple_some!(#with_element.#size_hint::<_, __SIZE_BYTES>(#bound_field));
                };

                (serialize, add_size_hint, check_idx)
            });

            let (fields_serialize, fields_add_size_hint, fields_check_idx): (
                Vec<_>,
                Vec<_>,
                Vec<_>,
            ) = fields.collect();

            Ok(quote::quote! {
                impl #impl_generics ::alkahest::Serialize<#formula, #version> for #name #ty_generics #where_clause {
                    #[inline]
                    fn serialize<__Serializer>(&self, mut __serializer: __Serializer) -> ::alkahest::private::Result<(), __Serializer::Error>
                    where
                        __Serializer: ::alkahest::Serializer,
                    {
                        #(#fields_check_idx)*

                        let #bind_self_fields = *self;
                        #variant_idx_serialize
                        #(#fields_serialize)*
                        Ok(())
                    }

                    #[inline]
                    fn size_hint<const __SIZE_BYTES: usize>(&self) -> Option<::alkahest::Sizes> {
                        let mut __total_size = ::alkahest::Sizes::ZERO;
                        let #bind_self_fields = *self;
                        #add_discriminant_size
                        #(#fields_add_size_hint)*
                        ::alkahest::private::Some(__total_size)
                    }
                }
            })
        }
        syn::Data::Enum(data) => {
            if variant.is_some() {
                return Err(syn::Error::new(
                    input.ident.span(),
                    "Cannot specify variant when deriving Serialize for enums",
                ));
            }

            let add_discriminant_size = quote::quote! {
                __total_size.add_stack(const { ::alkahest::private::discriminant_size(<#formula>::#discriminant_count) });
            };

            let variants = data.variants.iter().map(|data_variant| {
                let variant = &data_variant.ident;

                let variant_idx_serialize = {
                    let idx = crate::formula::discriminant_name(version, variant);
                    quote::quote! {
                        ::alkahest::simple_try!(::alkahest::private::serialize_discriminant(<#formula>::#idx, <#formula>::#discriminant_count, &mut __serializer));
                    }
                };

                let active = active_fields(&data_variant.fields, version, formula.is_ident("Self")).expect("validated field timelines");
                let fields = active.iter().enumerate().map(|(idx, &(source_idx, field))| {
                    let check_idx = field.ident.as_ref().map(|name| {
                        let ident = crate::formula::order_name(version, Some(variant), name);

                        quote::quote! {
                            const { assert!(<#formula>::#ident == #idx); }
                        }
                    });

                    let with_element = with_element(formula, version, Some(variant), idx, field);
                    let bound_field = bound_field(source_idx, field);

                    let serialize = quote::quote! {
                        ::alkahest::simple_try!(#with_element.serialize(#bound_field, &mut __serializer));
                    };

                    let size_hint = if idx + 1 == active.len() {
                        quote::quote!(size_hint)
                    } else {
                        quote::quote!(size_hint_padded)
                    };
                    let add_size_hint = quote::quote! {
                        __total_size += ::alkahest::simple_some!(#with_element.#size_hint::<_, __SIZE_BYTES>(#bound_field));
                    };

                    (serialize, add_size_hint, check_idx)
                });

                let (fields_serialize, fields_add_size_hint, fields_check_idx): (Vec<_>, Vec<_>, Vec<_>) = fields.collect();

                let bind_self_fields = bind_self_fields(name, Some(variant), &data_variant.fields, version, formula.is_ident("Self"));

                let variant_serialize = quote::quote! {
                    #bind_self_fields => {
                        #(#fields_check_idx)*
                        #variant_idx_serialize
                        #(#fields_serialize)*
                        Ok(())
                    }
                };

                let variant_size_hint = quote::quote! {
                    #bind_self_fields => {
                        #(#fields_add_size_hint)*
                    }
                };

                (variant_serialize, variant_size_hint)
            });

            let (variants_serialize, variants_size_hint): (Vec<_>, Vec<_>) = variants.unzip();

            Ok(quote::quote! {
                impl #impl_generics ::alkahest::Serialize<#formula, #version> for #name #ty_generics #where_clause {
                    #[inline]
                    fn serialize<__Serializer>(&self, mut __serializer: __Serializer) -> ::alkahest::private::Result<(), __Serializer::Error>
                    where
                        __Serializer: ::alkahest::Serializer,
                    {
                        match *self {
                            #(#variants_serialize)*
                        }
                    }

                    #[inline]
                    fn size_hint<const __SIZE_BYTES: usize>(&self) -> Option<::alkahest::Sizes> {
                        let mut __total_size = ::alkahest::Sizes::ZERO;
                        #add_discriminant_size

                        match *self {
                            #(#variants_size_hint)*
                        }

                        ::alkahest::private::Some(__total_size)
                    }
                }
            })
        }
        _ => Err(syn::Error::new(
            input.ident.span(),
            "Serialize can only be derived for structs and enums",
        )),
    }
}
