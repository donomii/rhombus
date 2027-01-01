//! Character operations use Unicode scalar values, not bytes or graphemes.
use crate::{arity, number::Number, Error, Result, Value};
use unicode_general_category::{get_general_category, GeneralCategory};

pub(crate) fn native(name: &str, args: &[Value]) -> Result<Value> {
    arity(args, 1)?;
    call(&args[0], &name[5..], &[])
}

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let supported = match name {
        "to_int" | "is_alphabetic" | "is_lowercase" | "is_uppercase" | "is_numeric"
        | "is_whitespace" | "is_blank" | "is_iso_control" | "is_titlecase" | "is_symbolic"
        | "is_punctuation" | "is_graphic" | "general_category" | "foldcase" | "titlecase" => true,
        // Shared String names retain their existing dispatch and diagnostics.
        "utf8_length" | "upcase" | "downcase" => matches!(receiver, Value::Char(_)),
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
        "upcase" | "downcase" | "titlecase" => {
            // unicode-case-mapping 1.0.0 supplies Unicode 16 full mappings.
            // For this pinned data, simple titlecase is a one-scalar title
            // mapping (otherwise identity); simple lowercase is the first
            // lowercase scalar (notably dotted I -> i). When full uppercase
            // expands, a one-scalar title mapping recovers the simple Greek
            // uppercase form; other expansions leave the character unchanged.
            // The optional UnicodeData oracle verifies every scalar exactly.
            let mapped = match name {
                "downcase" => unicode_case_mapping::to_lowercase(*c)[0],
                "titlecase" => single_mapping(unicode_case_mapping::to_titlecase(*c)),
                _ => {
                    let upper = unicode_case_mapping::to_uppercase(*c);
                    if upper[1] == 0 {
                        upper[0]
                    } else {
                        single_mapping(unicode_case_mapping::to_titlecase(*c))
                    }
                }
            };
            Value::Char(if mapped == 0 {
                *c
            } else {
                char::from_u32(mapped)
                    .ok_or_else(|| Error::new("invalid Unicode simple case table result"))?
            })
        }
        "foldcase" => {
            let folded = if let Some(mapped) = unicode_case_mapping::case_folded(*c) {
                char::from_u32(mapped.get())
                    .ok_or_else(|| Error::new("invalid Unicode simple case-fold table result"))?
            } else {
                *c
            };
            Value::Char(folded)
        }
        "to_int" => Value::Number(Number::integer(*c as usize)),
        "utf8_length" => Value::Number(Number::integer(c.len_utf8())),
        "general_category" => {
            Value::symbol(&get_general_category(*c).abbreviation().to_ascii_lowercase())
        }
        "is_titlecase" => Value::Bool(get_general_category(*c) == GeneralCategory::TitlecaseLetter),
        "is_symbolic" => Value::Bool(matches!(
            get_general_category(*c),
            GeneralCategory::MathSymbol
                | GeneralCategory::CurrencySymbol
                | GeneralCategory::ModifierSymbol
                | GeneralCategory::OtherSymbol
        )),
        "is_punctuation" => Value::Bool(matches!(
            get_general_category(*c),
            GeneralCategory::ConnectorPunctuation
                | GeneralCategory::DashPunctuation
                | GeneralCategory::OpenPunctuation
                | GeneralCategory::ClosePunctuation
                | GeneralCategory::InitialPunctuation
                | GeneralCategory::FinalPunctuation
                | GeneralCategory::OtherPunctuation
        )),
        // The documented graphic union is precisely categories L, M, N, P, S.
        // In particular, combining marks are graphic; separators and format
        // characters (including ZWJ), private-use and unassigned values are not.
        "is_graphic" => Value::Bool(matches!(
            get_general_category(*c).abbreviation().as_bytes()[0],
            b'L' | b'M' | b'N' | b'P' | b'S'
        )),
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

// Zero means identity in the pinned crate's case mapping arrays.
fn single_mapping(mapping: [u32; 3]) -> u32 {
    if mapping[1] == 0 {
        mapping[0]
    } else {
        0
    }
}
