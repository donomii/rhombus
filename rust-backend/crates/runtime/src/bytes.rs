//! Byte storage, mutation and decoding use byte bounds, independent of string indices.
use crate::number::Number;
use crate::{arity, arity_range, range, string, Error, Result, Value};
use num_traits::{Signed, ToPrimitive};

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    if !receiver.is_bytes() {
        return None;
    }
    if matches!(
        name,
        "copy" | "snapshot" | "to_list" | "to_sequence" | "set"
    ) {
        return Some(operation(receiver, name, args));
    }
    let bytes = receiver.as_bytes().unwrap();
    if matches!(name, "utf8_length" | "utf8_ref" | "utf8_index") {
        return Some(inspect(&bytes, name, args));
    }
    if !matches!(name, "utf8_string" | "latin1_string") {
        return None;
    }
    Some((|| {
        let (replacement, _, selected) = selection(&bytes, args)?;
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

fn natural_skip(value: &Value, context: &str) -> Result<Option<usize>> {
    match value {
        Value::Number(Number::Exact(n)) if n.is_integer() && !n.is_negative() => {
            Ok(n.to_integer().to_usize())
        }
        _ => Err(Error::new(format!(
            "{context} expected a nonnegative exact integer"
        ))),
    }
}

fn inspect(bytes: &[u8], name: &str, args: &[Value]) -> Result<Value> {
    let (skip, options) = if name == "utf8_length" {
        (Some(0), args)
    } else {
        arity_range(args, 1, 4)?;
        (natural_skip(&args[0], "UTF-8 skip")?, &args[1..])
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

// Native allocation budget, independent of the public language's value domain.
const MAX_BYTES: usize = 16 * 1024 * 1024;
fn storage(length: usize) -> Result<Vec<u8>> {
    if length > MAX_BYTES {
        return Err(Error::new(
            "byte construction exceeds the current limit (16777216 bytes)",
        ));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::new("could not allocate byte construction storage"))?;
    Ok(bytes)
}
fn byte(value: &Value) -> Result<u8> {
    match value {
        Value::Number(Number::Exact(n)) if n.is_integer() => n.to_integer().to_u8(),
        _ => None,
    }
    .ok_or_else(|| Error::new("expected a Byte (exact integer from 0 through 255)"))
}
pub(crate) fn construct(name: &str, args: &[Value]) -> Result<Value> {
    let mut bytes;
    if name == "Bytes.make" {
        arity_range(args, 1, 2)?;
        let count = natural_skip(&args[0], "Bytes.make length")?.ok_or_else(|| {
            Error::new("byte construction exceeds the current limit (16777216 bytes)")
        })?;
        let fill = args.get(1).map(byte).transpose()?.unwrap_or(0);
        bytes = storage(count)?;
        bytes.resize(count, fill);
    } else {
        arity(args, 1)?;
        let items = args[0].as_list()?;
        for item in items {
            byte(item)?;
        }
        bytes = storage(items.len())?;
        for item in items {
            bytes.push(byte(item)?);
        }
    }
    Ok(Value::mutable_bytes(bytes))
}
fn operation(receiver: &Value, name: &str, args: &[Value]) -> Result<Value> {
    arity(args, if name == "set" { 2 } else { 0 })?;
    if name == "set" {
        let Value::MutableBytes(bytes) = receiver else {
            return Err(Error::new("cannot mutate an immutable byte string"));
        };
        let index = args[0].index()?;
        let value = byte(&args[1])?;
        let mut bytes = bytes.borrow_mut();
        let slot = bytes
            .get_mut(index)
            .ok_or_else(|| Error::new("byte string index out of range"))?;
        *slot = value;
        return Ok(Value::Void);
    }
    if name == "snapshot" && matches!(receiver, Value::Bytes(_)) {
        return Ok(receiver.clone());
    }
    if name == "to_sequence" {
        return Ok(match receiver {
            Value::Bytes(bytes) => range::bytes_sequence(bytes.clone()),
            Value::MutableBytes(bytes) => range::mutable_bytes_sequence(bytes.clone()),
            _ => unreachable!(),
        });
    }
    let source = receiver.as_bytes().unwrap();
    if name == "to_list" {
        return Ok(Value::list(
            source
                .iter()
                .map(|b| Value::Number(Number::integer(usize::from(*b))))
                .collect(),
        ));
    }
    let mut bytes = storage(source.len())?;
    bytes.extend_from_slice(&source);
    Ok(if name == "copy" {
        Value::mutable_bytes(bytes)
    } else {
        Value::bytes(bytes)
    })
}
