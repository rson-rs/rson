//! Declarations of structs and enums inside a document.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, Token, Type, braced, parenthesized, token};

use super::parser::ident_is;

/// A `struct` or `enum` declaration.
#[derive(Clone)]
pub enum RsonDecl {
    Struct(RsonStructDecl),
    Enum(RsonEnumDecl),
}

impl RsonDecl {
    /// The declared name.
    pub fn name(&self) -> &Ident {
        match self {
            Self::Struct(decl) => &decl.name,
            Self::Enum(decl) => &decl.name,
        }
    }
}

/// `struct Name { field: Type = default, ... }`, `struct Name(Type, ...);` or `struct Name;`.
#[derive(Clone)]
pub struct RsonStructDecl {
    pub name: Ident,
    pub fields: RsonFieldsDecl,
}

/// `enum Name { Variant, Variant(Type, ...), Variant { field: Type = default, ... } }`.
#[derive(Clone)]
pub struct RsonEnumDecl {
    pub name: Ident,
    pub variants: Vec<RsonVariantDecl>,
}

impl RsonEnumDecl {
    /// The declaration of a variant.
    pub fn variant(&self, name: &str) -> Option<&RsonVariantDecl> {
        self.variants.iter().find(|variant| ident_is(&variant.name, name))
    }
}

/// A variant of a declared enum.
#[derive(Clone)]
pub struct RsonVariantDecl {
    pub name: Ident,
    pub fields: RsonFieldsDecl,
}

/// The fields of a declared struct or variant.
#[derive(Clone)]
pub enum RsonFieldsDecl {
    Named(Vec<RsonFieldDecl>),
    Unnamed(Vec<Type>),
    Unit,
}

impl RsonFieldsDecl {
    /// The declaration of a named field.
    pub fn field(&self, name: &str) -> Option<&RsonFieldDecl> {
        match self {
            Self::Named(fields) => fields.iter().find(|field| ident_is(&field.name, name)),
            Self::Unnamed(_) | Self::Unit => None,
        }
    }
}

/// A named field: its type, which is not checked yet, and its default value.
#[derive(Clone)]
pub struct RsonFieldDecl {
    pub name: Ident,
    pub ty: Type,
    pub default: Option<Expr>,
}

impl Parse for RsonStructDecl {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        input.parse::<Token![struct]>()?;
        let name = input.parse()?;

        let fields = if input.peek(token::Brace) {
            parse_named_fields(input)?
        } else {
            let fields = if input.peek(token::Paren) {
                parse_unnamed_fields(input)?
            } else {
                RsonFieldsDecl::Unit
            };
            input.parse::<Token![;]>()?;
            fields
        };

        Ok(Self { name, fields })
    }
}

impl Parse for RsonEnumDecl {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        input.parse::<Token![enum]>()?;
        let name = input.parse()?;

        let content;
        braced!(content in input);
        let variants = Punctuated::<RsonVariantDecl, Token![,]>::parse_terminated(&content)?;

        Ok(Self {
            name,
            variants: variants.into_iter().collect(),
        })
    }
}

impl Parse for RsonVariantDecl {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        let fields = if input.peek(token::Brace) {
            parse_named_fields(input)?
        } else if input.peek(token::Paren) {
            parse_unnamed_fields(input)?
        } else {
            RsonFieldsDecl::Unit
        };

        Ok(Self { name, fields })
    }
}

impl Parse for RsonFieldDecl {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty = input.parse()?;
        let default = if input.peek(Token![=]) {
            input.parse::<Token![=]>()?;
            Some(input.parse()?)
        } else {
            None
        };

        Ok(Self { name, ty, default })
    }
}

fn parse_named_fields(input: ParseStream) -> syn::Result<RsonFieldsDecl> {
    let content;
    braced!(content in input);
    let fields = Punctuated::<RsonFieldDecl, Token![,]>::parse_terminated(&content)?;

    Ok(RsonFieldsDecl::Named(fields.into_iter().collect()))
}

fn parse_unnamed_fields(input: ParseStream) -> syn::Result<RsonFieldsDecl> {
    let content;
    parenthesized!(content in input);
    let types = Punctuated::<Type, Token![,]>::parse_terminated(&content)?;

    Ok(RsonFieldsDecl::Unnamed(types.into_iter().collect()))
}
