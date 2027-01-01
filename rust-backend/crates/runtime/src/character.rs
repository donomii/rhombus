//! Character operations use Unicode scalar values, not bytes or graphemes.
use crate::{arity, number::Number, Error, Result, Value};

pub(crate) fn native(name: &str, args: &[Value]) -> Result<Value> {
    arity(args, 1)?;
    call(&args[0], &name[5..], &[])
}

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let supported = match name {
        "to_int" | "is_alphabetic" | "is_lowercase" | "is_uppercase" | "is_numeric"
        | "is_whitespace" | "is_blank" | "is_iso_control" => true,
        // String.utf8_length retains its existing dispatch and diagnostics.
        "utf8_length" => matches!(receiver, Value::Char(_)),
        _ => false,
    };
    supported.then(|| call(receiver, name, args))
}

fn call(receiver: &Value, name: &str, args: &[Value]) -> Result<Value> {
    arity(args, 0)?;
    let Value::Char(c) = receiver else {
        return Err(Error::new(format!("{name} expected a character")));
    };
    Ok(match name {
        "to_int" => Value::Number(Number::integer(*c as usize)),
        "utf8_length" => Value::Number(Number::integer(c.len_utf8())),
        "is_alphabetic" => Value::Bool(c.is_alphabetic()),
        "is_lowercase" => Value::Bool(c.is_lowercase()),
        "is_uppercase" => Value::Bool(c.is_uppercase()),
        "is_numeric" => Value::Bool(c.is_numeric()),
        "is_whitespace" => Value::Bool(c.is_whitespace()),
        // ISO controls are exactly C0 and C1, independent of Unicode version.
        "is_iso_control" => Value::Bool(matches!(*c as u32, 0..=0x1f | 0x7f..=0x9f)),
        // Horizontal whitespace is Tab or general category Zs. In particular,
        // line separators, NEL, vertical tab and form feed are not blanks.
        "is_blank" => Value::Bool(matches!(
            c,
            '\t' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
        )),
        _ => unreachable!(),
    })
}
