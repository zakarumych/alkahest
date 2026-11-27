use alkahest_parse::{
    Builtin, Definition, Element, ElementKind, Formula, ImportTree, Module, NamedVariant, Path,
    Record, Tuple, Variant, Variants,
};
use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream};
use quote::{ToTokens, TokenStreamExt};
use syn::punctuated::Punctuated;

fn path_to_tokens(path: &Path) -> syn::Path {
    let name = path.name();
    let mut path = path.path().peekable();

    let (leading_colon, first_segment) = match path.peek() {
        Some(&"") => {
            path.next();
            match path.peek() {
                Some(&"") => {
                    path.next();
                    match path.peek() {
                        Some(&"") => {
                            path.next();

                            if let Some(&"") = path.peek() {
                                panic!(
                                    "Invalid path: cannot have more than 3 leading empty segments"
                                );
                            }

                            // External path with leading `::`
                            (Some(syn::Token![::](Span::call_site())), None)
                        }

                        _ => {
                            // crate root path with leading `crate`
                            (None, Some(Ident::new("crate", Span::call_site())))
                        }
                    }
                }
                _ => {
                    // Parent path with leading `super`
                    (None, Some(Ident::new("super", Span::call_site())))
                }
            }
        }
        _ => {
            // Normal path.
            (None, None)
        }
    };

    let mut segments = Punctuated::new();
    if let Some(first_segment) = first_segment {
        segments.push(syn::PathSegment {
            ident: first_segment,
            arguments: syn::PathArguments::None,
        });
    }

    segments.extend(path.map(|seg| syn::PathSegment {
        ident: Ident::new(seg, Span::call_site()),
        arguments: syn::PathArguments::None,
    }));

    segments.push(syn::PathSegment {
        ident: Ident::new(name, Span::call_site()),
        arguments: syn::PathArguments::None,
    });

    syn::Path {
        leading_colon,
        segments,
    }
}

fn symbol_in_alkahest(symbol: &str) -> syn::Path {
    syn::Path {
        leading_colon: Some(syn::Token![::](Span::call_site())),
        segments: [
            syn::PathSegment {
                ident: Ident::new("alkahest", Span::call_site()),
                arguments: syn::PathArguments::None,
            },
            syn::PathSegment {
                ident: Ident::new(symbol, Span::call_site()),
                arguments: syn::PathArguments::None,
            },
        ]
        .into_iter()
        .collect(),
    }
}

fn symbol_in_alkahest_private(symbol: &str) -> syn::Path {
    syn::Path {
        leading_colon: Some(syn::Token![::](Span::call_site())),
        segments: [
            syn::PathSegment {
                ident: Ident::new("alkahest", Span::call_site()),
                arguments: syn::PathArguments::None,
            },
            syn::PathSegment {
                ident: Ident::new("private", Span::call_site()),
                arguments: syn::PathArguments::None,
            },
            syn::PathSegment {
                ident: Ident::new(symbol, Span::call_site()),
                arguments: syn::PathArguments::None,
            },
        ]
        .into_iter()
        .collect(),
    }
}

fn builtin_to_tokens(builtin: Builtin) -> syn::Type {
    syn::Type::Path(syn::TypePath {
        attrs: Vec::new(),
        qself: None,
        path: match builtin {
            Builtin::Never => symbol_in_alkahest("Never"),
            Builtin::Bool => symbol_in_alkahest_private("bool"),
            Builtin::U8 => symbol_in_alkahest_private("u8"),
            Builtin::U16 => symbol_in_alkahest_private("u16"),
            Builtin::U32 => symbol_in_alkahest_private("u32"),
            Builtin::U64 => symbol_in_alkahest_private("u64"),
            Builtin::U128 => symbol_in_alkahest_private("u128"),
            Builtin::I8 => symbol_in_alkahest_private("i8"),
            Builtin::I16 => symbol_in_alkahest_private("i16"),
            Builtin::I32 => symbol_in_alkahest_private("i32"),
            Builtin::I64 => symbol_in_alkahest_private("i64"),
            Builtin::I128 => symbol_in_alkahest_private("i128"),
            Builtin::F32 => symbol_in_alkahest_private("f32"),
            Builtin::F64 => symbol_in_alkahest_private("f64"),
            Builtin::String => symbol_in_alkahest("Str"),
        },
    })
}

fn element_to_tokens(element: &Element) -> syn::Type {
    let ty = match &element.kind {
        ElementKind::Builtin(builtin) => builtin_to_tokens(*builtin),
        ElementKind::Symbol(symbol) => {
            let path = path_to_tokens(symbol);
            syn::parse_quote!(#path)
        }
        ElementKind::Option(inner) => {
            let inner = element_to_tokens(inner);
            syn::parse_quote!(Option<#inner>)
        }
        ElementKind::List(list) => {
            let inner = element_to_tokens(&list.element);
            let min = proc_macro2::Literal::u32_unsuffixed(list.min_len);
            let max = proc_macro2::Literal::u32_unsuffixed(list.max_len);
            if list.min_len == list.max_len {
                syn::parse_quote!(::alkahest::Array<#inner, #min>)
            } else {
                syn::parse_quote!(::alkahest::List<#inner, #min, #max>)
            }
        }
        ElementKind::Tuple(tuple) => {
            let elements = tuple.elements.iter().map(element_to_tokens);
            syn::parse_quote!((#(#elements,)*))
        }
    };
    if element.indirect {
        syn::parse_quote!(::alkahest::Indirect<#ty>)
    } else {
        ty
    }
}

fn tuple_fields(tuple: &Tuple, public: bool) -> TokenStream {
    let visibility = public.then(|| quote::quote!(pub));
    let fields = tuple.elements.iter().map(element_to_tokens);
    quote::quote!((#(#visibility #fields,)*))
}

fn record_fields(record: &Record, public: bool) -> TokenStream {
    let visibility = public.then(|| quote::quote!(pub));
    let fields = record.fields.iter().map(|field| {
        let ty = element_to_tokens(&field.element);
        let name = Ident::new(field.name.as_str(), Span::call_site());
        quote::quote!(#visibility #name: #ty)
    });
    quote::quote!({#(#fields,)*})
}

fn variant_to_tokens(variant: &NamedVariant) -> TokenStream {
    let name = Ident::new(variant.name.as_str(), Span::call_site());
    let fields = match &variant.variant {
        Variant::Unit => TokenStream::new(),
        Variant::Tuple(tuple) => tuple_fields(tuple, false),
        Variant::Record(record) => record_fields(record, false),
    };
    quote::quote!(#name #fields)
}

fn make_generics(definition: &Definition) -> syn::Generics {
    let mut generics = syn::Generics::default();
    if !definition.generics.is_empty() {
        generics.lt_token = Some(Default::default());
        generics.gt_token = Some(Default::default());
    }
    for param in definition.generics.iter() {
        let ident = Ident::new(param.as_str(), Span::call_site());
        generics.params.push(syn::parse_quote!(#ident));
    }
    generics
}

pub fn definition_to_tokens(definition: &Definition, tokens: &mut TokenStream) -> syn::Result<()> {
    let ident = Ident::new(definition.name.as_str(), Span::call_site());
    let generics = make_generics(definition);
    let declaration = match &definition.formula {
        Formula::Unit => quote::quote!(pub struct #ident #generics;),
        Formula::Tuple(tuple) => {
            let fields = tuple_fields(tuple, true);
            quote::quote!(pub struct #ident #generics #fields;)
        }
        Formula::Record(record) => {
            let fields = record_fields(record, true);
            quote::quote!(pub struct #ident #generics #fields)
        }
        Formula::Variants(Variants(variants)) => {
            let variants = variants.iter().map(variant_to_tokens);
            quote::quote!(pub enum #ident #generics {#(#variants,)*})
        }
    };
    let input: syn::DeriveInput = syn::parse2(declaration.clone())?;
    let implementation = crate::formula::derive_impl(
        input,
        crate::args::FormulaArgs::from_derive(Default::default()),
    )?;
    if matches!(definition.formula, Formula::Unit) && !generics.params.is_empty() {
        let params = generics.type_params().map(|param| &param.ident);
        tokens.extend(quote::quote!(pub struct #ident #generics (::alkahest::private::PhantomData<(#(#params,)*)>);));
    } else {
        tokens.extend(declaration);
    }
    tokens.extend(implementation);
    Ok(())
}

pub fn import_to_tokens(import: &ImportTree, tokens: &mut TokenStream) {
    path_to_tokens(&import.path).to_tokens(tokens);

    if let Some(branches) = &import.branches {
        tokens.append(Punct::new(':', Spacing::Joint));
        tokens.append(Punct::new(':', Spacing::Alone));

        tokens.append(Group::new(Delimiter::Brace, {
            let mut tokens = TokenStream::new();
            for sub_import in branches.iter() {
                import_to_tokens(sub_import, &mut tokens);
                tokens.append(Punct::new(',', Spacing::Alone));
            }
            tokens
        }));
    }
}

pub fn module_to_tokens(module: &Module, tokens: &mut TokenStream) -> syn::Result<()> {
    for import in module.imports.iter() {
        tokens.append(Ident::new("use", Span::call_site()));
        import_to_tokens(import, tokens);
        tokens.append(Punct::new(';', Spacing::Alone));
    }
    for definition in module.definitions.iter() {
        definition_to_tokens(definition, tokens)?;
    }
    Ok(())
}

pub fn module_from_path(
    path: &std::path::Path,
    span: Span,
) -> Result<alkahest_parse::Module, syn::Error> {
    let module_source = std::fs::read_to_string(path)
        .map_err(|err| syn::Error::new(span, format!("Failed to read module file: {}", err)))?;

    let module = alkahest_parse::parse_module(module_source)
        .map_err(|err| syn::Error::new(span, format!("Failed to parse module file: {}", err)))?;

    Ok(module)
}
