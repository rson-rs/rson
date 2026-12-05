use serde::Deserializer;
use serde::de::value::StringDeserializer;
use serde::de::{DeserializeSeed, EnumAccess, IntoDeserializer, MapAccess, SeqAccess, VariantAccess};
use syn::{Expr, ExprCall, Ident};

use super::RsonDeserializer;
use super::error::{RsonDeError, RsonDeResult};
use super::parser::RsonParser;

pub struct RsonSeqAccessor<'a> {
    parser: &'a RsonParser,
    elems: Vec<&'a Expr>,
    index: usize,
}

impl<'a> RsonSeqAccessor<'a> {
    pub fn new(parser: &'a RsonParser, elems: impl IntoIterator<Item = &'a Expr>) -> Self {
        Self {
            parser,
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

        let deserializer = RsonDeserializer::new_with_expr(self.parser, elem);
        seed.deserialize(deserializer).map(Some).map_err(|err| err.at(*elem))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

pub struct RsonMapAccessor<'a> {
    parser: &'a RsonParser,
    elems: Vec<(&'a Expr, &'a Expr)>,
    index: usize,
}

impl<'a> RsonMapAccessor<'a> {
    pub fn new(parser: &'a RsonParser, elems: impl IntoIterator<Item = (&'a Expr, &'a Expr)>) -> Self {
        Self {
            parser,
            elems: elems.into_iter().collect(),
            index: 0,
        }
    }

    pub fn from_pairs(parser: &'a RsonParser, pairs: impl IntoIterator<Item = &'a Expr>) -> RsonDeResult<Self> {
        let elems = pairs
            .into_iter()
            .map(|pair| match pair {
                Expr::Tuple(tuple) if tuple.elems.len() == 2 => Ok((&tuple.elems[0], &tuple.elems[1])),
                _ => Err(RsonDeError::unexpected("`(key, value)` pair", pair)),
            })
            .collect::<RsonDeResult<Vec<_>>>()?;

        Ok(Self::new(parser, elems))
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

        let deserializer = RsonDeserializer::new_with_expr(self.parser, key_expr);
        seed.deserialize(deserializer)
            .map(Some)
            .map_err(|err| err.at(*key_expr))
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let (_, val_expr) = self.elems[self.index];
        self.index += 1;

        let deserializer = RsonDeserializer::new_with_expr(self.parser, val_expr);
        seed.deserialize(deserializer).map_err(|err| err.at(val_expr))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

pub struct RsonFieldMapAccessor<'a> {
    parser: &'a RsonParser,
    elems: Vec<(&'a Ident, &'a Expr)>,
    index: usize,
}

impl<'a> RsonFieldMapAccessor<'a> {
    pub fn new(parser: &'a RsonParser, elems: impl IntoIterator<Item = (&'a Ident, &'a Expr)>) -> Self {
        Self {
            parser,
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

        let deserializer: StringDeserializer<RsonDeError> = field.to_string().into_deserializer();
        seed.deserialize(deserializer).map(Some).map_err(|err| err.at(*field))
    }

    fn next_value_seed<V>(&mut self, seed: V) -> Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let (_, val_expr) = self.elems[self.index];
        self.index += 1;

        let deserializer = RsonDeserializer::new_with_expr(self.parser, val_expr);
        seed.deserialize(deserializer).map_err(|err| err.at(val_expr))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.elems.len() - self.index)
    }
}

pub struct RsonEnumAccessor<'a> {
    deserializer: RsonDeserializer<'a>,
}

impl<'a> RsonEnumAccessor<'a> {
    pub fn new(deserializer: RsonDeserializer<'a>) -> Self {
        Self { deserializer }
    }
}

impl<'a, 'de> EnumAccess<'de> for RsonEnumAccessor<'a> {
    type Error = RsonDeError;
    type Variant = Self;

    fn variant_seed<V>(self, seed: V) -> Result<(V::Value, Self::Variant), Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let value = seed.deserialize(self.deserializer)?;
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
                seed.deserialize(self.deserializer.duplicate_for_expr(&args[0]))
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
