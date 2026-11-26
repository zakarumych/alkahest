use proc_easy::{EasyMaybe, EasyPeek};
use proc_macro2::Span;
use syn::{
    GenericParam, Ident, WherePredicate,
    parse::{Lookahead1, Parse},
    token::Comma,
};

proc_easy::easy_token!(path);
proc_easy::easy_token!(formula);
proc_easy::easy_token!(generate_module_file);
proc_easy::easy_token!(Formula);
proc_easy::easy_token!(Serialize);
proc_easy::easy_token!(Deserialize);
proc_easy::easy_token!(Mixture);

proc_easy::easy_argument_value! {
    pub struct ModulePath {
        path: path,
        pub module: syn::LitStr,
    }
}

proc_easy::easy_terminated! {
    @(Comma)
    pub struct ModuleArgs {
        pub path: Option<ModulePath>,
        pub generate_module_file: Option<generate_module_file>,
    }
}

proc_easy::easy_parse! {
    pub struct Variant {
        pub at: syn::Token![@],
        pub ident: syn::Ident,
    }
}

pub struct ForGenerics {
    pub _for: syn::Token![for],
    pub _lt: syn::Token![<],
    pub params: Vec<GenericParam>,
    pub _gt: syn::Token![>],
}

impl EasyPeek for ForGenerics {
    fn peek(lookahead1: &Lookahead1) -> bool {
        lookahead1.peek(syn::Token![for])
    }

    fn peek_stream(stream: syn::parse::ParseStream) -> bool {
        stream.peek(syn::Token![for])
    }
}

impl syn::parse::Parse for ForGenerics {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let _for = input.parse()?;
        let _lt = input.parse()?;

        let param = input.parse::<GenericParam>()?;
        let mut params = vec![param];

        while !input.peek(syn::Token![>]) {
            let _comma = input.parse::<Comma>()?;
            let param = input.parse::<GenericParam>()?;
            params.push(param);
        }

        let _gt = input.parse()?;

        Ok(ForGenerics {
            _for,
            _lt,
            params,
            _gt,
        })
    }
}

proc_easy::easy_token!(version);
#[derive(Clone)]
pub struct VersionArg {
    pub _version: version,
    pub _eq: syn::Token![=],
    pub value: syn::LitInt,
}

impl syn::parse::Parse for VersionArg {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let _version = input.parse()?;
        let (_eq, value) = if input.peek(syn::Token![=]) {
            (input.parse()?, input.parse()?)
        } else {
            let content;
            syn::parenthesized!(content in input);
            let value = content.parse()?;
            if !content.is_empty() {
                return Err(content.error("expected exactly one version number"));
            }
            (Default::default(), value)
        };
        Ok(Self {
            _version,
            _eq,
            value,
        })
    }
}
proc_easy::easy_parse! {
    #[derive(Clone)]
    pub struct TrailingVersion {
        pub _comma: syn::Token![,],
        pub version: VersionArg,
    }
}
proc_easy::easy_token!(versions);
proc_easy::easy_token!(added);
proc_easy::easy_token!(removed);
proc_easy::easy_token!(added_in);
proc_easy::easy_token!(forward_compatible);
proc_easy::easy_token!(backward_compatible);

#[derive(Clone, Copy, Debug)]
pub struct CompatibilityRangeArg {
    pub start: u32,
    pub end: u32,
    pub span: Span,
}

impl syn::parse::Parse for CompatibilityRangeArg {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let start = input.parse::<syn::LitInt>()?;
        let span = start.span();
        let start = start.base10_parse()?;
        input.parse::<syn::Token![..=]>()?;
        let end = input.parse::<syn::LitInt>()?.base10_parse()?;
        if start > end {
            return Err(syn::Error::new(span, "compatibility interval is empty"));
        }
        Ok(Self { start, end, span })
    }
}

fn validate_compatibility_ranges(
    ranges: &[CompatibilityRangeArg],
    minimum: u32,
) -> syn::Result<()> {
    for pair in ranges.windows(2) {
        if pair[1].start <= pair[0].start || pair[1].end <= pair[0].end {
            return Err(syn::Error::new(
                pair[1].span,
                "compatibility interval starts and ends must be strictly increasing",
            ));
        }
        if minimum >= pair[1].start {
            return Err(syn::Error::new(
                pair[0].span,
                "obsolete compatibility interval must be removed",
            ));
        }
    }
    Ok(())
}

fn parse_compatibility_ranges(
    input: syn::parse::ParseStream,
) -> syn::Result<Vec<CompatibilityRangeArg>> {
    let content;
    syn::parenthesized!(content in input);
    let ranges = content.parse_terminated(CompatibilityRangeArg::parse, syn::Token![,])?;
    if ranges.is_empty() {
        return Err(content.error("expected a compatibility interval"));
    }
    Ok(ranges.into_iter().collect())
}

#[derive(Clone)]
pub struct VersionRangeArg {
    pub start: u32,
    pub end: Option<u32>,
    span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormulaVersionRange {
    pub start: u32,
    pub end: u32,
}

impl FormulaVersionRange {
    pub fn iter(self) -> std::ops::RangeInclusive<u32> {
        self.start..=self.end
    }
}

impl syn::parse::Parse for VersionRangeArg {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        input.parse::<versions>()?;
        input.parse::<syn::Token![=]>()?;
        let start: syn::LitInt = input.parse()?;
        let span = start.span();
        let start = start.base10_parse()?;
        input.parse::<syn::Token![..]>()?;
        let end = if input.peek(syn::Token![=]) {
            input.parse::<syn::Token![=]>()?;
            Some(input.parse::<syn::LitInt>()?.base10_parse()?)
        } else {
            None
        };
        Ok(Self { start, end, span })
    }
}

pub fn formula_versions(
    version: &EasyMaybe<TrailingVersion>,
    versions: &EasyMaybe<VersionRangeArg>,
) -> syn::Result<FormulaVersionRange> {
    let explicit = match version {
        EasyMaybe::Nothing => None,
        EasyMaybe::Just(value) => Some(value.version.value.base10_parse::<u32>()?),
    };
    let (start, upper, span) = match versions {
        EasyMaybe::Nothing => (0, None, Span::call_site()),
        EasyMaybe::Just(range) => (range.start, range.end, range.span),
    };
    let end = match (explicit, upper) {
        (Some(current), Some(end)) if current != end => {
            return Err(syn::Error::new(
                span,
                "version and versions upper bound disagree",
            ));
        }
        (Some(current), _) => current,
        (None, Some(end)) => end,
        (None, None) if matches!(versions, EasyMaybe::Just(_)) => {
            return Err(syn::Error::new(
                span,
                "an open versions range requires version = CURRENT",
            ));
        }
        (None, None) => 0,
    };
    if start > end {
        return Err(syn::Error::new(span, "formula version range is empty"));
    }
    Ok(FormulaVersionRange { start, end })
}

pub fn local_version(
    version: &EasyMaybe<TrailingVersion>,
    versions: &EasyMaybe<VersionRangeArg>,
) -> syn::Result<u32> {
    Ok(formula_versions(version, versions)?.end)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldVersion {
    pub outer: u32,
    pub child: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct FieldTimeline {
    pub entries: Vec<FieldVersion>,
}

impl FieldTimeline {
    pub fn version_at(&self, outer: u32) -> Option<u32> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.outer <= outer)
            .map(|entry| entry.child)
            .unwrap_or_else(|| {
                if self.entries.is_empty() || self.entries[0].child.is_none() {
                    Some(0)
                } else {
                    None
                }
            })
    }
}

struct FieldMapping {
    version: FieldVersion,
    span: Span,
}

impl syn::parse::Parse for FieldMapping {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let span = input.span();
        let child = if input.peek(added) {
            input.parse::<added>()?;
            Some(0)
        } else if input.peek(removed) {
            input.parse::<removed>()?;
            None
        } else if input.peek(syn::Token![!]) {
            input.parse::<syn::Token![!]>()?;
            None
        } else if input.peek(added_in) {
            input.parse::<added_in>()?;
            if input.peek(syn::Token![=]) {
                input.parse::<syn::Token![=]>()?;
            }
            let outer = input.parse::<syn::LitInt>()?.base10_parse()?;
            return Ok(Self {
                version: FieldVersion {
                    outer,
                    child: Some(0),
                },
                span,
            });
        } else {
            Some(input.parse::<syn::LitInt>()?.base10_parse()?)
        };
        input.parse::<syn::Token![in]>()?;
        let outer = input.parse::<syn::LitInt>()?.base10_parse()?;
        Ok(Self {
            version: FieldVersion { outer, child },
            span,
        })
    }
}

struct FieldMappings {
    mappings: Vec<FieldMapping>,
    default: Option<syn::Expr>,
}

impl syn::parse::Parse for FieldMappings {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        if input.peek(syn::Token![default]) {
            input.parse::<syn::Token![default]>()?;
            input.parse::<syn::Token![=]>()?;
            Ok(Self {
                mappings: Vec::new(),
                default: Some(input.parse()?),
            })
        } else if input.peek(versions) {
            input.parse::<versions>()?;
            let content;
            syn::parenthesized!(content in input);
            let mappings = content.parse_terminated(FieldMapping::parse, syn::Token![,])?;
            if mappings.is_empty() {
                return Err(content.error("expected a field version mapping"));
            }
            Ok(Self {
                mappings: mappings.into_iter().collect(),
                default: None,
            })
        } else {
            Ok(Self {
                mappings: vec![input.parse()?],
                default: None,
            })
        }
    }
}

fn field_annotations(attrs: &[syn::Attribute]) -> syn::Result<(FieldTimeline, Option<syn::Expr>)> {
    let mut entries: Vec<FieldVersion> = Vec::new();
    let mut default = None;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("alkahest")) {
        let maps = attr.parse_args_with(
            syn::punctuated::Punctuated::<FieldMappings, syn::Token![,]>::parse_terminated,
        )?;
        if maps.is_empty() {
            return Err(syn::Error::new_spanned(
                attr,
                "expected a field version mapping",
            ));
        }
        for annotation in maps {
            if let Some(expression) = annotation.default {
                if default.is_some() {
                    return Err(syn::Error::new_spanned(
                        expression,
                        "duplicate field default",
                    ));
                }
                default = Some(expression);
            }
            for mapping in annotation.mappings {
                if let Some(previous) = entries.last() {
                    if previous.child.is_none() {
                        return Err(syn::Error::new(
                            mapping.span,
                            "field removal must be the last mapping",
                        ));
                    }
                    if previous.outer >= mapping.version.outer {
                        return Err(syn::Error::new(
                            mapping.span,
                            "outer versions must be strictly ascending",
                        ));
                    }
                    if let (Some(previous), Some(child)) = (previous.child, mapping.version.child) {
                        if previous >= child {
                            return Err(syn::Error::new(
                                mapping.span,
                                "field versions must be strictly ascending",
                            ));
                        }
                    }
                }
                entries.push(mapping.version);
            }
        }
    }
    Ok((FieldTimeline { entries }, default))
}

pub fn field_timeline(attrs: &[syn::Attribute]) -> syn::Result<FieldTimeline> {
    Ok(field_annotations(attrs)?.0)
}

pub fn field_default(attrs: &[syn::Attribute]) -> syn::Result<Option<syn::Expr>> {
    Ok(field_annotations(attrs)?.1)
}

pub fn field_has_version_mappings(attrs: &[syn::Attribute]) -> syn::Result<bool> {
    Ok(!field_annotations(attrs)?.0.entries.is_empty())
}

pub fn variant_added_in(attrs: &[syn::Attribute]) -> syn::Result<u32> {
    let (timeline, default) = field_annotations(attrs)?;
    if let Some(expression) = default {
        return Err(syn::Error::new_spanned(
            expression,
            "variants cannot declare a field default",
        ));
    }
    match timeline.entries.as_slice() {
        [] => Ok(0),
        [
            FieldVersion {
                outer,
                child: Some(0),
            },
        ] => Ok(*outer),
        _ => Err(syn::Error::new(
            Span::call_site(),
            "variants accept only added in VERSION",
        )),
    }
}

pub fn derive_args<T: syn::parse::Parse + Default>(attrs: &[syn::Attribute]) -> syn::Result<T> {
    let mut arguments = proc_macro2::TokenStream::new();
    let mut any = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("alkahest")) {
        let mut tokens: Vec<_> = attr
            .parse_args::<proc_macro2::TokenStream>()?
            .into_iter()
            .collect();
        if matches!(tokens.last(), Some(proc_macro2::TokenTree::Punct(punct)) if punct.as_char() == ',')
        {
            tokens.pop();
        }
        if any {
            arguments.extend(quote::quote!(,));
        }
        arguments.extend(tokens);
        any = true;
    }
    if any {
        syn::parse2(arguments)
    } else {
        Ok(T::default())
    }
}

#[derive(Default)]
pub struct FormulaDeriveArgs {
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}

fn parse_version_options(input: syn::parse::ParseStream) -> syn::Result<FormulaDeriveArgs> {
    let mut args = FormulaDeriveArgs::default();
    while !input.is_empty() && !input.peek(syn::Token![where]) {
        if input.peek(syn::Token![,]) {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() || input.peek(syn::Token![where]) {
                break;
            }
        }
        if input.peek(version) {
            if matches!(args.version, EasyMaybe::Just(_)) {
                return Err(input.error("duplicate formula version"));
            }
            args.version = EasyMaybe::Just(TrailingVersion {
                _comma: Default::default(),
                version: input.parse()?,
            });
        } else if input.peek(versions) {
            if matches!(args.versions, EasyMaybe::Just(_)) {
                return Err(input.error("duplicate formula versions range"));
            }
            args.versions = EasyMaybe::Just(input.parse()?);
        } else if input.peek(forward_compatible) {
            input.parse::<forward_compatible>()?;
            args.forward_compatible
                .extend(parse_compatibility_ranges(input)?);
        } else if input.peek(backward_compatible) {
            input.parse::<backward_compatible>()?;
            args.backward_compatible
                .extend(parse_compatibility_ranges(input)?);
        } else {
            return Err(input.error("expected version = CURRENT or versions = MIN..=CURRENT"));
        }
        if !input.is_empty() && !input.peek(syn::Token![where]) && !input.peek(syn::Token![,]) {
            return Err(input.error("expected comma between version arguments"));
        }
    }
    args.where_clause = input.parse()?;
    let range = formula_versions(&args.version, &args.versions)?;
    validate_compatibility_ranges(&args.forward_compatible, range.start)?;
    validate_compatibility_ranges(&args.backward_compatible, range.start)?;
    Ok(args)
}

impl syn::parse::Parse for FormulaDeriveArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        parse_version_options(input)
    }
}
pub struct SerializeDeriveArgs {
    pub formula: syn::Path,
    pub variant: proc_easy::EasyMaybe<Variant>,
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}
impl syn::parse::Parse for SerializeDeriveArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = Self::default();
        if !input.is_empty()
            && !input.peek(version)
            && !input.peek(versions)
            && !input.peek(forward_compatible)
            && !input.peek(backward_compatible)
            && !input.peek(syn::Token![where])
        {
            args.formula = input.parse()?;
            args.variant = input.parse()?;
        }
        let options = parse_version_options(input)?;
        args.version = options.version;
        args.versions = options.versions;
        args.forward_compatible = options.forward_compatible;
        args.backward_compatible = options.backward_compatible;
        args.where_clause = options.where_clause;
        Ok(args)
    }
}
impl Default for SerializeDeriveArgs {
    fn default() -> Self {
        SerializeDeriveArgs {
            formula: syn::Path::from(syn::Ident::new("Self", Span::call_site())),
            variant: proc_easy::EasyMaybe::Nothing,
            version: EasyMaybe::Nothing,
            versions: EasyMaybe::Nothing,
            forward_compatible: Vec::new(),
            backward_compatible: Vec::new(),
            where_clause: None,
        }
    }
}

pub struct DeserializeDeriveArgs {
    pub formula: syn::Path,
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}
impl syn::parse::Parse for DeserializeDeriveArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = Self::default();
        if !input.is_empty()
            && !input.peek(version)
            && !input.peek(versions)
            && !input.peek(forward_compatible)
            && !input.peek(backward_compatible)
            && !input.peek(syn::Token![where])
        {
            args.formula = input.parse()?;
        }
        let options = parse_version_options(input)?;
        args.version = options.version;
        args.versions = options.versions;
        args.forward_compatible = options.forward_compatible;
        args.backward_compatible = options.backward_compatible;
        args.where_clause = options.where_clause;
        Ok(args)
    }
}
impl Default for DeserializeDeriveArgs {
    fn default() -> Self {
        DeserializeDeriveArgs {
            formula: syn::Path::from(syn::Ident::new("Self", Span::call_site())),
            version: EasyMaybe::Nothing,
            versions: EasyMaybe::Nothing,
            forward_compatible: Vec::new(),
            backward_compatible: Vec::new(),
            where_clause: None,
        }
    }
}

#[derive(Default)]
pub struct MixtureDeriveArgs {
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}
impl syn::parse::Parse for MixtureDeriveArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let args = parse_version_options(input)?;
        Ok(Self {
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        })
    }
}

pub struct FormulaArgs {
    pub _formula: Formula,
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}

impl syn::parse::Parse for FormulaArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let _formula = input.parse()?;
        let args = parse_version_options(input)?;
        Ok(Self {
            _formula,
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        })
    }
}

pub struct SerializeArgs {
    pub params: EasyMaybe<ForGenerics>,
    pub _serialize: Serialize,
    pub _lt: syn::Token![<],
    pub formula: syn::Path,
    pub _gt: syn::Token![>],
    pub variant: EasyMaybe<Variant>,
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}

impl syn::parse::Parse for SerializeArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let params = input.parse()?;
        let _serialize = input.parse()?;
        let _lt = input.parse()?;
        let formula = input.parse()?;
        let _gt = input.parse()?;
        let variant = input.parse()?;
        let args = parse_version_options(input)?;
        Ok(Self {
            params,
            _serialize,
            _lt,
            formula,
            _gt,
            variant,
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        })
    }
}

proc_easy::easy_parse! {
    pub struct DeserializeLifetime {
        pub lifetime: syn::Lifetime,
        pub _comma: syn::Token![,],
    }
}

pub struct DeserializeArgs {
    pub params: EasyMaybe<ForGenerics>,
    pub _deserialize: Deserialize,
    pub _lt: syn::Token![<],
    pub lifetime: EasyMaybe<DeserializeLifetime>,
    pub formula: syn::Path,
    pub _gt: syn::Token![>],
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}

impl syn::parse::Parse for DeserializeArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let params = input.parse()?;
        let _deserialize = input.parse()?;
        let _lt = input.parse()?;
        let lifetime = input.parse()?;
        let formula = input.parse()?;
        let _gt = input.parse()?;
        let args = parse_version_options(input)?;
        Ok(Self {
            params,
            _deserialize,
            _lt,
            lifetime,
            formula,
            _gt,
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        })
    }
}

pub struct MixtureArgs {
    pub _mixture: Mixture,
    pub version: EasyMaybe<TrailingVersion>,
    pub versions: EasyMaybe<VersionRangeArg>,
    pub forward_compatible: Vec<CompatibilityRangeArg>,
    pub backward_compatible: Vec<CompatibilityRangeArg>,
    pub where_clause: Option<syn::WhereClause>,
}

impl syn::parse::Parse for MixtureArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let _mixture = input.parse()?;
        let args = parse_version_options(input)?;
        Ok(Self {
            _mixture,
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        })
    }
}
pub enum TypeArgs {
    Formula(FormulaArgs),
    Serialize(SerializeArgs),
    Deserialize(DeserializeArgs),
    Mixture(MixtureArgs),
}

impl syn::parse::Parse for TypeArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let lookahead1 = input.lookahead1();

        if lookahead1.peek(Formula) {
            let formula = input.parse::<FormulaArgs>()?;
            return Ok(TypeArgs::Formula(formula));
        }

        if lookahead1.peek(Serialize) {
            let serialize = input.parse::<SerializeArgs>()?;
            return Ok(TypeArgs::Serialize(serialize));
        }

        if lookahead1.peek(Deserialize) {
            let deserialize = input.parse::<DeserializeArgs>()?;
            return Ok(TypeArgs::Deserialize(deserialize));
        }

        if lookahead1.peek(Mixture) {
            let mixture = input.parse::<MixtureArgs>()?;
            return Ok(TypeArgs::Mixture(mixture));
        }

        if lookahead1.peek(syn::Token![for]) {
            let params = input.parse::<EasyMaybe<ForGenerics>>()?;

            let lookahead1 = input.lookahead1();

            if lookahead1.peek(Serialize) {
                let args = input.parse::<SerializeArgs>()?;
                return Ok(TypeArgs::Serialize(SerializeArgs { params, ..args }));
            }

            if lookahead1.peek(Deserialize) {
                let args = input.parse::<DeserializeArgs>()?;
                return Ok(TypeArgs::Deserialize(DeserializeArgs { params, ..args }));
            }

            return Err(lookahead1.error());
        }

        Err(lookahead1.error())
    }
}

fn merge_generics(
    base: &syn::Generics,
    additional: &EasyMaybe<ForGenerics>,
    where_clause: &Option<syn::WhereClause>,
) -> syn::Generics {
    let mut generics = base.clone();

    if let EasyMaybe::Just(additional) = additional {
        for param in additional.params.iter() {
            generics.params.push(param.clone());
        }
    }

    if let Some(where_clause) = where_clause
        && !where_clause.predicates.is_empty()
    {
        generics
            .make_where_clause()
            .predicates
            .extend(where_clause.predicates.clone());
    }

    generics
}

// fn impl_for_each_type_argument(
//     arguments: &syn::AngleBracketedGenericArguments,
//     bound: &str,
// ) -> Option<syn::WhereClause> {
//     let type_arguments = arguments.args.iter().filter_map(|arg| match arg {
//         syn::GenericArgument::Type(arg) => Some(arg),
//         _ => None,
//     });

//     type_arguments.clone().next()?;

//     Some(syn::WhereClause {
//         where_token: syn::Token![where](Span::call_site()),
//         predicates: type_arguments
//             .map(|ty| {
//                 WherePredicate::Type(syn::PredicateType {
//                     lifetimes: None,
//                     bounded_ty: ty.clone(),
//                     colon_token: syn::Token![:](Span::call_site()),
//                     bounds: std::iter::once(syn::TypeParamBound::Trait(syn::TraitBound {
//                         paren_token: None,
//                         modifier: syn::TraitBoundModifier::None,
//                         lifetimes: None,
//                         path: syn::Path {
//                             leading_colon: Some(syn::Token![::](Span::call_site())),
//                             segments: [
//                                 syn::PathSegment {
//                                     ident: Ident::new("alkahest", Span::call_site()),
//                                     arguments: syn::PathArguments::None,
//                                 },
//                                 syn::PathSegment {
//                                     ident: Ident::new(bound, Span::call_site()),
//                                     arguments: syn::PathArguments::None,
//                                 },
//                             ]
//                             .into_iter()
//                             .collect(),
//                         },
//                     }))
//                     .collect(),
//                 })
//             })
//             .collect(),
//     })
// }

fn impl_for_each_type_param(generics: &syn::Generics, bound: &str) -> Option<syn::WhereClause> {
    generics.type_params().next()?;

    Some(syn::WhereClause {
        where_token: syn::Token![where](Span::call_site()),
        predicates: generics
            .type_params()
            .map(|param| {
                WherePredicate::Type(syn::PredicateType {
                    attrs: Vec::new(),
                    lifetimes: None,
                    bounded_ty: syn::Type::Path(syn::TypePath {
                        attrs: Vec::new(),
                        qself: None,
                        path: syn::Path::from(param.ident.clone()),
                    }),
                    colon_token: syn::Token![:](Span::call_site()),
                    bounds: std::iter::once(syn::TypeParamBound::Trait(syn::TraitBound {
                        paren_token: None,
                        lifetimes: None,
                        modifiers: syn::TraitBoundModifiers::default(),
                        maybe: None,
                        path: syn::Path {
                            leading_colon: Some(syn::Token![::](Span::call_site())),
                            segments: [
                                syn::PathSegment {
                                    ident: Ident::new("alkahest", Span::call_site()),
                                    arguments: syn::PathArguments::None,
                                },
                                syn::PathSegment {
                                    ident: Ident::new(bound, Span::call_site()),
                                    arguments: syn::PathArguments::None,
                                },
                            ]
                            .into_iter()
                            .collect(),
                        },
                    }))
                    .collect(),
                })
            })
            .collect(),
    })
}

impl FormulaArgs {
    pub fn from_derive(args: FormulaDeriveArgs) -> Self {
        FormulaArgs {
            _formula: Formula(Span::call_site()),
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        }
    }
}

impl SerializeArgs {
    pub fn from_derive(args: SerializeDeriveArgs) -> Self {
        SerializeArgs {
            params: EasyMaybe::Nothing,
            _serialize: Serialize(Span::call_site()),
            _lt: syn::Token![<](Span::call_site()),
            formula: args.formula,
            _gt: syn::Token![>](Span::call_site()),
            variant: args.variant,
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        }
    }

    pub fn merge_generics(&self, base: &syn::Generics) -> syn::Generics {
        merge_generics(base, &self.params, &self.where_clause)
    }
}

impl DeserializeArgs {
    pub fn from_derive(args: DeserializeDeriveArgs) -> Self {
        DeserializeArgs {
            params: EasyMaybe::Nothing,
            _deserialize: Deserialize(Span::call_site()),
            _lt: syn::Token![<](Span::call_site()),
            lifetime: EasyMaybe::Nothing,
            formula: args.formula,
            _gt: syn::Token![>](Span::call_site()),
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        }
    }

    pub fn merge_generics(&self, base: &syn::Generics) -> syn::Generics {
        merge_generics(base, &self.params, &self.where_clause)
    }

    // If deserializer lifetime is not specified, 'de is used by default.
    pub fn deserializer_lifetime(&self) -> syn::Lifetime {
        if let EasyMaybe::Just(lifetime) = &self.lifetime {
            lifetime.lifetime.clone()
        } else {
            syn::Lifetime::new("'de", Span::call_site())
        }
    }

    // If deserializer lifetime is not specified, 'de is used by default and is added if missing.
    pub fn with_de_lifetime(&self, generics: &syn::Generics) -> syn::Generics {
        let mut generics = generics.clone();

        if let EasyMaybe::Nothing = &self.lifetime {
            let has_de_lifetime = generics.params.iter().any(|param| matches!(param, syn::GenericParam::Lifetime(lt) if lt.lifetime.ident == "de"));
            if !has_de_lifetime {
                generics
                    .params
                    .push(syn::GenericParam::Lifetime(syn::LifetimeParam::new(
                        syn::Lifetime::new("'de", Span::call_site()),
                    )));
            }
        }

        generics
    }
}

impl MixtureArgs {
    pub fn from_derive(args: MixtureDeriveArgs) -> Self {
        MixtureArgs {
            _mixture: Mixture(Span::call_site()),
            version: args.version,
            versions: args.versions,
            forward_compatible: args.forward_compatible,
            backward_compatible: args.backward_compatible,
            where_clause: args.where_clause,
        }
    }

    pub fn formula_args(&self, _generics: &syn::Generics) -> FormulaArgs {
        let where_clause = self.where_clause.clone();

        FormulaArgs {
            _formula: Formula(Span::call_site()),
            version: self.version.clone(),
            versions: self.versions.clone(),
            forward_compatible: self.forward_compatible.clone(),
            backward_compatible: self.backward_compatible.clone(),
            where_clause,
        }
    }

    pub fn serialize_deserialize_args(
        &self,
        generics: &syn::Generics,
    ) -> (SerializeArgs, DeserializeArgs) {
        let where_clause = if self.where_clause.is_some() {
            self.where_clause.clone()
        } else {
            impl_for_each_type_param(generics, "Component")
        };

        (
            SerializeArgs {
                params: EasyMaybe::Nothing,
                _serialize: Serialize(Span::call_site()),
                _lt: syn::Token![<](Span::call_site()),
                formula: syn::parse_quote!(Self),
                _gt: syn::Token![>](Span::call_site()),
                variant: proc_easy::EasyMaybe::Nothing,
                version: self.version.clone(),
                versions: self.versions.clone(),
                forward_compatible: self.forward_compatible.clone(),
                backward_compatible: self.backward_compatible.clone(),
                where_clause: where_clause.clone(),
            },
            DeserializeArgs {
                params: EasyMaybe::Nothing,
                _deserialize: Deserialize(Span::call_site()),
                _lt: syn::Token![<](Span::call_site()),
                lifetime: EasyMaybe::Nothing,
                formula: syn::parse_quote!(Self),
                _gt: syn::Token![>](Span::call_site()),
                version: self.version.clone(),
                versions: self.versions.clone(),
                forward_compatible: self.forward_compatible.clone(),
                backward_compatible: self.backward_compatible.clone(),
                where_clause,
            },
        )
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;

    fn range(source: &str) -> syn::Result<FormulaVersionRange> {
        let args = syn::parse_str::<FormulaDeriveArgs>(source)?;
        formula_versions(&args.version, &args.versions)
    }

    fn timeline(source: &str) -> syn::Result<FieldTimeline> {
        let input: syn::DeriveInput =
            syn::parse_str(&format!("struct Wire {{ {source} field: u8 }}"))?;
        let syn::Data::Struct(data) = input.data else {
            unreachable!()
        };
        field_timeline(&data.fields.iter().next().unwrap().attrs)
    }

    #[test]
    fn formula_ranges_have_inclusive_bounds_and_current() {
        assert_eq!(range("").unwrap(), FormulaVersionRange { start: 0, end: 0 });
        assert_eq!(
            range("version = 7").unwrap(),
            FormulaVersionRange { start: 0, end: 7 }
        );
        for source in [
            "version = 7, versions = 3..",
            "versions = 3.., version = 7",
            "versions = 3..=7",
            "version = 7, versions = 3..=7",
        ] {
            assert_eq!(
                range(source).unwrap(),
                FormulaVersionRange { start: 3, end: 7 }
            );
        }
        assert_eq!(
            range("versions = 4294967295..=4294967295")
                .unwrap()
                .iter()
                .collect::<Vec<_>>(),
            [u32::MAX]
        );
    }

    #[test]
    fn parenthesized_version_matches_assignment_syntax() {
        for (assignment, grouped) in [
            ("version = 5", "version(5)"),
            ("version = 7, versions = 3..", "version(7), versions = 3.."),
        ] {
            assert_eq!(range(assignment).unwrap(), range(grouped).unwrap());
        }
        for source in [
            "version()",
            "version(1, 2)",
            "version(1,)",
            "version(name)",
            "version(-1)",
            "version(4294967296)",
            "version(1 + 2)",
            "version(1) ignored",
        ] {
            assert!(range(source).is_err(), "{source}");
        }
        for source in [
            "Formula, version(5)",
            "Mixture, version(5)",
            "Serialize<Wire>, version(5)",
            "Deserialize<'data, Wire>, version(5)",
        ] {
            assert!(syn::parse_str::<TypeArgs>(source).is_ok(), "{source}");
        }
    }

    #[test]
    fn compatibility_intervals_allow_overlap_disjoint_and_future_bounds() {
        for source in [
            "version(3), forward_compatible(0..=10, 5..=20)",
            "version(3), forward_compatible(0..=2, 5..=20)",
            "versions = 4..=6, backward_compatible(0..=10, 5..=20)",
        ] {
            let args = syn::parse_str::<FormulaDeriveArgs>(source).unwrap();
            assert_eq!(
                args.forward_compatible.len() + args.backward_compatible.len(),
                2
            );
        }
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(version(3), forward_compatible(0..=10))]
            #[alkahest(forward_compatible(5..=20), backward_compatible(1..=8))]
            #[alkahest(backward_compatible(4..=12))]
            struct Wire;
        };
        let args: FormulaDeriveArgs = derive_args(&input.attrs).unwrap();
        assert_eq!(
            args.forward_compatible
                .iter()
                .map(|range| (range.start, range.end))
                .collect::<Vec<_>>(),
            [(0, 10), (5, 20)]
        );
        assert_eq!(
            args.backward_compatible
                .iter()
                .map(|range| (range.start, range.end))
                .collect::<Vec<_>>(),
            [(1, 8), (4, 12)]
        );
        let args: FormulaDeriveArgs = syn::parse_quote!(forward_compatible(0..=4294967295));
        assert_eq!(args.forward_compatible[0].end, u32::MAX);
    }

    #[test]
    fn compatibility_intervals_reject_invalid_order_and_obsolete_prefixes() {
        for source in [
            "forward_compatible()",
            "forward_compatible(0..)",
            "forward_compatible(0..10)",
            "forward_compatible(..=10)",
            "forward_compatible(3..=2)",
            "forward_compatible(-1..=2)",
            "forward_compatible(0..=4294967296)",
            "forward_compatible(0..=10, 0..=20)",
            "forward_compatible(0..=10, 5..=10)",
            "forward_compatible(1..=10, 0..=20)",
            "forward_compatible(0..=10, 5..=9)",
            "backward_compatible(0..=10), backward_compatible(0..=20)",
            "versions = 5..=6, forward_compatible(0..=10, 5..=20)",
            "versions = 6..=8, backward_compatible(0..=10, 5..=20)",
        ] {
            assert!(
                syn::parse_str::<FormulaDeriveArgs>(source).is_err(),
                "{source}"
            );
        }
        assert!(
            syn::parse_str::<FormulaDeriveArgs>("versions = 5..=6, forward_compatible(5..=20)")
                .is_ok()
        );
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(forward_compatible(0..=10))]
            #[alkahest(forward_compatible(0..=20))]
            struct Wire;
        };
        assert!(derive_args::<FormulaDeriveArgs>(&input.attrs).is_err());
    }

    #[test]
    fn compatibility_lists_propagate_to_every_derive_and_attribute_form() {
        for source in [
            "Formula, forward_compatible(0..=10), backward_compatible(0..=8)",
            "Mixture, forward_compatible(0..=10), backward_compatible(0..=8)",
            "Serialize<Wire>, forward_compatible(0..=10), backward_compatible(0..=8)",
            "Deserialize<'data, Wire>, forward_compatible(0..=10), backward_compatible(0..=8)",
        ] {
            let args = syn::parse_str::<TypeArgs>(source).unwrap();
            let lengths = match args {
                TypeArgs::Formula(args) => (
                    args.forward_compatible.len(),
                    args.backward_compatible.len(),
                ),
                TypeArgs::Mixture(args) => (
                    args.forward_compatible.len(),
                    args.backward_compatible.len(),
                ),
                TypeArgs::Serialize(args) => (
                    args.forward_compatible.len(),
                    args.backward_compatible.len(),
                ),
                TypeArgs::Deserialize(args) => (
                    args.forward_compatible.len(),
                    args.backward_compatible.len(),
                ),
            };
            assert_eq!(lengths, (1, 1), "{source}");
        }
        let mixture: MixtureDeriveArgs =
            syn::parse_quote!(forward_compatible(0..=10), backward_compatible(0..=8));
        let args = MixtureArgs::from_derive(mixture);
        let formula = args.formula_args(&syn::Generics::default());
        let (serialize, deserialize) = args.serialize_deserialize_args(&syn::Generics::default());
        assert_eq!(formula.forward_compatible.len(), 1);
        assert_eq!(serialize.backward_compatible.len(), 1);
        assert_eq!(deserialize.forward_compatible.len(), 1);
        let serialize: SerializeDeriveArgs = syn::parse_quote!(forward_compatible(0..=10));
        let deserialize: DeserializeDeriveArgs = syn::parse_quote!(backward_compatible(0..=10));
        assert_eq!(
            SerializeArgs::from_derive(serialize)
                .forward_compatible
                .len(),
            1
        );
        assert_eq!(
            DeserializeArgs::from_derive(deserialize)
                .backward_compatible
                .len(),
            1
        );
    }

    #[test]
    fn separate_type_attributes_combine_range_arguments() {
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(version = 7,)]
            #[alkahest(versions = 3..,)]
            struct Wire;
        };
        let args: FormulaDeriveArgs = derive_args(&input.attrs).unwrap();
        assert_eq!(
            formula_versions(&args.version, &args.versions).unwrap(),
            FormulaVersionRange { start: 3, end: 7 }
        );
        let input: syn::DeriveInput = syn::parse_quote! {
            #[alkahest(version = 7)]
            #[alkahest(version = 8)]
            struct Wire;
        };
        assert!(derive_args::<FormulaDeriveArgs>(&input.attrs).is_err());
    }

    #[test]
    fn all_derive_and_attribute_forms_select_range_end() {
        let serialize: SerializeDeriveArgs = syn::parse_quote!(Wire, versions = 3..=7);
        let deserialize: DeserializeDeriveArgs = syn::parse_quote!(Wire, versions = 3..=7);
        let mixture: MixtureDeriveArgs = syn::parse_quote!(versions = 3..=7);
        for (version, versions) in [
            (&serialize.version, &serialize.versions),
            (&deserialize.version, &deserialize.versions),
            (&mixture.version, &mixture.versions),
        ] {
            assert_eq!(local_version(version, versions).unwrap(), 7);
        }
        for source in [
            "Formula, versions = 3..=7",
            "Mixture, version = 7, versions = 3..",
            "Serialize<Wire>, versions = 3..=7",
            "Deserialize<'data, Wire>, versions = 3..=7",
            "for<T> Serialize<Wire<T>>, version = 7 where T: Copy",
            "for<'data, T> Deserialize<'data, Wire<T>>, versions = 3..=7 where T: Copy",
        ] {
            assert!(syn::parse_str::<TypeArgs>(source).is_ok(), "{source}");
        }
        let formula: FormulaArgs = syn::parse_quote!(Formula, versions = 3..=7 where T: Copy);
        assert!(formula.where_clause.is_some());
        assert_eq!(
            local_version(&formula.version, &formula.versions).unwrap(),
            7
        );
    }

    #[test]
    fn invalid_ranges_are_rejected() {
        for source in [
            "version = 1, version = 2",
            "version = -1",
            "version = name",
            "version = 4294967296",
            "versions = 1..",
            "versions = 5..=3",
            "versions = 0..3",
            "versions = ..=3",
            "versions = 0..=4294967296",
            "version = 3, versions = 0..=4",
            "versions = 0..=3, versions = 1..=3",
            "versions(0 = Old)",
            "version = 2 versions = 0..",
            "versions = 0..=",
        ] {
            assert!(range(source).is_err(), "{source}");
        }
    }

    #[test]
    fn field_versions_follow_outer_thresholds() {
        let map = timeline("#[alkahest(2 in 3, 5 in 7)]").unwrap();
        assert_eq!(map.version_at(0), None);
        assert_eq!(map.version_at(2), None);
        assert_eq!(map.version_at(3), Some(2));
        assert_eq!(map.version_at(6), Some(2));
        assert_eq!(map.version_at(7), Some(5));
        assert_eq!(map.version_at(u32::MAX), Some(5));
        let default = timeline("").unwrap();
        assert_eq!(default.version_at(0), Some(0));
        assert_eq!(default.version_at(u32::MAX), Some(0));
    }

    #[test]
    fn field_mapping_attributes_assemble_in_source_order() {
        let map =
            timeline("#[alkahest(added in 2)] #[alkahest(3 in 4, 5 in 7)] #[alkahest(! in 9)]")
                .unwrap();
        assert_eq!(map.version_at(1), None);
        assert_eq!(map.version_at(2), Some(0));
        assert_eq!(map.version_at(4), Some(3));
        assert_eq!(map.version_at(8), Some(5));
        assert_eq!(map.version_at(9), None);
        assert_eq!(map.version_at(u32::MAX), None);
    }

    #[test]
    fn grouped_field_mappings_flatten_in_source_order() {
        let flat = timeline("#[alkahest(0 in 1, 2 in 4, 5 in 7, ! in 9)]").unwrap();
        for source in [
            "#[alkahest(versions(0 in 1, 2 in 4, 5 in 7, ! in 9))]",
            "#[alkahest(versions(0 in 1, 2 in 4), 5 in 7, ! in 9)]",
            "#[alkahest(added in 1)] #[alkahest(versions(2 in 4, 5 in 7))] #[alkahest(removed in 9)]",
            "#[alkahest(versions(0 in 1))] #[alkahest(versions(2 in 4), versions(5 in 7, ! in 9))]",
        ] {
            let grouped = timeline(source).unwrap();
            assert_eq!(grouped.entries, flat.entries, "{source}");
            for version in 0..=10 {
                assert_eq!(
                    grouped.version_at(version),
                    flat.version_at(version),
                    "{source}"
                );
            }
        }
        let removal = timeline("#[alkahest(versions(removed in 3))]").unwrap();
        assert_eq!(removal.version_at(2), Some(0));
        assert_eq!(removal.version_at(3), None);
    }

    fn field_attrs(source: &str) -> Vec<syn::Attribute> {
        let input: syn::DeriveInput =
            syn::parse_str(&format!("struct Wire {{ {source} field: u8 }}")).unwrap();
        let syn::Data::Struct(data) = input.data else {
            unreachable!()
        };
        data.fields.iter().next().unwrap().attrs.clone()
    }

    #[test]
    fn defaults_are_independent_from_field_timelines_and_accept_expressions() {
        for expression in [
            "7u32",
            "(1u32, 2u32)",
            "(|left: u32, right: u32| (left, right))(1, 2)",
            "{ let pair: (u32, u32) = (1, 2); pair }",
            "Some::<(u32, u32)>((1, 2))",
        ] {
            let attrs = field_attrs(&format!("#[alkahest(default = {expression})]"));
            assert!(field_default(&attrs).unwrap().is_some(), "{expression}");
            assert!(!field_has_version_mappings(&attrs).unwrap());
            assert_eq!(field_timeline(&attrs).unwrap().version_at(0), Some(0));
        }
        let attrs = field_attrs(
            "#[alkahest(added in 2, default = (1u32, 2u32))] #[alkahest(versions(1 in 4, ! in 7))]",
        );
        assert!(field_default(&attrs).unwrap().is_some());
        assert!(field_has_version_mappings(&attrs).unwrap());
        let timeline = field_timeline(&attrs).unwrap();
        assert_eq!(timeline.version_at(1), None);
        assert_eq!(timeline.version_at(2), Some(0));
        assert_eq!(timeline.version_at(4), Some(1));
        assert_eq!(timeline.version_at(7), None);
    }

    #[test]
    fn duplicate_or_malformed_defaults_are_rejected() {
        for source in [
            "#[alkahest(default = 1, default = 2)]",
            "#[alkahest(default = 1)] #[alkahest(default = 2)]",
            "#[alkahest(default)]",
            "#[alkahest(default =)]",
            "#[alkahest(versions(default = 1))]",
        ] {
            let attrs = field_attrs(source);
            assert!(field_default(&attrs).is_err(), "{source}");
            assert!(field_timeline(&attrs).is_err(), "{source}");
        }
        assert!(variant_added_in(&field_attrs("#[alkahest(default = 1)]")).is_err());
    }

    #[test]
    fn invalid_grouped_mappings_and_wrong_context_are_rejected() {
        for source in [
            "#[alkahest(versions())]",
            "#[alkahest(versions(1 in 3), versions(1 in 4))]",
            "#[alkahest(versions(1 in 3))] #[alkahest(2 in 2)]",
            "#[alkahest(versions(removed in 2), 1 in 3)]",
            "#[alkahest(versions(1 in 2, ! in 4), versions(2 in 5))]",
            "#[alkahest(versions(1 = Old))]",
            "#[alkahest(versions(versions(0 in 1)))]",
            "#[alkahest(versions = 0..=3)]",
            "#[alkahest(version(5))]",
        ] {
            assert!(timeline(source).is_err(), "{source}");
        }
        assert!(range("versions(1 in 5, 2 in 7, ! in 9)").is_err());
        assert!(range("versions(0 = Old)").is_err());
    }

    #[test]
    fn addition_and_removal_sugar_preserve_defaults() {
        for source in [
            "#[alkahest(added in 3)]",
            "#[alkahest(0 in 3)]",
            "#[alkahest(added_in = 3)]",
            "#[alkahest(added_in 3)]",
        ] {
            let map = timeline(source).unwrap();
            assert_eq!(map.version_at(2), None, "{source}");
            assert_eq!(map.version_at(3), Some(0), "{source}");
        }
        for source in ["#[alkahest(removed in 3)]", "#[alkahest(! in 3)]"] {
            let map = timeline(source).unwrap();
            assert_eq!(map.version_at(0), Some(0), "{source}");
            assert_eq!(map.version_at(2), Some(0), "{source}");
            assert_eq!(map.version_at(3), None, "{source}");
        }
    }

    #[test]
    fn invalid_timelines_are_rejected_across_attribute_boundaries() {
        for source in [
            "#[alkahest(1 in 3, 1 in 4)]",
            "#[alkahest(2 in 3, 1 in 4)]",
            "#[alkahest(1 in 3, 2 in 3)]",
            "#[alkahest(1 in 4, 2 in 3)]",
            "#[alkahest(removed in 2, 1 in 3)]",
            "#[alkahest(1 in 2)] #[alkahest(1 in 3)]",
            "#[alkahest(removed in 2)] #[alkahest(removed in 3)]",
            "#[alkahest(added in -1)]",
            "#[alkahest(4294967296 in 0)]",
            "#[alkahest(0 in 4294967296)]",
            "#[alkahest(version = 1)]",
            "#[alkahest()]",
            "#[alkahest(added)]",
        ] {
            assert!(timeline(source).is_err(), "{source}");
        }
    }

    #[test]
    fn variants_only_accept_introduction() {
        for (source, expected) in [
            ("enum Wire { A }", 0),
            ("enum Wire { #[alkahest(added in 2)] A }", 2),
            ("enum Wire { #[alkahest(versions(0 in 2))] A }", 2),
        ] {
            let input: syn::DeriveInput = syn::parse_str(source).unwrap();
            let syn::Data::Enum(data) = input.data else {
                unreachable!()
            };
            assert_eq!(variant_added_in(&data.variants[0].attrs).unwrap(), expected);
        }
        for source in [
            "enum Wire { #[alkahest(removed in 2)] A }",
            "enum Wire { #[alkahest(1 in 2)] A }",
            "enum Wire { #[alkahest(0 in 1, 1 in 2)] A }",
            "enum Wire { #[alkahest(versions(1 in 2))] A }",
            "enum Wire { #[alkahest(versions(! in 2))] A }",
        ] {
            let input: syn::DeriveInput = syn::parse_str(source).unwrap();
            let syn::Data::Enum(data) = input.data else {
                unreachable!()
            };
            assert!(variant_added_in(&data.variants[0].attrs).is_err());
        }
    }
}
