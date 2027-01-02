//! String operations use Unicode scalar positions, never UTF-8 byte indices.
use crate::{arity, arity_range, number::Number, Error, Result, Value};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

// Constructors, join, replace, segmentation, case conversion and normalization share a checked
// result-byte budget. Other operations retain their existing allocation behavior.
const MAX_CONSTRUCTION_BYTES: usize = 16 * 1024 * 1024;
const MAX_SPLIT_FIELDS: usize = 1_000_000;

pub(crate) fn construction_length(length: Option<usize>) -> Result<usize> {
    length
        .filter(|&length| length <= MAX_CONSTRUCTION_BYTES)
        .ok_or_else(|| {
            Error::new("string construction exceeds the current limit (16777216 UTF-8 bytes)")
        })
}

pub(crate) fn construction_storage(bytes: usize) -> Result<String> {
    let mut text = String::new();
    text.try_reserve_exact(bytes)
        .map_err(|_| Error::new("could not allocate string construction storage"))?;
    Ok(text)
}

pub(crate) fn native(name: &str, args: &[Value]) -> Result<Value> {
    let text = match name {
        "String.append" => {
            return match args.split_first() {
                Some((receiver, args)) => call(receiver, "append", args),
                None => Ok(Value::string("")),
            };
        }
        "String.length"
        | "String.to_string"
        | "String.snapshot"
        | "String.to_list"
        | "String.to_sequence"
        | "String.upcase"
        | "String.downcase"
        | "String.foldcase"
        | "String.normalize_nfc"
        | "String.normalize_nfd"
        | "String.normalize_nfkc"
        | "String.normalize_nfkd" => {
            arity(args, 1)?;
            return call(&args[0], &name[7..], &args[1..]);
        }
        "String.get" | "String.find" | "String.contains" | "String.starts_with"
        | "String.ends_with" => {
            arity(args, 2)?;
            return call(&args[0], &name[7..], &args[1..]);
        }
        "String.substring" | "String.slice" => {
            arity_range(args, 2, 3)?;
            return call(&args[0], &name[7..], &args[1..]);
        }
        "String.utf8_length" | "String.grapheme_count" | "String.grapheme_span" => {
            arity_range(args, 1, 3)?;
            return call(&args[0], &name[7..], &args[1..]);
        }
        "String.from_number" => {
            arity(args, 1)?;
            number_string(&args[0])?
        }
        "String.from_int" => {
            arity(args, 1)?;
            integer_string(&args[0], 10)?
        }
        "String.make" => {
            arity(args, 2)?;
            let count = args[0].index()?;
            let Value::Char(c) = args[1] else {
                return Err(Error::new("String.make expected a character"));
            };
            let bytes = construction_length(count.checked_mul(c.len_utf8()))?;
            let mut text = construction_storage(bytes)?;
            for _ in 0..count {
                text.push(c);
            }
            text
        }
        "String.from_list" => {
            arity(args, 1)?;
            let error = || Error::new("String.from_list expected a list of characters");
            let Value::List(chars) = &args[0] else {
                return Err(error());
            };
            // Validate each element and the total byte count before allocating
            // output or copying any character. The source list is immutable.
            let mut bytes = 0usize;
            for value in chars.iter() {
                let Value::Char(c) = value else {
                    return Err(error());
                };
                bytes = construction_length(bytes.checked_add(c.len_utf8()))?;
            }
            let mut text = construction_storage(bytes)?;
            for value in chars.iter() {
                if let Value::Char(c) = value {
                    text.push(*c);
                }
            }
            text
        }
        "String.join" => return join(args, None),
        "String.split" | "String.trim" => {
            arity_range(args, 1, 2)?;
            return segment(args[0].as_string()?, name == "String.split", &args[1..]);
        }
        "String.replace" => {
            arity(args, 3)?;
            return replace(args[0].as_string()?, &args[1..], false);
        }
        _ => unreachable!(),
    };
    Ok(Value::String(text.into()))
}

/// String-only names diagnose incorrect receivers. Shared names preserve the
/// list implementation when the receiver is not a string.
pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let supported = match name {
        "substring" | "starts_with" | "ends_with" | "utf8_length" | "replace" | "split"
        | "trim" | "upcase" | "downcase" | "foldcase" | "normalize_nfc" | "normalize_nfd"
        | "normalize_nfkc" | "normalize_nfkd" | "grapheme_count" | "grapheme_span" => true,
        "find" | "contains" => !matches!(receiver, Value::List(_)),
        "to_string" => true,
        "length" | "get" | "append" | "slice" | "to_list" | "to_sequence" | "snapshot" => {
            matches!(receiver, Value::String(_))
        }
        _ => false,
    };
    supported.then(|| call(receiver, name, args))
}

fn call(receiver: &Value, name: &str, args: &[Value]) -> Result<Value> {
    let Value::String(storage) = receiver else {
        return Err(Error::new("expected a string"));
    };
    let text = storage.as_ref();
    match name {
        "snapshot" | "to_string" => {
            arity(args, 0)?;
            // All native strings are immutable: retain the original Rc storage.
            Ok(receiver.clone())
        }
        "length" => {
            arity(args, 0)?;
            Ok(Value::Number(Number::integer(text.chars().count())))
        }
        "get" => {
            arity(args, 1)?;
            scalar_get(text, args[0].index()?)
        }
        "foldcase" => {
            arity(args, 0)?;
            fold_case(text).map(|text| Value::String(text.into()))
        }
        "upcase" | "downcase" => {
            arity(args, 0)?;
            convert_case(text, name == "upcase").map(|text| Value::String(text.into()))
        }
        "normalize_nfc" | "normalize_nfd" | "normalize_nfkc" | "normalize_nfkd" => {
            arity(args, 0)?;
            normalize(text, name).map(|text| Value::String(text.into()))
        }
        "replace" => replace(text, args, false),
        "split" | "trim" => segment(text, name == "split", args),
        "to_list" => {
            arity(args, 0)?;
            Ok(Value::list(text.chars().map(Value::Char).collect()))
        }
        "to_sequence" => {
            arity(args, 0)?;
            Ok(crate::range::string_sequence(storage.clone()))
        }
        "append" => {
            let mut result = text.to_owned();
            for arg in args {
                result.push_str(arg.as_string()?);
            }
            Ok(Value::string(&result))
        }
        "substring" => {
            arity_range(args, 1, 2)?;
            let bounds = if args.len() == 1 {
                let Value::Range(range) = &args[0] else {
                    return Err(Error::new("substring with one argument expected a range"));
                };
                let bounds = range.slice_bounds(text.chars().count())?;
                byte_bounds(text, bounds.start, bounds.end)?
            } else {
                byte_bounds(text, args[0].index()?, args[1].index()?)?
            };
            Ok(Value::string(&text[bounds]))
        }
        "slice" => {
            arity_range(args, 1, 2)?;
            let length = text.chars().count();
            let start = args[0].as_number()?.relative_index(length)?;
            let end = match args.get(1) {
                Some(end) => end.as_number()?.relative_index(length)?,
                None => length,
            };
            Ok(Value::string(&text[byte_bounds(text, start, end)?]))
        }
        "utf8_length" | "grapheme_count" | "grapheme_span" => {
            arity_range(args, 0, 2)?;
            let start = args.first().map_or(Ok(0), Value::index)?;
            let end = match args.get(1) {
                Some(end) => end.index()?,
                None => text.chars().count(),
            };
            let bounds = byte_bounds(text, start, end)?;
            let slice = &text[bounds];
            let length = match name {
                "grapheme_count" => slice.graphemes(true).count(),
                "grapheme_span" => slice
                    .graphemes(true)
                    .next()
                    .map_or(0, |g| g.chars().count()),
                _ => slice.len(),
            };
            Ok(Value::Number(Number::integer(length)))
        }
        "find" | "contains" | "starts_with" | "ends_with" => {
            arity(args, 1)?;
            let pattern = args[0].as_string()?;
            Ok(match name {
                "find" => text.find(pattern).map_or(Value::Bool(false), |byte| {
                    Value::Number(Number::integer(text[..byte].chars().count()))
                }),
                "contains" => Value::Bool(text.contains(pattern)),
                "starts_with" => Value::Bool(text.starts_with(pattern)),
                "ends_with" => Value::Bool(text.ends_with(pattern)),
                _ => unreachable!(),
            })
        }
        _ => unreachable!(),
    }
}

/// Shared by namespace/receiver get and the implicit indexing operation.
pub(crate) fn scalar_get(text: &str, index: usize) -> Result<Value> {
    text.chars()
        .nth(index)
        .map(Value::Char)
        .ok_or_else(|| Error::new("string index out of range"))
}

/// Validate scalar bounds and translate them to valid UTF-8 boundaries. Appending
/// text.len() admits the end position, including empty strings/slices. No index
/// arithmetic can overflow for arbitrary-precision inputs rejected by Value::index.
fn byte_bounds(text: &str, start: usize, end: usize) -> Result<Range<usize>> {
    if start > end {
        return Err(Error::new("invalid string bounds"));
    }
    let offset = |index| {
        text.char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(text.len()))
            .nth(index)
    };
    let start = offset(start).ok_or_else(|| Error::new("string index out of range"))?;
    let end = offset(end).ok_or_else(|| Error::new("string index out of range"))?;
    Ok(start..end)
}

/// Literal replacements are non-overlapping and insert replacement text verbatim.
/// Empty patterns match scalar boundaries (including both ends), never UTF-8 bytes.
fn replace(text: &str, args: &[Value], all: bool) -> Result<Value> {
    arity(args, 2)?;
    let from = args[0].as_string()?;
    let to = args[1].as_string()?;
    let matches = text
        .match_indices(from)
        .take(if all { usize::MAX } else { 1 });
    let count = matches.clone().count();
    // Check the final result only: a large input can shrink below the budget.
    let bytes = construction_length(
        from.len()
            .checked_mul(count)
            .and_then(|removed| text.len().checked_sub(removed))
            .and_then(|remaining| {
                to.len()
                    .checked_mul(count)
                    .and_then(|added| remaining.checked_add(added))
            }),
    )?;
    let mut result = construction_storage(bytes)?;
    let mut end = 0;
    for (start, matched) in matches {
        result.push_str(&text[end..start]);
        result.push_str(to);
        end = start + matched.len();
    }
    result.push_str(&text[end..]);
    Ok(Value::String(result.into()))
}

fn join(args: &[Value], before_last: Option<&Value>) -> Result<Value> {
    arity_range(args, 1, 2)?;
    let Value::List(parts) = &args[0] else {
        return Err(Error::new("String.join expected a list of strings"));
    };
    // Validate every contract even when a separator/element is unused.
    for part in parts.iter() {
        if !matches!(part, Value::String(_)) {
            return Err(Error::new("String.join expected a list of strings"));
        }
    }
    let separator = args.get(1).map_or(Ok(" "), Value::as_string)?;
    let before_last = before_last.map_or(Ok(separator), Value::as_string)?;
    let mut bytes =
        construction_length(separator.len().checked_mul(parts.len().saturating_sub(2)))?;
    if parts.len() > 1 {
        bytes = construction_length(bytes.checked_add(before_last.len()))?;
    }
    for part in parts.iter() {
        bytes = construction_length(bytes.checked_add(part.as_string()?.len()))?;
    }
    let mut text = construction_storage(bytes)?;
    for (index, part) in parts.iter().enumerate() {
        if index != 0 {
            text.push_str(if index + 1 == parts.len() {
                before_last
            } else {
                separator
            });
        }
        text.push_str(part.as_string()?);
    }
    Ok(Value::String(text.into()))
}

/// The caller rejects duplicate labels before selecting a native implementation.
fn keyword_value<'a>(
    keywords: &'a [(&str, Value)],
    label: &str,
    operation: &str,
) -> Result<Option<&'a Value>> {
    for (name, _) in keywords {
        if *name != label {
            return Err(Error::new(format!(
                "{operation} does not accept keyword ~{name}"
            )));
        }
    }
    Ok(keywords.first().map(|(_, value)| value))
}

pub(crate) fn native_keywords(
    name: &str,
    args: &[Value],
    keywords: &[(&str, Value)],
) -> Result<Value> {
    match name {
        "String.from_int" => from_int_keywords(args, keywords),
        "String.join" => join(args, keyword_value(keywords, "before_last", name)?),
        "String.replace" => {
            arity(args, 3)?;
            replace_keywords(&args[0], &args[1..], keywords)
        }
        "String.trim" => {
            arity_range(args, 1, 2)?;
            trim_keywords(&args[0], &args[1..], keywords)
        }
        "String.split" => {
            arity_range(args, 1, 2)?;
            split_keywords(&args[0], &args[1..], keywords)
        }
        _ => unreachable!(),
    }
}

pub(crate) fn replace_keywords(
    receiver: &Value,
    args: &[Value],
    keywords: &[(&str, Value)],
) -> Result<Value> {
    let text = receiver.as_string()?;
    let all = keyword_value(keywords, "all", "String.replace")?.is_some_and(Value::truthy);
    replace(text, args, all)
}

// Match the public default string methods, not Rust's Unicode whitespace set.
// Splitting preserves vertical tabs; trimming removes them.
fn split_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}
fn trim_space(c: char) -> bool {
    split_space(c) || c == '\x0b'
}

fn literal_trim_bounds(
    text: &str,
    separator: &str,
    start_enabled: bool,
    end_enabled: bool,
    repeat: bool,
) -> Range<usize> {
    // Both ends match against the original text. Empty matches make no progress;
    // handle them before the repetition loops, then collapse overlapping bounds.
    if separator.is_empty() {
        return 0..text.len();
    }
    let mut start = 0;
    if start_enabled {
        while text[start..].starts_with(separator) {
            start += separator.len();
            if !repeat {
                break;
            }
        }
    }
    let mut end = text.len();
    if end_enabled {
        while text[..end].ends_with(separator) {
            end -= separator.len();
            if !repeat {
                break;
            }
        }
    }
    start..end.max(start)
}

pub(crate) fn trim_keywords(
    receiver: &Value,
    args: &[Value],
    keywords: &[(&str, Value)],
) -> Result<Value> {
    let text = receiver.as_string()?;
    let (mut start, mut end, mut repeat) = (true, true, false);
    for (name, value) in keywords {
        match *name {
            "start" => start = value.truthy(),
            "end" => end = value.truthy(),
            "repeat" => repeat = value.truthy(),
            _ => {
                return Err(Error::new(format!(
                    "String.trim does not accept keyword ~{name}"
                )))
            }
        }
    }
    trim(text, args, start, end, repeat)
}

fn trim(
    text: &str,
    args: &[Value],
    start_enabled: bool,
    end_enabled: bool,
    repeat: bool,
) -> Result<Value> {
    arity_range(args, 0, 1)?;
    // Validate the separator even when both ends are disabled.
    let bounds = if let Some(separator) = args.first() {
        let separator = separator.as_string()?;
        if repeat && separator.is_empty() {
            return Err(Error::new("String.trim cannot repeat an empty separator"));
        }
        literal_trim_bounds(text, separator, start_enabled, end_enabled, repeat)
    } else {
        // The public default is already a whitespace repetition pattern, so
        // ~repeat does not change it. Preserve the existing ASCII whitespace set.
        let start = if start_enabled {
            text.len() - text.trim_start_matches(trim_space).len()
        } else {
            0
        };
        let end = if end_enabled {
            text.trim_end_matches(trim_space).len()
        } else {
            text.len()
        };
        start..end.max(start)
    };
    let trimmed = &text[bounds];
    let bytes = construction_length(Some(trimmed.len()))?;
    let mut output = construction_storage(bytes)?;
    output.push_str(trimmed);
    Ok(Value::String(output.into()))
}

fn segment(text: &str, split_mode: bool, args: &[Value]) -> Result<Value> {
    if split_mode {
        split(text, args, true, false)
    } else {
        trim(text, args, true, true, false)
    }
}

pub(crate) fn split_keywords(
    receiver: &Value,
    args: &[Value],
    keywords: &[(&str, Value)],
) -> Result<Value> {
    let text = receiver.as_string()?;
    let (mut trim_edges, mut repeat) = (true, false);
    for (name, value) in keywords {
        match *name {
            "trim" => trim_edges = value.truthy(),
            "repeat" => repeat = value.truthy(),
            _ => {
                return Err(Error::new(format!(
                    "String.split does not accept keyword ~{name}"
                )))
            }
        }
    }
    split(text, args, trim_edges, repeat)
}

fn split(text: &str, args: &[Value], trim_edges: bool, repeat: bool) -> Result<Value> {
    arity_range(args, 0, 1)?;
    let separator = args.first().map(Value::as_string).transpose()?;
    let text = if let Some(separator) = separator {
        if repeat && separator.is_empty() {
            return Err(Error::new("String.split cannot repeat an empty separator"));
        }
        if trim_edges {
            &text[literal_trim_bounds(text, separator, true, true, repeat)]
        } else {
            text
        }
    } else if trim_edges {
        text.trim_matches(split_space)
    } else {
        text
    };
    if separator == Some("") {
        // The non-repeating empty delimiter splits at scalar boundaries, with
        // both boundary fields retained, even for empty input and ~trim true.
        return collect_fields(text.split(""));
    }
    collect_fields(SplitFields {
        remaining: text,
        separator,
        repeat,
        finished: false,
    })
}

/// Borrowed fields with no intermediate allocation. Cloning restarts the same
/// remaining scan for preflight counting before collect_fields allocates output.
#[derive(Clone)]
struct SplitFields<'a> {
    remaining: &'a str,
    // None is the public default ASCII whitespace repetition pattern.
    // Some is always a nonempty literal (the empty case uses str::split).
    separator: Option<&'a str>,
    repeat: bool,
    finished: bool,
}
impl<'a> Iterator for SplitFields<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        let found = match self.separator {
            Some(separator) => self.remaining.find(separator),
            None => self.remaining.find(split_space),
        };
        if let Some(start) = found {
            let mut end = start;
            if let Some(separator) = self.separator {
                end += separator.len();
                if self.repeat {
                    while self.remaining[end..].starts_with(separator) {
                        end += separator.len();
                    }
                }
            } else {
                // Every character in this whitespace set is one UTF-8 byte.
                while self.remaining[end..]
                    .chars()
                    .next()
                    .is_some_and(split_space)
                {
                    end += 1;
                }
            }
            let field = &self.remaining[..start];
            self.remaining = &self.remaining[end..];
            Some(field)
        } else {
            self.finished = true;
            Some(self.remaining)
        }
    }
}

fn collect_fields<'a>(fields: impl Iterator<Item = &'a str> + Clone) -> Result<Value> {
    let mut count = 0usize;
    let mut bytes = 0usize;
    for part in fields.clone() {
        count += 1;
        if count > MAX_SPLIT_FIELDS {
            return Err(Error::new(
                "string split exceeds the current limit (1000000 fields)",
            ));
        }
        bytes = construction_length(bytes.checked_add(part.len()))?;
    }
    // The public splitter turns only a singleton empty result into an empty
    // list. Interior and repeated boundary empty fields must be retained.
    if count == 1 && bytes == 0 {
        return Ok(Value::list(vec![]));
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count)
        .map_err(|_| Error::new("could not allocate string split storage"))?;
    for part in fields {
        let mut text = construction_storage(part.len())?;
        text.push_str(part);
        output.push(Value::String(text.into()));
    }
    Ok(Value::list(output))
}

// Rust's string lowercasing handles contextual final sigma, unlike mapping
// char::to_lowercase over independent scalars. Its contextual sigma variants
// have equal UTF-8 lengths, so scalar mappings can preflight the output budget.
// Recheck the actual result to keep the returned-size limit explicit as Rust's
// Unicode data evolves. Standard-library conversion itself uses infallible
// allocation, as does the final Rc conversion elsewhere in this module.
fn convert_case(text: &str, uppercase: bool) -> Result<String> {
    let mut bytes = 0usize;
    for scalar in text.chars() {
        let mapped_bytes: usize = if uppercase {
            scalar.to_uppercase().map(char::len_utf8).sum()
        } else {
            scalar.to_lowercase().map(char::len_utf8).sum()
        };
        bytes = construction_length(bytes.checked_add(mapped_bytes))?;
    }
    let result = if uppercase {
        text.to_uppercase()
    } else {
        text.to_lowercase()
    };
    construction_length(Some(result.len()))?;
    Ok(result)
}

fn normalize(text: &str, form: &str) -> Result<String> {
    match form {
        "normalize_nfc" => normalized_storage(text.nfc()),
        "normalize_nfd" => normalized_storage(text.nfd()),
        "normalize_nfkc" => normalized_storage(text.nfkc()),
        "normalize_nfkd" => normalized_storage(text.nfkd()),
        _ => unreachable!(),
    }
}

fn normalized_storage(scalars: impl Iterator<Item = char> + Clone) -> Result<String> {
    // Normalize in both passes: input byte length does not bound the normalized
    // output, and composition can reduce it. Do not insert stream-safe joiners.
    let bytes = scalars.clone().try_fold(0usize, |bytes, scalar| {
        construction_length(bytes.checked_add(scalar.len_utf8()))
    })?;
    let mut result = construction_storage(bytes)?;
    result.extend(scalars);
    Ok(result)
}

// The pinned crate provides Unicode 16 C+S mappings. Every S entry has an F
// override in the generated table, so F first and C+S fallback gives exactly
// Unicode default full folding (C+F), without the locale-sensitive T mappings.
fn fold_mapping(c: char) -> Result<([char; 3], usize)> {
    if c.is_ascii() {
        return Ok(([c.to_ascii_lowercase(), '\0', '\0'], 1));
    }
    let table = crate::fold_data::FULL_FOLD_EXPANSIONS;
    if let Ok(index) = table.binary_search_by_key(&(c as u32), |entry| entry.0) {
        return Ok((table[index].1, table[index].2));
    }
    let folded = match unicode_case_mapping::case_folded(c) {
        Some(code) => char::from_u32(code.get())
            .ok_or_else(|| Error::new("invalid Unicode case-fold table result"))?,
        None => c,
    };
    Ok(([folded, '\0', '\0'], 1))
}

fn fold_case(text: &str) -> Result<String> {
    // Count the result before allocating it. A source can exceed the budget
    // when folding shrinks it, so the input byte length is not the limit.
    let mut bytes = 0usize;
    for c in text.chars() {
        let (mapping, length) = fold_mapping(c)?;
        for c in mapping.into_iter().take(length) {
            bytes = construction_length(bytes.checked_add(c.len_utf8()))?;
        }
    }
    let mut result = construction_storage(bytes)?;
    for c in text.chars() {
        let (mapping, length) = fold_mapping(c)?;
        result.extend(mapping.into_iter().take(length));
    }
    Ok(result)
}

pub(crate) fn from_int_keywords(args: &[Value], keywords: &[(&str, Value)]) -> Result<Value> {
    arity(args, 1)?;
    let mut radix = 10;
    for (keyword, value) in keywords {
        if *keyword != "radix" {
            return Err(Error::new(format!(
                "String.from_int does not accept keyword ~{keyword}"
            )));
        }
        radix = value
            .index()
            .ok()
            .filter(|n| (2..=16).contains(n))
            .ok_or_else(|| {
                Error::new("String.from_int ~radix expected an exact integer in 2..=16")
            })? as u32;
    }
    Ok(Value::string(&integer_string(&args[0], radix)?))
}

fn integer_string(value: &Value, radix: u32) -> Result<String> {
    let Value::Number(Number::Exact(n)) = value else {
        return Err(Error::new("String.from_int expected an exact integer"));
    };
    if !n.is_integer() {
        return Err(Error::new("String.from_int expected an exact integer"));
    }
    // Format the arbitrary-precision numerator directly without narrowing.
    let text = n.numer().to_str_radix(radix);
    construction_length(Some(text.len()))?;
    Ok(text)
}

fn number_string(value: &Value) -> Result<String> {
    let Value::Number(number) = value else {
        return Err(Error::new("String.from_number expected a number"));
    };
    let text = match number {
        Number::Inexact(n) if n.is_nan() => "+nan.0".to_owned(),
        Number::Inexact(n) if *n == f64::INFINITY => "+inf.0".to_owned(),
        Number::Inexact(n) if *n == f64::NEG_INFINITY => "-inf.0".to_owned(),
        // Exact integers/rationals never pass through binary64. Finite inexact
        // values retain native shortest formatting, including negative zero.
        _ => {
            let mut text = number.to_string();
            if let Some(exponent) = text.find('e') {
                if !text[exponent + 1..].starts_with(['+', '-']) {
                    text.insert(exponent + 1, '+');
                }
            }
            text
        }
    };
    construction_length(Some(text.len()))?;
    Ok(text)
}
