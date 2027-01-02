//! Explicit byte decoding uses byte bounds, independent of string scalar indices.
use crate::{arity_range, string, Error, Result, Value};

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let Value::Bytes(bytes) = receiver else {
        return None;
    };
    if !matches!(name, "utf8_string" | "latin1_string") {
        return None;
    }
    Some((|| {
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
