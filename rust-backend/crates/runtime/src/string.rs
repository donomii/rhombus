//! String operations use Unicode scalar positions, never UTF-8 byte indices.
use crate::{arity, arity_range, number::Number, Error, Result, Value};
use std::ops::Range;

/// String-only names diagnose incorrect receivers. Shared names preserve the
/// list implementation when the receiver is not a string.
pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let supported = match name {
        "substring" | "starts_with" | "ends_with" | "utf8_length" => true,
        "find" | "contains" => !matches!(receiver, Value::List(_)),
        "append" | "slice" | "to_list" | "to_sequence" => matches!(receiver, Value::String(_)),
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
        "utf8_length" => {
            arity_range(args, 0, 2)?;
            let start = args.first().map_or(Ok(0), Value::index)?;
            let end = match args.get(1) {
                Some(end) => end.index()?,
                None => text.chars().count(),
            };
            let bounds = byte_bounds(text, start, end)?;
            Ok(Value::Number(Number::integer(bounds.len())))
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
