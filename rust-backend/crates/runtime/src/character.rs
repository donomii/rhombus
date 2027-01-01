//! Character operations use Unicode scalar values, not bytes or graphemes.
use crate::{arity, number::Number, Error, Result, Value};
use unicode_general_category::{get_general_category, GeneralCategory};

pub(crate) fn native(name: &str, args: &[Value]) -> Result<Value> {
    arity(args, 1)?;
    call(&args[0], &name[5..], &[])
}

pub(crate) fn method(receiver: &Value, name: &str, args: &[Value]) -> Option<Result<Value>> {
    let supported = match name {
        "to_int"
        | "is_alphabetic"
        | "is_lowercase"
        | "is_uppercase"
        | "is_numeric"
        | "is_whitespace"
        | "is_blank"
        | "is_iso_control"
        | "is_titlecase"
        | "is_symbolic"
        | "is_punctuation"
        | "is_graphic"
        | "general_category"
        | "is_extended_pictographic"
        | "grapheme_break_property"
        | "titlecase" => true,
        // Shared String names retain their existing dispatch and diagnostics.
        "utf8_length" | "upcase" | "downcase" | "foldcase" => matches!(receiver, Value::Char(_)),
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
        "is_extended_pictographic" => Value::Bool(is_extended_pictographic(*c)),
        "grapheme_break_property" => Value::symbol(grapheme_break_property(*c)),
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
        "is_alphabetic" => Value::Bool(letter_properties(*c) & 1 != 0),
        "is_lowercase" => Value::Bool(letter_properties(*c) & 2 != 0),
        "is_uppercase" => Value::Bool(letter_properties(*c) & 4 != 0),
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

fn is_extended_pictographic(c: char) -> bool {
    let code = c as u32;
    let ranges = crate::grapheme_data::EXTENDED_PICTOGRAPHIC_RANGES;
    let index = ranges.partition_point(|(first, _)| *first <= code);
    index > 0 && code <= ranges[index - 1].1
}

fn grapheme_break_property(c: char) -> &'static str {
    let code = c as u32;
    // Unicode's Hangul syllables have LV at every 28th scalar and LVT
    // otherwise. The maintenance generator checks this against every source
    // LV/LVT record before omitting those ranges from the generated table.
    if (0xac00..=0xd7a3).contains(&code) {
        return if (code - 0xac00) % 28 == 0 {
            "LV"
        } else {
            "LVT"
        };
    }
    let ranges = crate::grapheme_data::GRAPHEME_BREAK_RANGES;
    let index = ranges.partition_point(|(first, _, _)| *first <= code);
    if index > 0 && code <= ranges[index - 1].1 {
        ranges[index - 1].2
    } else {
        "Other"
    }
}

#[cfg(test)]
mod grapheme_tests {
    use super::*;

    #[test]
    fn unicode_grapheme_properties_cover_every_value_and_hangul_boundary() {
        for (c, expected) in [
            ('a', "Other"),
            ('\r', "CR"),
            ('\n', "LF"),
            ('\0', "Control"),
            ('\u{0301}', "Extend"),
            ('\u{200d}', "ZWJ"),
            ('\u{1f1ef}', "Regional_Indicator"),
            ('\u{0600}', "Prepend"),
            ('\u{0903}', "SpacingMark"),
            ('\u{1100}', "L"),
            ('\u{1161}', "V"),
            ('\u{11a8}', "T"),
            ('\u{ac00}', "LV"),
            ('\u{ac01}', "LVT"),
            ('\u{ac1b}', "LVT"),
            ('\u{ac1c}', "LV"),
            ('\u{d788}', "LV"),
            ('\u{d7a3}', "LVT"),
            ('\u{abff}', "Other"),
            ('\u{d7a4}', "Other"),
            ('\u{113b8}', "Extend"),
        ] {
            assert_eq!(grapheme_break_property(c), expected, "U+{:04X}", c as u32);
            assert!(native("Char.grapheme_break_property", &[Value::Char(c)])
                .unwrap()
                .equals(&Value::symbol(expected)));
            assert!(method(&Value::Char(c), "grapheme_break_property", &[])
                .unwrap()
                .unwrap()
                .equals(&Value::symbol(expected)));
        }
        for c in ['©', '🙂', '\u{1fc00}'] {
            assert!(is_extended_pictographic(c));
        }
        for c in ['a', '1', '\u{1f1ef}', '\u{1f3fb}', '\u{200d}', '\u{10ffff}'] {
            assert!(!is_extended_pictographic(c));
        }
    }

    #[test]
    fn grapheme_tables_are_sorted_scalar_ranges_and_account_for_all_unicode_16_results() {
        let ranges = crate::grapheme_data::GRAPHEME_BREAK_RANGES;
        for &(first, last, _) in ranges {
            assert!(first <= last && last <= 0x10ffff);
            assert!(last < 0xd800 || first > 0xdfff);
            assert!(last < 0xac00 || first > 0xd7a3);
        }
        assert!(ranges.windows(2).all(|w| w[0].1 < w[1].0));
        let ranges = crate::grapheme_data::EXTENDED_PICTOGRAPHIC_RANGES;
        assert!(ranges
            .iter()
            .all(|&(a, b)| a <= b && b <= 0x10ffff && (b < 0xd800 || a > 0xdfff)));
        assert!(ranges.windows(2).all(|w| w[0].1 + 1 < w[1].0));
        let mut non_other = 0;
        let mut pictographic = 0;
        for code in 0..=0x10ffff {
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            non_other += usize::from(grapheme_break_property(c) != "Other");
            pictographic += usize::from(is_extended_pictographic(c));
        }
        assert_eq!(non_other, 18060);
        assert_eq!(pictographic, 3537);
    }

    #[test]
    fn grapheme_property_functions_keep_strict_character_and_callback_contracts() {
        use crate::{Runtime, Site};
        let site = Site {
            file: "properties",
            line: 1,
            column: 1,
        };
        let mut sink = std::io::sink();
        let mut rt = Runtime::new(&mut sink);
        for name in [
            "Char.grapheme_break_property",
            "Char.is_extended_pictographic",
        ] {
            assert!(rt.call(Value::Builtin(name), vec![], site).is_err());
            for value in [
                Value::string("🙂"),
                Value::symbol("Other"),
                Value::Bool(true),
            ] {
                assert!(rt.call(Value::Builtin(name), vec![value], site).is_err());
            }
            assert!(rt
                .call(
                    Value::Builtin("Function.map"),
                    vec![
                        Value::Builtin(name),
                        Value::list(vec![]),
                        Value::list(vec![])
                    ],
                    site
                )
                .is_err());
            assert!(method(&Value::Char('a'), &name[5..], &[Value::Char('a')])
                .unwrap()
                .is_err());
        }
    }
}

fn letter_properties(c: char) -> u8 {
    let code = c as u32;
    let ranges = crate::letter_data::LETTER_PROPERTY_RANGES;
    let index = ranges.partition_point(|(first, _, _)| *first <= code);
    if index > 0 && code <= ranges[index - 1].1 {
        ranges[index - 1].2
    } else {
        0
    }
}

#[cfg(test)]
mod letter_tests {
    use super::*;

    #[test]
    fn letter_properties_preserve_derived_flags_including_nonletters_and_unicode_16_assignments() {
        for (c, expected) in [
            ('A', 5),
            ('a', 3),
            ('ª', 3),
            ('Ⅷ', 5),
            ('\u{0345}', 3),
            ('\u{05b0}', 1),
            ('中', 1),
            ('ǅ', 1),
            ('\u{1c89}', 5),
            ('\u{1c8a}', 3),
            ('\u{16ea0}', 0),
            ('\u{16ebb}', 0),
            ('\0', 0),
            ('0', 0),
            ('🙂', 0),
            ('\u{10ffff}', 0),
        ] {
            assert_eq!(letter_properties(c), expected, "U+{:04X}", c as u32);
            for (index, name) in ["is_alphabetic", "is_lowercase", "is_uppercase"]
                .into_iter()
                .enumerate()
            {
                let receiver = Value::Char(c);
                assert!(method(&receiver, name, &[])
                    .unwrap()
                    .unwrap()
                    .equals(&Value::Bool(expected & (1 << index) != 0)));
            }
        }
    }

    #[test]
    fn letter_property_table_is_sorted_disjoint_scalar_only_and_matches_unicode_16_totals() {
        let ranges = crate::letter_data::LETTER_PROPERTY_RANGES;
        let mut counts = [0; 3];
        for &(first, last, flags) in ranges {
            assert!(first <= last && last <= 0x10ffff && (last < 0xd800 || first > 0xdfff));
            assert!((1..=7).contains(&flags));
            for (index, count) in counts.iter_mut().enumerate() {
                if flags & (1 << index) != 0 {
                    *count += last - first + 1;
                }
            }
            assert_eq!(letter_properties(char::from_u32(first).unwrap()), flags);
            assert_eq!(letter_properties(char::from_u32(last).unwrap()), flags);
        }
        assert!(ranges
            .windows(2)
            .all(|w| w[0].1 < w[1].0 && !(w[0].1 + 1 == w[1].0 && w[0].2 == w[1].2)));
        assert_eq!(counts, [142759, 2569, 1978]);
    }
}
