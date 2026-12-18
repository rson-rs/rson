//! Output formatting: the [`Formatter`] trait, [`CompactFormatter`] and [`PrettyFormatter`].

use std::io;

/// Decides how the pieces of a document are written: punctuation, whitespace, number formats.
///
/// All methods have a default implementation that writes the compact form.
pub trait Formatter {
    #[inline]
    fn begin_let<W>(&mut self, writer: &mut W, var_name: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"let ")?;
        writer.write_all(var_name.as_bytes())?;
        writer.write_all(b"=")
    }

    #[inline]
    fn end_let<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b";")
    }

    #[inline]
    fn write_none<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"None")
    }

    #[inline]
    fn write_unit<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"()")
    }

    #[inline]
    fn write_bool<W>(&mut self, writer: &mut W, value: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let buf: &[u8] = if value { b"true" as &[u8] } else { b"false" as &[u8] };
        writer.write_all(buf)
    }

    #[inline]
    fn write_int<W>(&mut self, writer: &mut W, value: i64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let mut buffer = itoa::Buffer::new();
        let s = buffer.format(value);
        writer.write_all(s.as_bytes())
    }

    #[inline]
    fn write_i128<W>(&mut self, writer: &mut W, value: i128) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let mut buffer = itoa::Buffer::new();
        let s = buffer.format(value);
        writer.write_all(s.as_bytes())
    }

    #[inline]
    fn write_uint<W>(&mut self, writer: &mut W, value: u64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let mut buffer = itoa::Buffer::new();
        let s = buffer.format(value);
        writer.write_all(s.as_bytes())
    }

    #[inline]
    fn write_u128<W>(&mut self, writer: &mut W, value: u128) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let mut buffer = itoa::Buffer::new();
        let s = buffer.format(value);
        writer.write_all(s.as_bytes())
    }

    #[inline]
    fn write_f32<W>(&mut self, writer: &mut W, value: f32) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if value.is_nan() {
            writer.write_all(b"f32::NAN")
        } else if value.is_infinite() {
            writer.write_all(if value > 0.0 {
                b"f32::INFINITY" as &[u8]
            } else {
                b"f32::NEG_INFINITY" as &[u8]
            })
        } else {
            let mut buffer = ryu::Buffer::new();
            let s = buffer.format_finite(value);
            writer.write_all(s.as_bytes())
        }
    }

    #[inline]
    fn write_f64<W>(&mut self, writer: &mut W, value: f64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if value.is_nan() {
            writer.write_all(b"f64::NAN")
        } else if value.is_infinite() {
            writer.write_all(if value > 0.0 {
                b"f64::INFINITY" as &[u8]
            } else {
                b"f64::NEG_INFINITY" as &[u8]
            })
        } else {
            let mut buffer = ryu::Buffer::new();
            let s = buffer.format_finite(value);
            writer.write_all(s.as_bytes())
        }
    }

    fn begin_some<W>(&mut self, writer: &mut W, explicit: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if explicit { writer.write_all(b"Some(") } else { Ok(()) }
    }

    #[inline]
    fn end_some<W>(&mut self, writer: &mut W, explicit: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if explicit { writer.write_all(b")") } else { Ok(()) }
    }

    #[inline]
    fn begin_tuple<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"(")
    }

    #[inline]
    fn end_tuple<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b")")
    }

    #[inline]
    fn end_single_tuple_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b",")
    }

    #[inline]
    fn begin_newtype<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"(")
    }

    #[inline]
    fn end_newtype<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b")")
    }

    fn write_comment<W>(&mut self, writer: &mut W, text: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        write_block_comment(writer, text)
    }

    #[inline]
    fn before_begin_string<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        Ok(())
    }

    #[inline]
    fn after_end_string<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        Ok(())
    }

    #[inline]
    fn write_raw<W>(&mut self, writer: &mut W, fragment: impl AsRef<[u8]>) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(fragment.as_ref())
    }

    #[inline]
    fn write_variant_name<W>(&mut self, writer: &mut W, enum_name: &str, variant: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.write_raw(writer, enum_name)?;
        self.write_raw(writer, b"::")?;
        self.write_raw(writer, variant)
    }

    fn write_byte_string<W>(&mut self, writer: &mut W, value: &[u8]) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"b\"")?;
        write!(writer, "{}", value.escape_ascii())?;
        writer.write_all(b"\"")
    }

    #[inline]
    fn begin_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"[")
    }

    #[inline]
    fn end_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"]")
    }

    #[inline]
    fn begin_array_value<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if first { Ok(()) } else { writer.write_all(b",") }
    }

    #[inline]
    fn end_array_value<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        Ok(())
    }

    #[inline]
    fn before_begin_struct<W>(&mut self, writer: &mut W, name: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(name.as_bytes())
    }

    #[inline]
    fn begin_struct<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"{")
    }

    #[inline]
    fn end_struct<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"}")
    }

    #[inline]
    fn begin_struct_key<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if first { Ok(()) } else { writer.write_all(b",") }
    }

    #[inline]
    fn end_struct_key<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        Ok(())
    }

    #[inline]
    fn begin_struct_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b":")
    }

    #[inline]
    fn end_struct_value<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        Ok(())
    }

    #[inline]
    fn rest_struct<W>(&mut self, writer: &mut W, is_empty_fields: bool, rest_var: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.begin_struct_key(writer, is_empty_fields)?;
        writer.write_all("..".as_bytes())?;
        writer.write_all(rest_var.as_bytes())
    }

    #[inline]
    fn before_begin_map<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"map!")
    }
}

/// Writes without whitespace.
#[derive(Clone, Copy, Debug)]
pub struct CompactFormatter;

impl Formatter for CompactFormatter {}

const MAX_TRACKED_DEPTH: usize = 128;

/// Writes one item per line, indented.
///
/// ```
/// use rson_rs::ser::{self, formatter::PrettyFormatter};
///
/// let formatter = PrettyFormatter::with_indent(b"  ").with_compact_tuples(true);
/// let output = ser::builder(formatter).to_string(&vec![(1, 2), (3, 4)])?;
/// assert_eq!(output, "[\n  (1, 2),\n  (3, 4),\n]");
/// # Ok::<(), rson_rs::RsonSerError>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct PrettyFormatter<'a> {
    current_indent: usize,
    depth: usize,
    compact_levels: u128,
    is_next_map: bool,
    indent: &'a [u8],
    has_value: bool,
    explicit_some: bool,
    full_enum_variant_name: bool,
    use_trailing_comma: bool,
    compact_arrays: bool,
    compact_tuples: bool,
    compact_structs: bool,
    compact_maps: bool,
    depth_limit: Option<usize>,
}

impl<'a> Default for PrettyFormatter<'a> {
    fn default() -> Self {
        PrettyFormatter::new()
    }
}

impl<'a> PrettyFormatter<'a> {
    /// Creates a formatter that indents with four spaces.
    pub fn new() -> Self {
        PrettyFormatter::with_indent(b"    ")
    }

    /// Creates a formatter that indents with the given bytes, which must be whitespace.
    pub fn with_indent(indent: &'a [u8]) -> Self {
        PrettyFormatter {
            current_indent: 0,
            depth: 0,
            compact_levels: 0,
            is_next_map: false,
            indent,
            has_value: false,
            explicit_some: false,
            full_enum_variant_name: true,
            use_trailing_comma: true,
            compact_arrays: false,
            compact_tuples: false,
            compact_structs: false,
            compact_maps: false,
            depth_limit: None,
        }
    }

    /// Writes `Some(value)` instead of just `value`. Off by default.
    pub fn with_explicit_some(mut self, explicit_some: bool) -> Self {
        self.explicit_some = explicit_some;
        self
    }

    /// Writes `Enum::Variant` instead of just `Variant`. On by default.
    ///
    /// Without the enum name, variants inside untagged, tagged and flattened types cannot be read back.
    pub fn with_full_enum_variant_name(mut self, full_enum_variant_name: bool) -> Self {
        self.full_enum_variant_name = full_enum_variant_name;
        self
    }

    /// Writes a comma after the last item of a multi-line container. On by default.
    pub fn with_use_trailing_comma(mut self, use_trailing_comma: bool) -> Self {
        self.use_trailing_comma = use_trailing_comma;
        self
    }

    /// Writes sequences on one line: `[1, 2, 3]`. Off by default.
    pub fn with_compact_arrays(mut self, compact_arrays: bool) -> Self {
        self.compact_arrays = compact_arrays;
        self
    }

    /// Writes tuples, tuple structs and tuple variants on one line: `(1, 2)`. Off by default.
    pub fn with_compact_tuples(mut self, compact_tuples: bool) -> Self {
        self.compact_tuples = compact_tuples;
        self
    }

    /// Writes structs and struct variants on one line: `Point { x: 1, y: 2 }`. Off by default.
    pub fn with_compact_structs(mut self, compact_structs: bool) -> Self {
        self.compact_structs = compact_structs;
        self
    }

    /// Writes maps on one line: `map! { 1: 2 }`. Off by default.
    pub fn with_compact_maps(mut self, compact_maps: bool) -> Self {
        self.compact_maps = compact_maps;
        self
    }

    /// Writes containers nested deeper than `depth_limit` on one line. The outermost container has depth 1.
    pub fn with_depth_limit(mut self, depth_limit: usize) -> Self {
        self.depth_limit = Some(depth_limit);
        self
    }

    fn is_compact(&self) -> bool {
        self.depth < MAX_TRACKED_DEPTH && self.compact_levels & (1 << self.depth) != 0
    }

    fn open(&mut self, is_compact_kind: bool) {
        self.depth += 1;
        self.has_value = false;

        let is_compact = self.depth < MAX_TRACKED_DEPTH
            && (is_compact_kind || self.depth_limit.is_some_and(|limit| self.depth > limit));
        if is_compact {
            self.compact_levels |= 1 << self.depth;
        } else {
            if self.depth < MAX_TRACKED_DEPTH {
                self.compact_levels &= !(1 << self.depth);
            }
            self.current_indent += 1;
        }
    }

    fn close<W>(&mut self, writer: &mut W, compact_padding: &[u8]) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let is_compact = self.is_compact();
        if !is_compact {
            self.current_indent -= 1;
        }
        self.depth -= 1;

        if !self.has_value {
            Ok(())
        } else if is_compact {
            writer.write_all(compact_padding)
        } else {
            writer.write_all(b"\n")?;
            indent(writer, self.current_indent, self.indent)
        }
    }

    fn begin_value<W>(&mut self, writer: &mut W, first: bool, compact_padding: &[u8]) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.is_compact() {
            writer.write_all(if first { compact_padding } else { b", " })
        } else {
            writer.write_all(if first || self.use_trailing_comma {
                b"\n"
            } else {
                b",\n"
            })?;
            indent(writer, self.current_indent, self.indent)
        }
    }

    fn end_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.use_trailing_comma && !self.is_compact() {
            writer.write_all(b",")?;
        }
        self.has_value = true;
        Ok(())
    }
}

impl<'a> Formatter for PrettyFormatter<'a> {
    #[inline]
    fn begin_let<W>(&mut self, writer: &mut W, var_name: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b"let ")?;
        writer.write_all(var_name.as_bytes())?;
        writer.write_all(b" = ")
    }

    #[inline]
    fn begin_some<W>(&mut self, writer: &mut W, explicit: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if explicit || self.explicit_some {
            writer.write_all(b"Some(")
        } else {
            Ok(())
        }
    }

    #[inline]
    fn end_some<W>(&mut self, writer: &mut W, explicit: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if explicit || self.explicit_some {
            writer.write_all(b")")
        } else {
            Ok(())
        }
    }

    #[inline]
    fn begin_tuple<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.open(self.compact_tuples);
        writer.write_all(b"(")
    }

    #[inline]
    fn end_tuple<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.close(writer, b"")?;
        writer.write_all(b")")
    }

    #[inline]
    fn end_single_tuple_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.use_trailing_comma && !self.is_compact() {
            Ok(())
        } else {
            writer.write_all(b",")
        }
    }

    fn write_comment<W>(&mut self, writer: &mut W, text: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.is_compact() {
            write_block_comment(writer, text)?;
            return writer.write_all(b" ");
        }

        for line in text.lines() {
            writer.write_all(b"//")?;
            if !line.is_empty() {
                writer.write_all(b" ")?;
                writer.write_all(line.as_bytes())?;
            }
            writer.write_all(b"\n")?;
            indent(writer, self.current_indent, self.indent)?;
        }
        Ok(())
    }

    #[inline]
    fn begin_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.open(self.compact_arrays);
        writer.write_all(b"[")
    }

    #[inline]
    fn end_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.close(writer, b"")?;
        writer.write_all(b"]")
    }

    #[inline]
    fn begin_array_value<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.begin_value(writer, first, b"")
    }

    #[inline]
    fn end_array_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.end_value(writer)
    }

    #[inline]
    fn before_begin_struct<W>(&mut self, writer: &mut W, name: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.is_next_map = false;
        writer.write_all(name.as_bytes())?;
        writer.write_all(b" ")
    }

    #[inline]
    fn begin_struct<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.open(if self.is_next_map {
            self.compact_maps
        } else {
            self.compact_structs
        });
        self.is_next_map = false;
        writer.write_all(b"{")
    }

    #[inline]
    fn end_struct<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.close(writer, b" ")?;
        writer.write_all(b"}")
    }

    #[inline]
    fn begin_struct_key<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.begin_value(writer, first, b" ")
    }

    #[inline]
    fn begin_struct_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        writer.write_all(b": ")
    }

    #[inline]
    fn end_struct_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.end_value(writer)
    }

    #[inline]
    fn rest_struct<W>(&mut self, writer: &mut W, is_empty_fields: bool, rest_var: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.begin_struct_key(writer, is_empty_fields)?;
        writer.write_all("..".as_bytes())?;
        self.has_value = true;
        writer.write_all(rest_var.as_bytes())
    }

    #[inline]
    fn before_begin_map<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.is_next_map = true;
        writer.write_all(b"map! ")
    }

    #[inline]
    fn write_variant_name<W>(&mut self, writer: &mut W, enum_name: &str, variant: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.full_enum_variant_name {
            self.write_raw(writer, enum_name)?;
            self.write_raw(writer, b"::")?;
        }
        self.write_raw(writer, variant)
    }
}

fn indent<W>(writer: &mut W, n: usize, indent: &[u8]) -> io::Result<()>
where
    W: ?Sized + io::Write,
{
    for _ in 0..n {
        writer.write_all(indent)?;
    }

    Ok(())
}

fn write_block_comment<W>(writer: &mut W, text: &str) -> io::Result<()>
where
    W: ?Sized + io::Write,
{
    writer.write_all(b"/* ")?;
    writer.write_all(text.replace("*/", "* /").replace("/*", "/ *").as_bytes())?;
    writer.write_all(b" */")
}
