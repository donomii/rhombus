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
        "is_numeric" => Value::Bool(is_numeric(*c)),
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

// Numeric_Type includes Han numeric ideographs, unlike Rust char::is_numeric
// (general categories N only). Pin the property to the same Unicode version as
// the category and scalar case tables, independently of the Rust toolchain.
fn is_numeric(c: char) -> bool {
    let code = c as u32;
    let ranges = crate::numeric_data::NUMERIC_RANGES;
    let index = ranges.partition_point(|(first, _)| *first <= code);
    index > 0 && code <= ranges[index - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_table_is_sorted_disjoint_scalar_only_and_complete_in_count() {
        let ranges = crate::numeric_data::NUMERIC_RANGES;
        let mut previous = None;
        let mut count = 0;
        for &(first, last) in ranges {
            assert!(first <= last && last <= 0x10ffff);
            assert!(last < 0xd800 || first > 0xdfff);
            if let Some(previous) = previous {
                assert!(previous + 1 < first, "ranges must be maximally merged");
            }
            assert!(is_numeric(char::from_u32(first).unwrap()));
            assert!(is_numeric(char::from_u32(last).unwrap()));
            if let Some(c) = first.checked_sub(1).and_then(char::from_u32) {
                assert!(!is_numeric(c));
            }
            if let Some(c) = char::from_u32(last + 1) {
                assert!(!is_numeric(c));
            }
            count += last - first + 1;
            previous = Some(last);
        }
        assert_eq!(count, 2002);
    }

    #[test]
    fn numeric_type_includes_han_and_unicode_16_digits_without_widening_other_types() {
        for c in [
            '0',
            '٩',
            '²',
            '½',
            'Ⅻ',
            '一',
            '億',
            '\u{20001}',
            '\u{116d0}',
            '\u{1ccf0}',
        ] {
            let Value::Bool(numeric) = native("Char.is_numeric", &[Value::Char(c)]).unwrap() else {
                panic!("numeric classification must return Boolean");
            };
            assert!(numeric, "U+{:04X}", c as u32);
            assert!(matches!(
                method(&Value::Char(c), "is_numeric", &[]),
                Some(Ok(Value::Bool(true)))
            ));
        }
        for c in ['\0', 'a', '。', '🙂', '\u{0301}', '\u{10ffff}'] {
            assert!(!is_numeric(c), "U+{:04X}", c as u32);
        }
        assert!(native("Char.is_numeric", &[Value::string("一")]).is_err());
        assert!(native("Char.is_numeric", &[]).is_err());
        assert!(
            method(&Value::Char('一'), "is_numeric", &[Value::Char('一')])
                .unwrap()
                .is_err()
        );
    }
}
