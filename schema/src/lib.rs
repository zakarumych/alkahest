//! Source verification for authored Formula and Mixture declarations.
//!
//! No application code or runtime description is loaded. Source identities are
//! module-qualified formula names. Compile the application too: actual codec
//! and Default bounds, and custom codec semantics, remain separate obligations.
use quote::{ToTokens, quote};
use serde::Serialize;
use std::{collections::BTreeMap, fmt, path::Path};
use syn::ext::IdentExt;

#[allow(dead_code)]
#[path = "../../proc/src/args.rs"]
mod args;

pub const MAX_SOURCE_BYTES: usize = 32 * 1024 * 1024;
#[derive(Debug)]
pub struct Error(String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<syn::Error> for Error {
    fn from(value: syn::Error) -> Self {
        Self(value.to_string())
    }
}
fn invalid(message: impl Into<String>) -> Error {
    Error(message.into())
}

#[derive(Clone, Debug, Serialize)]
pub struct Violation {
    pub id: String,
    pub path: String,
    pub message: String,
}

/// Parsed source definitions, used only by the offline checker.
pub struct Source {
    formulas: BTreeMap<String, Declaration>,
}
struct Declaration {
    input: syn::DeriveInput,
    range: args::FormulaVersionRange,
    forward: Vec<args::CompatibilityRangeArg>,
    backward: Vec<args::CompatibilityRangeArg>,
}

impl Source {
    /// Parse a source file. The `.alk` extension selects the formula language.
    pub fn parse(path: impl AsRef<Path>, source: &str) -> Result<Self, Error> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(invalid("source exceeds 32 MiB"));
        }
        let mut result = Self {
            formulas: BTreeMap::new(),
        };
        if path.as_ref().extension().is_some_and(|ext| ext == "alk") {
            let module = alkahest_parse::parse_module(source.to_owned())
                .map_err(|err| invalid(format!(".alk: {err}")))?;
            if !module.imports.is_empty() {
                return Err(invalid(
                    "unsupported .alk imports; provide definitions together",
                ));
            }
            for definition in module.definitions.iter() {
                result.add("", lower_alk(definition)?)?;
            }
        } else {
            result.items("", syn::parse_file(source)?.items)?;
        }
        if result.formulas.is_empty() {
            return Err(invalid("no Formula or Mixture declarations found"));
        }
        for (name, declaration) in &result.formulas {
            if declaration.range.end - declaration.range.start > 4095 {
                return Err(invalid(format!(
                    "{name}: source checker supports at most 4096 retained revisions"
                )));
            }
            for version in declaration.range.iter() {
                result.layout(name, version, &mut Vec::new())?;
            }
        }
        Ok(result)
    }
    fn items(&mut self, module: &str, items: Vec<syn::Item>) -> Result<(), Error> {
        for item in items {
            match item {
                syn::Item::Struct(item) => {
                    let input = syn::parse2(quote!(#item))?;
                    if is_formula(&input)? {
                        self.add(module, input)?;
                    }
                }
                syn::Item::Enum(item) => {
                    let input = syn::parse2(quote!(#item))?;
                    if is_formula(&input)? {
                        self.add(module, input)?;
                    }
                }
                syn::Item::Mod(item) => {
                    if item.attrs.iter().any(conditional) {
                        return Err(invalid("conditional modules are unsupported"));
                    }
                    let name = qualified(module, &item.ident.unraw().to_string());
                    let (_, items) = item.content.ok_or_else(|| {
                        invalid(format!(
                            "external module {name} is unsupported; provide inline definitions"
                        ))
                    })?;
                    self.items(&name, items)?;
                }
                syn::Item::Impl(item)
                    if item.trait_.as_ref().is_some_and(|(path, _)| {
                        path.segments.last().is_some_and(|s| {
                            matches!(
                                s.ident.to_string().as_str(),
                                "Formula" | "Serialize" | "Deserialize"
                            )
                        })
                    }) =>
                {
                    return Err(invalid(
                        "manual Formula/Serialize/Deserialize implementations require semantic verification and are unsupported",
                    ));
                }
                syn::Item::Macro(_) => return Err(invalid("item macro expansion is unsupported")),
                syn::Item::Type(_) | syn::Item::Use(_) => {
                    return Err(invalid(
                        "type aliases and use imports are unsupported; use fully qualified derives/builtins and local formula definitions",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn add(&mut self, module: &str, mut input: syn::DeriveInput) -> Result<(), Error> {
        let name = qualified(module, &input.ident.unraw().to_string());
        if matches!(
            input.ident.unraw().to_string().as_str(),
            "u8" | "u16"
                | "u32"
                | "u64"
                | "u128"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "i128"
                | "f32"
                | "f64"
                | "bool"
                | "String"
                | "Str"
                | "Option"
                | "Vec"
                | "List"
                | "Array"
                | "Indirect"
                | "Never"
        ) {
            return Err(invalid(
                "formula names shadowing builtin types are unsupported",
            ));
        }
        if !input.generics.params.is_empty() || input.attrs.iter().any(conditional) {
            return Err(invalid(format!(
                "{name}: generic or conditional formula verification is unsupported"
            )));
        }
        normalize_attributes(&mut input.attrs)?;
        let options: args::FormulaDeriveArgs = args::derive_args(&input.attrs)?;
        let range = args::formula_versions(&options.version, &options.versions)?;
        if options.where_clause.is_some() {
            return Err(invalid(format!(
                "{name}: custom where clauses are unsupported"
            )));
        }
        for fields in field_groups(&input.data) {
            for field in fields {
                if field.attrs.iter().any(conditional) {
                    return Err(invalid(format!("{name}: conditional field is unsupported")));
                }
                args::field_timeline(&field.attrs)?;
                args::field_default(&field.attrs)?;
            }
        }
        if let syn::Data::Enum(data) = &input.data {
            for variant in &data.variants {
                if variant.discriminant.is_some() || variant.attrs.iter().any(conditional) {
                    return Err(invalid(format!(
                        "{name}: explicit or conditional enum discriminants are unsupported"
                    )));
                }
                args::variant_added_in(&variant.attrs)?;
            }
        }
        let declaration = Declaration {
            input,
            range,
            forward: options.forward_compatible,
            backward: options.backward_compatible,
        };
        if self.formulas.insert(name.clone(), declaration).is_some() {
            return Err(invalid(format!("duplicate formula {name}")));
        }
        Ok(())
    }
    fn layout(&self, name: &str, version: u32, stack: &mut Vec<String>) -> Result<Layout, Error> {
        if stack.iter().any(|old| old == name) {
            return Err(invalid(format!(
                "{name}: recursive formula verification is unsupported"
            )));
        }
        let declaration = self.formulas.get(name).ok_or_else(|| {
            invalid(format!(
                "unresolved formula {name}; aliases and external definitions are unsupported"
            ))
        })?;
        if version < declaration.range.start || version > declaration.range.end {
            return Err(invalid(format!(
                "{name}: child version {version} is not implemented"
            )));
        }
        stack.push(name.into());
        let result = match &declaration.input.data {
            syn::Data::Struct(data) => {
                Layout::Record(self.fields(name, &data.fields, version, stack)?)
            }
            syn::Data::Enum(data) => {
                let mut variants = Vec::new();
                for variant in &data.variants {
                    if args::variant_added_in(&variant.attrs)? <= version {
                        variants.push((
                            variant.ident.unraw().to_string(),
                            self.fields(name, &variant.fields, version, stack)?,
                        ));
                    }
                }
                Layout::Enum(variants)
            }
            _ => return Err(invalid("unions are unsupported")),
        };
        stack.pop();
        Ok(result)
    }
    fn fields(
        &self,
        parent: &str,
        fields: &syn::Fields,
        version: u32,
        stack: &mut Vec<String>,
    ) -> Result<Vec<Field>, Error> {
        fields
            .iter()
            .enumerate()
            .filter_map(|(index, field)| {
                let pin = match args::field_timeline(&field.attrs) {
                    Ok(timeline) => timeline.version_at(version),
                    Err(err) => return Some(Err(err.into())),
                }?;
                Some(self.element(parent, &field.ty, pin, stack).map(|element| {
                    Field {
                        name: field
                            .ident
                            .as_ref()
                            .map(|name| name.unraw().to_string())
                            .unwrap_or_else(|| index.to_string()),
                        pin,
                        element,
                    }
                }))
            })
            .collect()
    }
    fn element(
        &self,
        parent: &str,
        ty: &syn::Type,
        version: u32,
        stack: &mut Vec<String>,
    ) -> Result<Element, Error> {
        match ty {
            syn::Type::Tuple(tuple) if version == 0 => Ok(Element::Tuple(
                tuple
                    .elems
                    .iter()
                    .map(|ty| self.element(parent, ty, 0, stack))
                    .collect::<Result<_, _>>()?,
            )),
            syn::Type::Array(array) if version == 0 => Ok(Element::Array(
                Box::new(self.element(parent, &array.elem, 0, stack)?),
                literal_usize(&array.len)?,
            )),
            syn::Type::Path(path) if path.qself.is_none() => {
                let last = path
                    .path
                    .segments
                    .last()
                    .ok_or_else(|| invalid("empty type path"))?;
                let ident = last.ident.unraw().to_string();
                let spelling = path
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.unraw().to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                let primitive = matches!(
                    ident.as_str(),
                    "u8" | "u16"
                        | "u32"
                        | "u64"
                        | "u128"
                        | "i8"
                        | "i16"
                        | "i32"
                        | "i64"
                        | "i128"
                        | "f32"
                        | "f64"
                        | "bool"
                        | "String"
                        | "Str"
                );
                if primitive && last.arguments.is_empty() {
                    if path.path.segments.len() > 1
                        && !path
                            .path
                            .segments
                            .iter()
                            .take(path.path.segments.len() - 1)
                            .all(|segment| {
                                matches!(
                                    segment.ident.unraw().to_string().as_str(),
                                    "alkahest" | "alkahest_core" | "private" | "std" | "string"
                                )
                            })
                    {
                        return Err(invalid("unresolved qualified builtin name"));
                    }
                    if version != 0 {
                        return Err(invalid("builtins support only version 0"));
                    }
                    return Ok(if ident == "String" {
                        Element::Indirect(Box::new(Element::Builtin("Str".into())))
                    } else {
                        Element::Builtin(ident)
                    });
                }
                if ident == "Never" {
                    return Err(invalid(
                        "Never/inhabitation-dependent tag verification is unsupported",
                    ));
                }
                if matches!(
                    ident.as_str(),
                    "Indirect" | "Option" | "Vec" | "List" | "Array"
                ) {
                    let supported_path = path.path.segments.len() == 1
                        || (path.path.segments.len() == 2
                            && matches!(
                                path.path.segments[0].ident.to_string().as_str(),
                                "alkahest" | "alkahest_core"
                            ))
                        || matches!(
                            spelling.as_str(),
                            "std::option::Option"
                                | "core::option::Option"
                                | "std::vec::Vec"
                                | "alloc::vec::Vec"
                        );
                    if !supported_path {
                        return Err(invalid("unresolved qualified container name"));
                    }
                    let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
                        return Err(invalid("container requires generic arguments"));
                    };
                    let mut arguments = arguments.args.iter();
                    let Some(syn::GenericArgument::Type(inner)) = arguments.next() else {
                        return Err(invalid("container requires an element type"));
                    };
                    if ident == "Indirect" {
                        if arguments.next().is_some() {
                            return Err(invalid("Indirect requires one argument"));
                        }
                        return Ok(Element::Indirect(Box::new(
                            self.element(parent, inner, version, stack)?,
                        )));
                    }
                    if version != 0 {
                        return Err(invalid("builtin containers support only version 0"));
                    }
                    let element = Box::new(self.element(parent, inner, 0, stack)?);
                    return match ident.as_str() {
                        "Option" if arguments.next().is_none() => Ok(Element::Option(element)),
                        "Vec" if arguments.next().is_none() => Ok(Element::Indirect(Box::new(
                            Element::List(element, 0, usize::MAX),
                        ))),
                        "Array" => {
                            let Some(syn::GenericArgument::Const(length)) = arguments.next() else {
                                return Err(invalid("Array requires literal length"));
                            };
                            let length = literal_usize(length)?;
                            if arguments.next().is_some() {
                                return Err(invalid("too many Array arguments"));
                            }
                            Ok(Element::Array(element, length))
                        }
                        "List" => {
                            let bounds = arguments
                                .map(|arg| match arg {
                                    syn::GenericArgument::Const(expr) => literal_usize(expr),
                                    _ => Err(invalid("List bounds must be literals")),
                                })
                                .collect::<Result<Vec<_>, _>>()?;
                            let (min, max) = match bounds.as_slice() {
                                [] => (0, u32::MAX as usize),
                                [min] => (*min, u32::MAX as usize),
                                [min, max] => (*min, *max),
                                _ => return Err(invalid("too many List arguments")),
                            };
                            if min > max {
                                return Err(invalid("reversed List bounds"));
                            }
                            Ok(Element::List(element, min, max))
                        }
                        _ => Err(invalid("unsupported container arguments")),
                    };
                }
                if path
                    .path
                    .segments
                    .iter()
                    .any(|segment| !segment.arguments.is_empty())
                {
                    return Err(invalid("generic child verification is unsupported"));
                }
                let names: Vec<String> = path
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.unraw().to_string())
                    .collect();
                let module = parent.rsplit_once("::").map_or("", |(module, _)| module);
                let target = match names.first().map(String::as_str) {
                    Some("crate") => names[1..].join("::"),
                    Some("self") => qualified(module, &names[1..].join("::")),
                    Some("super") => return Err(invalid("super child paths are unsupported")),
                    _ => qualified(module, &names.join("::")),
                };
                Ok(Element::Formula(
                    target.clone(),
                    version,
                    Box::new(self.layout(&target, version, stack)?),
                ))
            }
            _ => Err(invalid(format!(
                "unsupported formula element {}",
                ty.to_token_stream()
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Layout {
    Record(Vec<Field>),
    Enum(Vec<(String, Vec<Field>)>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Field {
    name: String,
    pin: u32,
    element: Element,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Element {
    Builtin(String),
    Tuple(Vec<Element>),
    Array(Box<Element>, usize),
    Option(Box<Element>),
    List(Box<Element>, usize, usize),
    Indirect(Box<Element>),
    Formula(String, u32, Box<Layout>),
}
impl Element {
    fn fixed_trivial(&self) -> bool {
        match self {
            Self::Builtin(name) => name != "Str",
            Self::Tuple(elements) => elements.iter().all(Self::fixed_trivial),
            Self::Array(element, _) => element.fixed_trivial(),
            Self::Formula(_, _, layout) => {
                matches!(&**layout,Layout::Record(fields) if fields.iter().all(|field|field.element.fixed_trivial()))
            }
            _ => false,
        }
    }
    fn known_indirect_string(&self) -> bool {
        matches!(self,Self::Indirect(inner) if matches!(&**inner,Self::Builtin(name) if name=="Str"))
    }
}
fn forward(reader: &Layout, writer: &Layout) -> bool {
    if reader == writer {
        return true;
    }
    match (reader, writer) {
        (Layout::Record(old), Layout::Record(new)) => {
            if old.len() > new.len() || old != &new[..old.len()] {
                return false;
            }
            if old
                .iter()
                .chain(new)
                .all(|field| field.element.fixed_trivial())
            {
                return true;
            }
            // Indirect strings have an exact address stack slot and a nontrivial
            // root in every address width. Other complex extensions fail closed.
            old.iter()
                .any(|field| field.element.known_indirect_string())
                && old.iter().chain(new).all(|field| {
                    field.element.fixed_trivial() || field.element.known_indirect_string()
                })
        }
        _ => false,
    }
}

/// Compare retained published versions and declared compatibility promises.
/// Forward additions are proved for fixed trivial record prefixes. Other
/// layouts must remain equal; unsupported changes fail conservatively.
pub fn check(baseline: &Source, current: &Source) -> Result<Vec<Violation>, Error> {
    let mut violations = Vec::new();
    for (name, declaration) in &current.formulas {
        for interval in &declaration.forward {
            let start = interval.start.max(declaration.range.start);
            let end = interval.end.min(declaration.range.end);
            for reader in start..=end {
                for writer in reader..=end {
                    if !forward(
                        &current.layout(name, reader, &mut Vec::new())?,
                        &current.layout(name, writer, &mut Vec::new())?,
                    ) {
                        violation(
                            &mut violations,
                            name,
                            "forward",
                            format!(
                                "unproved reader {reader} -> writer {writer}: nested changes/nontrivial extensions need stronger proof"
                            ),
                        );
                    }
                }
            }
        }
    }
    for (name, old) in &baseline.formulas {
        let Some(new) = current.formulas.get(name) else {
            violation(
                &mut violations,
                name,
                "removed_formula",
                "published formula is missing",
            );
            continue;
        };
        if new.range.end < old.range.end {
            violation(
                &mut violations,
                name,
                "version",
                "current version decreased",
            );
        }
        if let syn::Data::Enum(old_enum) = &old.input.data {
            let syn::Data::Enum(new_enum) = &new.input.data else {
                violation(
                    &mut violations,
                    name,
                    "variants",
                    "published enum cannot become a record",
                );
                continue;
            };
            for variant in &old_enum.variants {
                let Some(next) = new_enum
                    .variants
                    .iter()
                    .find(|next| next.ident == variant.ident)
                else {
                    violation(
                        &mut violations,
                        name,
                        "variants",
                        format!(
                            "published variant {} was removed; variants may only be added",
                            variant.ident
                        ),
                    );
                    continue;
                };
                if args::variant_added_in(&variant.attrs)? != args::variant_added_in(&next.attrs)? {
                    violation(
                        &mut violations,
                        name,
                        "variants",
                        format!(
                            "introduction of published variant {} changed",
                            variant.ident
                        ),
                    );
                }
            }
        }
        if new.range.start > old.range.start && new.range.end <= old.range.end {
            violation(
                &mut violations,
                name,
                "version",
                "dropping history requires a current-version bump",
            );
        }
        for version in old.range.start.max(new.range.start)..=old.range.end.min(new.range.end) {
            if baseline.layout(name, version, &mut Vec::new())?
                != current.layout(name, version, &mut Vec::new())?
            {
                violation(
                    &mut violations,
                    name,
                    "immutable",
                    format!(
                        "published version {version} changed; bump outer version and exclude physically deleted history"
                    ),
                );
            }
        }
        preserve(baseline, current, name, old, new, true, &mut violations)?;
        preserve(baseline, current, name, old, new, false, &mut violations)?;
    }
    Ok(violations)
}
fn preserve(
    baseline: &Source,
    current: &Source,
    name: &str,
    old: &Declaration,
    new: &Declaration,
    is_forward: bool,
    violations: &mut Vec<Violation>,
) -> Result<(), Error> {
    let (old_ranges, new_ranges) = if is_forward {
        (&old.forward, &new.forward)
    } else {
        (&old.backward, &new.backward)
    };
    for interval in old_ranges {
        if new.range.start > interval.end {
            continue;
        }
        let successor = new_ranges.iter().find(|next| {
            next.start <= interval.end
                && next.end >= interval.end
                && next.start <= new.range.start.max(interval.start)
        });
        let Some(successor) = successor else {
            violation(
                violations,
                name,
                "promise",
                "published compatibility promise withdrawn or shortened",
            );
            continue;
        };
        if is_forward {
            for anchor in old.range.start.max(interval.start)..=old.range.end.min(interval.end) {
                let start = successor.start.max(new.range.start).max(anchor);
                let end = interval.end.min(new.range.end);
                let mut witness = false;
                for version in start..=end {
                    if forward(
                        &baseline.layout(name, anchor, &mut Vec::new())?,
                        &current.layout(name, version, &mut Vec::new())?,
                    ) {
                        witness = true;
                        break;
                    }
                }
                if !witness {
                    violation(
                        violations,
                        name,
                        "promise",
                        format!(
                            "published reader {anchor} has no retained compatible witness through {}",
                            interval.end
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}
fn violation(output: &mut Vec<Violation>, name: &str, path: &str, message: impl Into<String>) {
    output.push(Violation {
        id: name.into(),
        path: path.into(),
        message: message.into(),
    });
}
fn qualified(module: &str, name: &str) -> String {
    if module.is_empty() {
        name.into()
    } else {
        format!("{module}::{name}")
    }
}
fn conditional(attr: &syn::Attribute) -> bool {
    attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr")
}
fn field_groups(data: &syn::Data) -> Vec<&syn::Fields> {
    match data {
        syn::Data::Struct(data) => vec![&data.fields],
        syn::Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| &variant.fields)
            .collect(),
        _ => vec![],
    }
}
fn literal_usize(expr: &syn::Expr) -> Result<usize, Error> {
    if let syn::Expr::Lit(literal) = expr {
        if let syn::Lit::Int(integer) = &literal.lit {
            return integer.base10_parse().map_err(Into::into);
        }
    }
    Err(invalid("size bounds must be integer literals"))
}
fn is_formula(input: &syn::DeriveInput) -> Result<bool, Error> {
    for attr in &input.attrs {
        if attr.path().is_ident("derive") {
            let paths = attr.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            )?;
            if paths.iter().any(|path| {
                path.segments
                    .last()
                    .is_some_and(|s| matches!(s.ident.to_string().as_str(), "Formula" | "Mixture"))
            }) {
                return Ok(true);
            }
        }
        if attr.path().segments.last().is_some_and(|s|s.ident=="alkahest") && attr.meta.require_list()?.tokens.clone().into_iter().next().is_some_and(|token|matches!(token,proc_macro2::TokenTree::Ident(ident) if ident=="Formula"||ident=="Mixture")){return Ok(true);}
    }
    Ok(false)
}
fn normalize_attributes(attrs: &mut Vec<syn::Attribute>) -> Result<(), Error> {
    let mut result = Vec::new();
    for attr in attrs.drain(..) {
        if attr
            .path()
            .segments
            .last()
            .is_some_and(|s| s.ident == "alkahest")
        {
            let mut tokens: Vec<_> = attr
                .meta
                .require_list()?
                .tokens
                .clone()
                .into_iter()
                .collect();
            if tokens.first().is_some_and(|token|matches!(token,proc_macro2::TokenTree::Ident(ident) if ident=="Formula"||ident=="Mixture")){tokens.remove(0);if tokens.first().is_some_and(|token|matches!(token,proc_macro2::TokenTree::Punct(punct) if punct.as_char()==',')){tokens.remove(0);}}
        else if !attr.path().is_ident("alkahest"){return Err(invalid("stacked codec attribute macros are unsupported; use Formula/Mixture derives"));}
            let tokens: proc_macro2::TokenStream = tokens.into_iter().collect();
            result.push(syn::parse_quote!(#[alkahest(#tokens)]));
        }
    }
    *attrs = result;
    Ok(())
}

fn alk_attrs(annotations: &[alkahest_parse::Annotation]) -> Result<Vec<syn::Attribute>, Error> {
    annotations
        .iter()
        .map(|annotation| {
            let tokens: proc_macro2::TokenStream = annotation
                .arguments
                .parse()
                .map_err(|err| invalid(format!(".alk annotation: {err}")))?;
            Ok(syn::parse_quote!(#[alkahest(#tokens)]))
        })
        .collect()
}
fn alk_element(element: &alkahest_parse::Element, nested: bool) -> Result<syn::Type, Error> {
    use alkahest_parse::{Builtin, ElementKind};
    if nested && !element.annotations.is_empty() {
        return Err(invalid("nested builtin annotations are unsupported"));
    }
    let ty = match &element.kind {
        ElementKind::Builtin(builtin) => {
            let name = match builtin {
                Builtin::Bool => "bool",
                Builtin::U8 => "u8",
                Builtin::U16 => "u16",
                Builtin::U32 => "u32",
                Builtin::U64 => "u64",
                Builtin::U128 => "u128",
                Builtin::I8 => "i8",
                Builtin::I16 => "i16",
                Builtin::I32 => "i32",
                Builtin::I64 => "i64",
                Builtin::I128 => "i128",
                Builtin::F32 => "f32",
                Builtin::F64 => "f64",
                Builtin::String => "Str",
                Builtin::Never => "Never",
            };
            syn::parse_str(name)?
        }
        ElementKind::Symbol(path) => {
            let mut names: Vec<&str> = path.path().collect();
            names.push(path.name());
            if names.iter().any(|name| name.is_empty()) {
                return Err(invalid("relative .alk paths are unsupported"));
            }
            syn::parse_str(&names.join("::"))?
        }
        ElementKind::Option(inner) => {
            let inner = alk_element(inner, true)?;
            syn::parse_quote!(Option<#inner>)
        }
        ElementKind::Tuple(tuple) => {
            let fields = tuple
                .elements
                .iter()
                .map(|element| alk_element(element, true))
                .collect::<Result<Vec<_>, _>>()?;
            syn::parse_quote!((#(#fields,)*))
        }
        ElementKind::List(list) => {
            let inner = alk_element(&list.element, true)?;
            let min = proc_macro2::Literal::u32_unsuffixed(list.min_len);
            let max = proc_macro2::Literal::u32_unsuffixed(list.max_len);
            if list.min_len == list.max_len {
                syn::parse_quote!(Array<#inner,#min>)
            } else {
                syn::parse_quote!(List<#inner,#min,#max>)
            }
        }
    };
    Ok(if element.indirect {
        syn::parse_quote!(Indirect<#ty>)
    } else {
        ty
    })
}
fn alk_tuple(tuple: &alkahest_parse::Tuple) -> Result<proc_macro2::TokenStream, Error> {
    let fields = tuple
        .elements
        .iter()
        .map(|element| {
            let attrs = alk_attrs(&element.annotations)?;
            let ty = alk_element(element, false)?;
            Ok(quote!(#(#attrs)* #ty))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(quote!((#(#fields,)*)))
}
fn alk_record(record: &alkahest_parse::Record) -> Result<proc_macro2::TokenStream, Error> {
    let fields = record
        .fields
        .iter()
        .map(|field| {
            let attrs = alk_attrs(&field.element.annotations)?;
            let ty = alk_element(&field.element, false)?;
            let name = syn::Ident::new(field.name.as_str(), proc_macro2::Span::call_site());
            Ok(quote!(#(#attrs)* #name:#ty))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(quote!({#(#fields,)*}))
}
fn lower_alk(definition: &alkahest_parse::Definition) -> Result<syn::DeriveInput, Error> {
    use alkahest_parse::{Formula, Variant};
    if !definition.generics.is_empty() {
        return Err(invalid("generic .alk verification is unsupported"));
    }
    let attrs = alk_attrs(&definition.annotations)?;
    let name = syn::Ident::new(definition.name.as_str(), proc_macro2::Span::call_site());
    let tokens = match &definition.formula {
        Formula::Unit => quote!(#(#attrs)* struct #name;),
        Formula::Tuple(tuple) => {
            let fields = alk_tuple(tuple)?;
            quote!(#(#attrs)* struct #name #fields;)
        }
        Formula::Record(record) => {
            let fields = alk_record(record)?;
            quote!(#(#attrs)* struct #name #fields)
        }
        Formula::Variants(variants) => {
            let variants = variants
                .0
                .iter()
                .map(|variant| {
                    let attrs = alk_attrs(&variant.annotations)?;
                    let name =
                        syn::Ident::new(variant.name.as_str(), proc_macro2::Span::call_site());
                    let fields = match &variant.variant {
                        Variant::Unit => quote!(),
                        Variant::Tuple(tuple) => alk_tuple(tuple)?,
                        Variant::Record(record) => alk_record(record)?,
                    };
                    Ok(quote!(#(#attrs)* #name #fields))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            quote!(#(#attrs)* enum #name{#(#variants,)*})
        }
    };
    syn::parse2(tokens).map_err(Into::into)
}
