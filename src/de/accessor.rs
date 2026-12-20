//! The serde access types used by [`RsonDeserializer`].

use serde::Deserializer;
use serde::de::value::StringDeserializer;
use serde::de::{DeserializeSeed, EnumAccess, IntoDeserializer, MapAccess, SeqAccess, VariantAccess};
use syn::{Expr, ExprCall, Ident};

use super::RsonDeserializer;
use super::error::{RsonDeError, RsonDeResult};
use super::package::RsonScoped;
use super::parser::ident_name;

/// Access to the elements of an array, tuple or call.
pub struct RsonSeqAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
    elems: Vec<&'a Expr>,
    index: usize,
}

impl<'a> RsonSeqAccessor<'a> {
    pub fn new(deserializer: RsonDeserializer<'a>, elems: impl IntoIterator<Item = &'a Expr>) -> Self {
        Self {
            deserializer,
            elems: elems.into_iter().collect(),
            index: 0,
        }
    }
}

impl<'a, 'de> SeqAccess<'de> for RsonSeqAccessor<'a> {
    type Error = RsonDeError;

    fn next_element_seed<T>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error>
    where
        T: DeserializeSeed<'de>,
    {
        let Some(elem) = self.elems.get(self.index) else {
            return Ok(None);
        };
        self.index += 1;

        let deserializer = self.deserializer.child(elem)?;
        seed.deserialize(deserializer)
            .map(Some)
            .map_err(|err| deserializer.locate(err, *elem))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

/// Access to the entries of a map.
pub struct RsonMapAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
    elems: Vec<(&'a Expr, &'a Expr)>,
    index: usize,
}

impl<'a> RsonMapAccessor<'a> {
    pub fn new(deserializer: RsonDeserializer<'a>, elems: impl IntoIterator<Item = (&'a Expr, &'a Expr)>) -> Self {
        Self {
            deserializer,
            elems: elems.into_iter().collect(),
            index: 0,
        }
    }

    pub fn from_pairs(
        deserializer: RsonDeserializer<'a>,
        pairs: impl IntoIterator<Item = &'a Expr>,
    ) -> RsonDeResult<Self> {
        let elems = pairs
            .into_iter()
            .map(|pair| match pair {
                Expr::Tuple(tuple) if tuple.elems.len() == 2 => Ok((&tuple.elems[0], &tuple.elems[1])),
                _ => Err(RsonDeError::unexpected("`(key, value)` pair", pair)),
            })
            .collect::<RsonDeResult<Vec<_>>>()?;

        Ok(Self::new(deserializer, elems))
    }
}

impl<'a, 'de> MapAccess<'de> for RsonMapAccessor<'a> {
    type Error = RsonDeError;

    fn next_key_seed<K>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error>
    where
        K: DeserializeSeed<'de>,
    {
        let Some((key_expr, _)) = self.elems.get(self.index) else {
            return Ok(None);
        };

        let deserializer = self.deserializer.child(key_expr)?;
        seed.deserialize(deserializer)
            .map(Some)
            .map_err(|err| deserializer.locate(err, *key_expr))
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let (_, val_expr) = self.elems[self.index];
        self.index += 1;

        let deserializer = self.deserializer.child(val_expr)?;
        seed.deserialize(deserializer)
            .map_err(|err| deserializer.locate(err, val_expr))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

/// Access to the fields of a struct as a map with string keys.
pub struct RsonFieldMapAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
    struct_name: &'a str,
    elems: Vec<(&'a Ident, RsonScoped<'a>)>,
    index: usize,
}

impl<'a> RsonFieldMapAccessor<'a> {
    pub fn new(
        deserializer: RsonDeserializer<'a>,
        struct_name: &'a str,
        elems: impl IntoIterator<Item = (&'a Ident, RsonScoped<'a>)>,
    ) -> Self {
        Self {
            deserializer,
            struct_name,
            elems: elems.into_iter().collect(),
            index: 0,
        }
    }
}

impl<'a, 'de> MapAccess<'de> for RsonFieldMapAccessor<'a> {
    type Error = RsonDeError;

    fn next_key_seed<K>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error>
    where
        K: DeserializeSeed<'de>,
    {
        let Some((field, _)) = self.elems.get(self.index) else {
            return Ok(None);
        };

        let deserializer: StringDeserializer<RsonDeError> = ident_name(field).into_deserializer();
        seed.deserialize(deserializer)
            .map(Some)
            .map_err(|err| self.deserializer.locate(err.with_outer(self.struct_name), *field))
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let (_, value) = self.elems[self.index];
        self.index += 1;

        let deserializer = self.deserializer.child_scoped(value)?;
        seed.deserialize(deserializer)
            .map_err(|err| deserializer.locate(err, value.expr))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

/// An enum variant presented as a map with one entry, from the variant name to its content.
pub struct RsonVariantMapAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
    variant: Option<String>,
}

impl<'a> RsonVariantMapAccessor<'a> {
    pub fn new(deserializer: RsonDeserializer<'a>, variant: String) -> Self {
        Self {
            deserializer,
            variant: Some(variant),
        }
    }
}

impl<'a, 'de> MapAccess<'de> for RsonVariantMapAccessor<'a> {
    type Error = RsonDeError;

    fn next_key_seed<K>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error>
    where
        K: DeserializeSeed<'de>,
    {
        let Some(variant) = self.variant.take() else {
            return Ok(None);
        };

        let deserializer: StringDeserializer<RsonDeError> = variant.into_deserializer();
        seed.deserialize(deserializer).map(Some)
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        seed.deserialize(self.deserializer.variant_content())
    }

    fn size_hint(&self) -> Option<usize> {
        Some(usize::from(self.variant.is_some()))
    }
}

/// Access to the variant of an enum.
pub struct RsonEnumAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
    enum_name: &'a str,
}

impl<'a> RsonEnumAccessor<'a> {
    pub fn new(deserializer: RsonDeserializer<'a>, enum_name: &'a str) -> Self {
        Self {
            deserializer,
            enum_name,
        }
    }
}

impl<'a, 'de> EnumAccess<'de> for RsonEnumAccessor<'a> {
    type Error = RsonDeError;
    type Variant = Self;

    fn variant_seed<V>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let value = seed
            .deserialize(self.deserializer)
            .map_err(|err| err.with_outer(self.enum_name))?;
        Ok((value, self))
    }
}

impl<'a, 'de> VariantAccess<'de> for RsonEnumAccessor<'a> {
    type Error = RsonDeError;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.deserializer.current_expr {
            Expr::Path(_) | Expr::Lit(_) => Ok(()),
            expr => Err(RsonDeError::unexpected("unit variant", expr)),
        }
    }

    fn newtype_variant_seed<T>(self, seed: T) -> Result<T::Value, Self::Error>
    where
        T: DeserializeSeed<'de>,
    {
        let expr = self.deserializer.current_expr;
        match expr {
            Expr::Call(ExprCall { args, .. }) if args.len() == 1 => {
                seed.deserialize(self.deserializer.child(&args[0])?)
            },
            _ => Err(RsonDeError::unexpected("newtype variant", expr)),
        }
    }

    fn tuple_variant<V>(self, len: usize, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: serde::de::Visitor<'de>,
    {
        self.deserializer.deserialize_tuple_struct("", len, visitor)
    }

    fn struct_variant<V>(self, fields: &'static [&'static str], visitor: V) -> Result<V::Value, Self::Error>
    where
        V: serde::de::Visitor<'de>,
    {
        self.deserializer.deserialize_struct("", fields, visitor)
    }
}
