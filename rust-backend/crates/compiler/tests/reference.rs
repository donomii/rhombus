//! Optional development oracle, never a compiler/runtime dependency.
use rhombus_rust_compiler::{build, compile_file};
use std::{path::Path, process::Command};

#[test]
#[ignore = "set RHOMBUS_REFERENCE_RACKET to a Racket with the public Rhombus packages installed"]
fn native_output_matches_the_public_reference() {
    let racket =
        std::env::var_os("RHOMBUS_REFERENCE_RACKET").expect("RHOMBUS_REFERENCE_RACKET is required");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let temp = build::Temp::new().unwrap();
    for name in [
        "core",
        "factorial",
        "expressions",
        "modules/main",
        "tailcalls",
        "defaults",
        "conditionals",
        "rest",
        "lists",
        "linking",
        "strings",
        "let",
        "list-splices",
        "binding-patterns",
        "parameter-patterns",
        "match",
        "for",
        "ranges",
        "reducers",
        "for-guards",
        "range-lists",
        "range-sequences",
        "range-slices",
        "characters",
        "string-sequences",
        "numeric-reducers",
        "list-callbacks",
        "call-splices",
        "native-functions",
        "function-iteration",
        "list-sort",
        "while",
        "numeric-rounding",
        "compose",
        "string-ordering",
        "numeric-extrema",
        "special-reals",
        "unbounded-ranges",
        "range-inspection",
        "list-membership",
        "string-constructors",
        "membership-operators",
        "range-precedence",
        "numeric-conversions",
        "string-composition",
        "string-keyword-options",
        "symbols-keywords",
        "symbol-kinds",
        "generated-symbols",
        "type-predicates",
        "checked-expressions",
        "string-segmentation",
        "string-trim-options",
        "string-split-options",
        "rational-components",
        "string-escapes",
        "rational-divisors",
        "result-annotations",
        "character-properties",
        "character-categories",
        "character-foldcase",
        "character-case",
        "character-grapheme-properties",
        "character-numeric/reference",
        // The full controls fixture follows the documented C0/C1 definition;
        // the current public implementation mistakenly calls char-blank?.
        "character-controls/reference",
        "matches",
        "string-functions",
        "expt",
        "string-case",
        "string-foldcase",
        "range-relations",
        "expt-identities",
        "range-span",
        "range-intersection",
        "range-constructors",
        "numeric-comparisons",
        "numeric-operators",
        "list-properties",
        "nonempty-list",
        "function-utilities",
        "bit-inspection",
        "bitwise-operators",
        "bitwise-shifts",
        "parameter-annotations",
        "binding-annotations",
        "string-normalization",
        "graphemes",
        "square-root",
        "trigonometry",
        "inverse-trigonometry",
        "exponential-constant",
        "logarithms",
        "real-components",
        "type-checks",
        "signed-annotations",
        "result-tailcalls",
        "list-sequences",
        "sequence-annotations",
        "integer-strings",
        "keyword-radix",
        "mutable-boxes",
        "box-snapshots",
        "box-namespace",
        "list-accessors",
        "list-namespace",
        "list-namespace-callbacks",
        "list-builders",
        "list-cons-patterns",
        "box-patterns",
        "nested-pattern-annotations",
        "range-patterns",
        "range-operator-patterns",
        "string-snapshots",
        "text-contracts",
        "bracket-annotations",
        "negated-annotations",
        "binary-annotations",
        "box-current-annotations",
        "real-bound-annotations",
        "numeric-interval-annotations",
        "integer-range-annotations",
        "byte-literals",
        "immutable-bytes",
        "bytes-conversions",
        "bytes-text-decoding",
        "bytes-utf8-inspection",
        "mutable-bytes",
    ] {
        let source = root.join(format!("{name}.rhm"));
        let binary = temp.0.join(format!(
            "{}{}",
            name.replace('/', "-"),
            std::env::consts::EXE_SUFFIX
        ));
        build::build(&compile_file(&source).unwrap(), &binary, true).unwrap();
        let native = Command::new(binary).output().unwrap();
        let reference = Command::new(&racket).arg(&source).output().unwrap();
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(
            reference.status.success(),
            "{}",
            String::from_utf8_lossy(&reference.stderr)
        );
        assert_eq!(native.stdout, reference.stdout, "{name}");
        assert_eq!(native.stderr, reference.stderr, "{name}");
    }
}

#[test]
#[ignore = "set RHOMBUS_UNICODE_DATA to public Unicode 16.0.0 UnicodeData.txt"]
fn exported_simple_character_case_matches_public_unicode_data() {
    use std::{collections::BTreeMap, fs};
    let path = std::env::var_os("RHOMBUS_UNICODE_DATA").expect("RHOMBUS_UNICODE_DATA is required");
    let data = fs::read_to_string(path).unwrap();
    let mut expected = BTreeMap::new();
    for line in data.lines().filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split(';').collect();
        assert_eq!(fields.len(), 15);
        let code = u32::from_str_radix(fields[0], 16).unwrap();
        if char::from_u32(code).is_none() {
            continue;
        }
        let mapping = |index: usize, fallback| {
            if fields[index].is_empty() {
                fallback
            } else {
                u32::from_str_radix(fields[index], 16).unwrap()
            }
        };
        let upper = mapping(12, code);
        let lower = mapping(13, code);
        let title = mapping(14, upper);
        if [upper, lower, title] != [code; 3] {
            assert!(expected.insert(code, [upper, lower, title]).is_none());
        }
    }
    assert!(expected.len() > 1000, "incomplete UnicodeData input");
    // A standalone native Rust harness avoids allocating language environments
    // for every scalar. The shared .rhm fixture separately verifies lowering.
    let rust = r#"
use rhombus_rust_runtime::{Runtime, Site, Value};
fn main() {
    let mut output = std::io::sink();
    let mut rt = Runtime::new(&mut output);
    let site = Site { file: "UnicodeData", line: 1, column: 1 };
    for code in 0..=0x10ffff {
        let Some(c) = char::from_u32(code) else { continue; };
        let mapped = ["Char.upcase", "Char.downcase", "Char.titlecase"].map(|name| {
            let Value::Char(c) = rt.call(Value::Builtin(name), vec![Value::Char(c)], site).unwrap() else {
                panic!("case result must be a character");
            };
            c as u32
        });
        if mapped != [code; 3] {
            println!("{} {} {} {}", code, mapped[0], mapped[1], mapped[2]);
        }
    }
}
"#;
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("unicode-data{}", std::env::consts::EXE_SUFFIX));
    build::build(rust, &binary, true).unwrap();
    let output = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let mut actual = BTreeMap::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|field| field.parse().unwrap())
            .collect();
        assert_eq!(row.len(), 4);
        assert!(actual.insert(row[0], [row[1], row[2], row[3]]).is_none());
    }
    assert_eq!(actual.len(), expected.len(), "changed-scalar counts differ");
    for (code, mapping) in expected {
        assert_eq!(
            actual.get(&code),
            Some(&mapping),
            "U+{code:04X} simple mappings"
        );
    }
}

#[test]
#[ignore = "set RHOMBUS_NUMERIC_DATA to public Unicode 16.0.0 DerivedNumericType.txt"]
fn exported_numeric_characters_match_public_unicode_property_data() {
    use std::{collections::BTreeSet, fs};
    let path = std::env::var_os("RHOMBUS_NUMERIC_DATA").expect("RHOMBUS_NUMERIC_DATA is required");
    let data = fs::read_to_string(path).unwrap();
    assert!(data.starts_with("# DerivedNumericType-16.0.0.txt\n"));
    let mut expected = BTreeSet::new();
    for line in data.lines() {
        let record = line.split('#').next().unwrap().trim();
        if record.is_empty() {
            continue;
        }
        let fields: Vec<_> = record.split(';').map(str::trim).collect();
        assert_eq!(fields.len(), 2);
        assert!(["Decimal", "Digit", "Numeric"].contains(&fields[1]));
        let bounds: Vec<_> = fields[0]
            .split("..")
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        let last = *bounds.last().unwrap();
        for code in bounds[0]..=last {
            assert!(char::from_u32(code).is_some());
            assert!(expected.insert(code));
        }
    }
    assert_eq!(expected.len(), 2002, "incomplete Unicode 16 input");
    // Exercise the actual exported runtime for every Unicode scalar. Printing
    // every true result and comparing exact sets also checks every false result.
    let rust = r#"
use rhombus_rust_runtime::{Runtime, Site, Value};
fn main() {
    let mut sink = std::io::sink();
    let mut rt = Runtime::new(&mut sink);
    let site = Site { file: "DerivedNumericType", line: 1, column: 1 };
    for code in 0..=0x10ffff {
        let Some(c) = char::from_u32(code) else { continue; };
        let Value::Bool(numeric) = rt.call(Value::Builtin("Char.is_numeric"), vec![Value::Char(c)], site).unwrap() else {
            panic!("numeric classification must return Boolean");
        };
        if numeric { println!("{code}"); }
    }
}
"#;
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("numeric-data{}", std::env::consts::EXE_SUFFIX));
    build::build(rust, &binary, true).unwrap();
    let output = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let actual: BTreeSet<u32> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(actual, expected);
}

#[test]
#[ignore = "set RHOMBUS_GRAPHEME_DATA and RHOMBUS_EMOJI_DATA to public Unicode 16 files"]
fn exported_character_grapheme_properties_match_public_unicode_data() {
    use std::{collections::BTreeMap, fs};
    let gcb = fs::read_to_string(
        std::env::var_os("RHOMBUS_GRAPHEME_DATA").expect("RHOMBUS_GRAPHEME_DATA is required"),
    )
    .unwrap();
    let emoji = fs::read_to_string(
        std::env::var_os("RHOMBUS_EMOJI_DATA").expect("RHOMBUS_EMOJI_DATA is required"),
    )
    .unwrap();
    assert!(gcb.starts_with("# GraphemeBreakProperty-16.0.0.txt\n"));
    assert!(emoji.contains("# Used with Emoji Version 16.0 and subsequent minor revisions"));
    let mut expected = BTreeMap::<u32, (String, bool)>::new();
    let mut counts = [0; 2];
    for (index, data) in [&gcb, &emoji].into_iter().enumerate() {
        for line in data.lines() {
            let record = line.split('#').next().unwrap().trim();
            if record.is_empty() {
                continue;
            }
            let (codes, property) = record.split_once(';').unwrap();
            let property = property.trim();
            if index == 1 && property != "Extended_Pictographic" {
                continue;
            }
            let bounds: Vec<_> = codes
                .trim()
                .split("..")
                .map(|s| u32::from_str_radix(s, 16).unwrap())
                .collect();
            for code in bounds[0]..=*bounds.last().unwrap() {
                assert!(char::from_u32(code).is_some());
                let row = expected
                    .entry(code)
                    .or_insert_with(|| ("Other".to_owned(), false));
                if index == 0 {
                    assert_eq!(row.0, "Other", "overlapping grapheme records");
                    row.0 = property.to_owned();
                } else {
                    assert!(!row.1, "overlapping pictographic records");
                    row.1 = true;
                }
                counts[index] += 1;
            }
        }
    }
    assert_eq!(counts, [18060, 3537], "incomplete Unicode 16 input");
    let rust = r#"
use rhombus_rust_runtime::{Runtime, Site, Value};
fn main() {
    let mut sink = std::io::sink();
    let mut rt = Runtime::new(&mut sink);
    let site = Site { file: "Unicode grapheme properties", line: 1, column: 1 };
    for code in 0..=0x10ffff {
        let Some(c) = char::from_u32(code) else { continue; };
        let Value::Symbol(property) = rt.call(Value::Builtin("Char.grapheme_break_property"), vec![Value::Char(c)], site).unwrap() else {
            panic!("grapheme break property must be a Symbol");
        };
        let Value::Bool(pictographic) = rt.call(Value::Builtin("Char.is_extended_pictographic"), vec![Value::Char(c)], site).unwrap() else {
            panic!("pictographic property must be Boolean");
        };
        if property.as_ref() != "Other" || pictographic {
            println!("{code} {property} {pictographic}");
        }
    }
}
"#;
    let temp = build::Temp::new().unwrap();
    let binary = temp.0.join(format!(
        "grapheme-properties{}",
        std::env::consts::EXE_SUFFIX
    ));
    build::build(rust, &binary, true).unwrap();
    let output = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let mut actual = BTreeMap::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        assert_eq!(fields.len(), 3);
        assert!(actual
            .insert(
                fields[0].parse::<u32>().unwrap(),
                (fields[1].to_owned(), fields[2].parse::<bool>().unwrap())
            )
            .is_none());
    }
    assert_eq!(
        actual.len(),
        expected.len(),
        "non-default scalar counts differ"
    );
    for (code, row) in expected {
        assert_eq!(actual.get(&code), Some(&row), "U+{code:04X} properties");
    }
}

#[test]
#[ignore = "set RHOMBUS_CASE_FOLDING_DATA to public Unicode 16 CaseFolding.txt"]
fn exported_full_string_foldcase_matches_public_unicode_data() {
    use std::{collections::BTreeMap, fs};
    let data = fs::read_to_string(
        std::env::var_os("RHOMBUS_CASE_FOLDING_DATA")
            .expect("RHOMBUS_CASE_FOLDING_DATA is required"),
    )
    .unwrap();
    assert!(data.starts_with("# CaseFolding-16.0.0.txt\n"));
    let mut expected = BTreeMap::new();
    for line in data.lines() {
        let record = line.split('#').next().unwrap().trim();
        if record.is_empty() {
            continue;
        }
        let fields: Vec<_> = record.split(';').map(str::trim).collect();
        assert_eq!(fields.len(), 4);
        if !["C", "F"].contains(&fields[1]) {
            continue;
        }
        let code = u32::from_str_radix(fields[0], 16).unwrap();
        let mapped: Vec<u32> = fields[2]
            .split_whitespace()
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        assert!(char::from_u32(code).is_some());
        assert!(mapped.iter().all(|&code| char::from_u32(code).is_some()));
        assert!(expected.insert(code, mapped).is_none());
    }
    assert_eq!(expected.len(), 1557, "incomplete Unicode 16 input");
    let rust = r#"
use rhombus_rust_runtime::{Runtime, Site, Value};
fn main() {
    let mut sink = std::io::sink();
    let mut rt = Runtime::new(&mut sink);
    let site = Site { file: "CaseFolding", line: 1, column: 1 };
    for code in 0..=0x10ffff {
        let Some(c) = char::from_u32(code) else { continue; };
        let original = c.to_string();
        let Value::String(folded) = rt.call(Value::Builtin("String.foldcase"), vec![Value::string(&original)], site).unwrap() else {
            panic!("full string foldcase must return String");
        };
        if folded.as_ref() != original {
            print!("{code}");
            for c in folded.chars() { print!(" {}", c as u32); }
            println!();
        }
    }
}
"#;
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("full-foldcase{}", std::env::consts::EXE_SUFFIX));
    build::build(rust, &binary, true).unwrap();
    let output = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let mut actual = BTreeMap::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let fields: Vec<u32> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        assert!(fields.len() >= 2);
        assert!(actual.insert(fields[0], fields[1..].to_vec()).is_none());
    }
    assert_eq!(actual.len(), expected.len(), "changed scalar counts differ");
    for (code, mapping) in expected {
        assert_eq!(actual.get(&code), Some(&mapping), "U+{code:04X} full fold");
    }
}

#[test]
#[ignore = "set RHOMBUS_DERIVED_CORE_DATA to public Unicode 16 DerivedCoreProperties.txt"]
fn exported_character_letter_properties_match_public_unicode_data() {
    use std::fs;
    let data = fs::read_to_string(
        std::env::var_os("RHOMBUS_DERIVED_CORE_DATA")
            .expect("RHOMBUS_DERIVED_CORE_DATA is required"),
    )
    .unwrap();
    assert!(data.starts_with("# DerivedCoreProperties-16.0.0.txt\n"));
    let mut expected = vec![0u8; 0x110000];
    let mut counts = [0; 3];
    for line in data.lines() {
        let record = line.split('#').next().unwrap().trim();
        if record.is_empty() {
            continue;
        }
        let fields: Vec<_> = record.split(';').map(str::trim).collect();
        let index = match fields[1] {
            "Alphabetic" => 0,
            "Lowercase" => 1,
            "Uppercase" => 2,
            _ => continue,
        };
        assert_eq!(fields.len(), 2);
        let bounds: Vec<u32> = fields[0]
            .split("..")
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        for code in bounds[0]..=*bounds.last().unwrap() {
            assert!(char::from_u32(code).is_some());
            assert_eq!(
                expected[code as usize] & (1 << index),
                0,
                "overlapping source records"
            );
            expected[code as usize] |= 1 << index;
            counts[index] += 1;
        }
    }
    assert_eq!(counts, [142759, 2569, 1978], "incomplete Unicode 16 input");
    // Return one byte per code point, with zero slots for unrepresentable
    // surrogates. Every valid scalar is tested through all three Builtins.
    let rust = r#"
use rhombus_rust_runtime::{Runtime, Site, Value};
use std::io::Write;
fn main() {
    let mut sink = std::io::sink();
    let mut rt = Runtime::new(&mut sink);
    let site = Site { file: "DerivedCoreProperties", line: 1, column: 1 };
    let mut results = vec![0u8; 0x110000];
    for code in 0..=0x10ffff {
        let Some(c) = char::from_u32(code) else { continue; };
        for (index, name) in ["Char.is_alphabetic", "Char.is_lowercase", "Char.is_uppercase"].into_iter().enumerate() {
            let Value::Bool(result) = rt.call(Value::Builtin(name), vec![Value::Char(c)], site).unwrap() else {
                panic!("letter classification must return Boolean");
            };
            if result { results[code as usize] |= 1 << index; }
        }
    }
    std::io::stdout().lock().write_all(&results).unwrap();
}
"#;
    let temp = build::Temp::new().unwrap();
    let binary = temp
        .0
        .join(format!("letter-properties{}", std::env::consts::EXE_SUFFIX));
    build::build(rust, &binary, true).unwrap();
    let output = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout.len(), expected.len());
    for (code, (actual, expected)) in output.stdout.iter().zip(&expected).enumerate() {
        assert_eq!(actual, expected, "U+{code:04X} letter property flags");
    }
}
