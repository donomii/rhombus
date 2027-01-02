//! Explicit byte decoding uses byte bounds, independent of string scalar indices.
use crate::number::Number;
use crate::{arity_range, string, Error, Result, Value};
use num_traits::{Signed, ToPrimitive};

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let Value::Bytes(bytes) = receiver else {
        return None;
    };
    if matches!(name, "utf8_length" | "utf8_ref" | "utf8_index") {
        return Some(inspect(bytes, name, args));
    }
    if !matches!(name, "utf8_string" | "latin1_string") {
        return None;
    }
    Some((|| {
        let (replacement, _, selected) = selection(bytes, args)?;
        let latin1 = name == "latin1_string";
        // Preflight the decoded UTF-8 size before allocating. A large input can
        // have a small selected slice; unselected bytes are never decoded.
        let mut length: usize = 0;
        visit(selected, replacement, latin1, |part| {
            length = string::construction_length(length.checked_add(part.len()))?;
            Ok(())
        })?;
        let mut text = string::construction_storage(length)?;
        visit(selected, replacement, latin1, |part| {
            text.push_str(part);
            Ok(())
        })?;
        Ok(Value::string(&text))
    })())
}

fn selection<'a>(bytes: &'a [u8], args: &[Value]) -> Result<(Option<char>, usize, &'a [u8])> {
    arity_range(args, 0, 3)?;
    let replacement = match args.first() {
        None | Some(Value::Bool(false)) => None,
        Some(Value::Char(c)) => Some(*c),
        _ => {
            return Err(Error::new(
                "byte decoding expected a character or #false replacement",
            ))
        }
    };
    let start = args.get(1).map(Value::index).transpose()?.unwrap_or(0);
    let end = args
        .get(2)
        .map(Value::index)
        .transpose()?
        .unwrap_or(bytes.len());
    let selected = bytes
        .get(start..end)
        .ok_or_else(|| Error::new("byte decoding slice out of range"))?;
    Ok((replacement, start, selected))
}

fn natural_skip(value: &Value) -> Result<Option<usize>> {
    match value {
        Value::Number(Number::Exact(n)) if n.is_integer() && !n.is_negative() => {
            Ok(n.to_integer().to_usize())
        }
        _ => Err(Error::new(
            "UTF-8 skip expected a nonnegative exact integer",
        )),
    }
}

fn inspect(bytes: &[u8], name: &str, args: &[Value]) -> Result<Value> {
    let (skip, options) = if name == "utf8_length" {
        (Some(0), args)
    } else {
        arity_range(args, 1, 4)?;
        (natural_skip(&args[0])?, &args[1..])
    };
    let (replacement, mut offset, mut selected) = selection(bytes, options)?;
    let Some(skip) = skip else {
        // A skip larger than a machine index cannot name a character in any
        // represented byte vector. Still validate all options and bounds first.
        return Ok(Value::Bool(false));
    };
    let mut count = 0;
    while !selected.is_empty() {
        // Index queries inspect the prefix, not the character at the result.
        if name == "utf8_index" && count == skip {
            return Ok(Value::Number(Number::integer(offset)));
        }
        let Some((scalar, width)) = next_scalar(selected, replacement) else {
            return Ok(Value::Bool(false));
        };
        if name == "utf8_ref" && count == skip {
            return Ok(Value::Char(scalar));
        }
        count += 1;
        offset += width;
        selected = &selected[width..];
    }
    Ok(if name == "utf8_length" {
        Value::Number(Number::integer(count))
    } else {
        Value::Bool(false)
    })
}

fn next_scalar(bytes: &[u8], replacement: Option<char>) -> Option<(char, usize)> {
    let width = match bytes[0] {
        0..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => 0,
    };
    if width != 0 {
        if let Some(scalar) = bytes
            .get(..width)
            .and_then(|part| std::str::from_utf8(part).ok())
            .and_then(|text| text.chars().next())
        {
            return Some((scalar, width));
        }
    }
    replacement.map(|scalar| (scalar, 1))
}

fn visit(
    mut bytes: &[u8],
    replacement: Option<char>,
    latin1: bool,
    mut emit: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    if latin1 {
        for byte in bytes {
            emit(char::from(*byte).encode_utf8(&mut [0; 4]))?;
        }
        return Ok(());
    }
    while !bytes.is_empty() {
        match std::str::from_utf8(bytes) {
            Ok(valid) => {
                emit(valid)?;
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                emit(std::str::from_utf8(&bytes[..valid]).expect("validated UTF-8 prefix"))?;
                let replacement =
                    replacement.ok_or_else(|| Error::new("byte string is not valid UTF-8"))?;
                emit(replacement.encode_utf8(&mut [0; 4]))?;
                // The public decoder replaces each invalid byte, including
                // each byte of a truncated sequence, separately.
                bytes = &bytes[valid + 1..];
            }
        }
    }
    Ok(())
}
