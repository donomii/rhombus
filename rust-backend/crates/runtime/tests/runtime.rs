use rhombus_rust_runtime::*;

const SITE: Site = Site {
    file: "unit.rhm",
    line: 3,
    column: 7,
};
fn n(s: &str) -> Value {
    Value::number(s).unwrap()
}
fn op(op: &str, a: &str, b: &str) -> Value {
    binary(op, n(a), n(b), SITE).unwrap()
}

#[test]
fn exact_integers_and_rationals_do_not_overflow_or_round() {
    assert_eq!(op("+", "1/3", "1/6").to_string(), "1/2");
    assert_eq!(
        op(
            "*",
            "1000000000000000000000000000000",
            "1000000000000000000000000000000"
        )
        .to_string(),
        format!("1{}", "0".repeat(60))
    );
    assert_eq!(
        op("**", "2", "100").to_string(),
        "1267650600228229401496703205376"
    );
    assert_eq!(op("**", "2", "-3").to_string(), "1/8");
    assert_eq!(n("-0xff").to_string(), "-255");
}

#[test]
fn remainder_and_modulo_have_distinct_signs() {
    assert_eq!(op("rem", "-5", "2").to_string(), "-1");
    assert_eq!(op("mod", "-5", "2").to_string(), "1");
    assert_eq!(op("mod", "5", "-2").to_string(), "-1");
    assert_eq!(op("div", "-5", "2").to_string(), "-2");
    assert_eq!(op("div", "5.0", "2").to_string(), "2.0");
}

#[test]
fn equality_preserves_exactness_and_float_comparison_preserves_precision() {
    assert!(!n("1").equals(&n("1.0")));
    assert!(!n("0.0").equals(&n("-0.0")));
    assert_eq!(
        op(">", "9007199254740993", "9007199254740992.0").to_string(),
        "#true"
    );
}

#[test]
fn numeric_errors_are_reported_with_source_locations() {
    for (op, a, b) in [
        ("/", "1", "0"),
        ("div", "1", "0"),
        ("**", "0", "-1"),
        ("div", "1/2", "3"),
        ("**", "2", "1000001"),
    ] {
        let error = binary(op, n(a), n(b), SITE).err().unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
    assert!(Value::number("1/0").is_err());
}

#[test]
fn environments_preserve_lexical_scope_and_initialization() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let root = rt.scope(None);
    rt.declare(root, "x", true);
    assert!(rt
        .get(root, "x", SITE)
        .err()
        .unwrap()
        .message
        .contains("before initialization"));
    rt.initialize(root, "x", n("1"));
    let child = rt.scope(Some(root));
    rt.assign(child, "x", n("2"), SITE).unwrap();
    assert_eq!(rt.get(root, "x", SITE).unwrap().to_string(), "2");
    rt.bind(child, "x", n("3"));
    assert!(rt.assign(child, "x", n("4"), SITE).is_err());
    assert_eq!(rt.get(child, "x", SITE).unwrap().to_string(), "3");
}

#[test]
fn unicode_indexing_and_immutable_lists() {
    assert_eq!(
        index(Value::string("a😀"), n("1"), SITE)
            .unwrap()
            .to_string(),
        "😀"
    );
    assert!(index(Value::string("a"), n("-1"), SITE).is_err());
    assert!(index(Value::string("a"), n("1.0"), SITE).is_err());
    let xs = Value::list(vec![n("1"), n("2")]);
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    assert_eq!(
        rt.method(xs.clone(), "set", vec![n("0"), n("9")], SITE)
            .unwrap()
            .to_string(),
        "[9, 2]"
    );
    assert_eq!(xs.to_string(), "[1, 2]");
}

#[test]
fn io_failure_is_a_language_error() {
    struct Fails;
    impl std::io::Write for Fails {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("closed"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut out = Fails;
    let mut rt = Runtime::new(&mut out);
    let error = rt
        .call(Value::Builtin("println"), vec![n("1")], SITE)
        .err()
        .unwrap();
    assert!(error.to_string().contains("unit.rhm:3:7: output failed"));
}

#[test]
fn tail_transfers_run_on_a_small_rust_stack() {
    fn countdown(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        if args[0].equals(&n("0")) {
            return Ok(Step::Return(args[0].clone()));
        }
        Ok(Step::TailCall {
            function: rt.get(env, "countdown", SITE)?,
            args: vec![binary("-", args[0].clone(), n("1"), SITE)?],
            site: SITE,
        })
    }
    std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| {
            let mut out = Vec::new();
            let mut rt = Runtime::new(&mut out);
            let env = rt.scope(None);
            let function = Value::function(1, env, countdown);
            rt.bind(env, "countdown", function.clone());
            assert_eq!(
                rt.call(function, vec![n("50000")], SITE)
                    .unwrap()
                    .to_string(),
                "0"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn tail_errors_use_the_transfer_site_and_restore_non_tail_depth() {
    const INNER: Site = Site {
        file: "inner.rhm",
        line: 9,
        column: 2,
    };
    fn transfer(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        Ok(Step::TailCall {
            function: Value::Bool(false),
            args: vec![],
            site: INNER,
        })
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let function = Value::function(0, env, transfer);
    for _ in 0..300 {
        let error = rt.call(function.clone(), vec![], SITE).err().unwrap();
        assert_eq!(error.to_string(), "inner.rhm:9:2: value is not callable");
    }
    assert_eq!(
        rt.call(Value::Builtin("List"), vec![n("1")], SITE)
            .unwrap()
            .to_string(),
        "[1]"
    );
}

#[test]
fn optional_function_arity_checks_the_full_range_before_entering_code() {
    fn collect(_: &mut Runtime<'_>, _: EnvId, args: Vec<Value>) -> Result<Step> {
        Ok(Step::Return(Value::list(args)))
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let function = Value::function_with_defaults(1, 3, env, collect);
    for count in 0..=4 {
        let result = rt.call(function.clone(), vec![n("1"); count], SITE);
        if (1..=3).contains(&count) {
            assert!(result.is_ok());
        } else {
            assert_eq!(
                result.err().unwrap().to_string(),
                format!("unit.rhm:3:7: expected 1 to 3 arguments; got {count}")
            );
        }
    }
}

#[test]
fn rest_arity_has_only_a_lower_bound_and_splices_validate_before_appending() {
    fn collect(_: &mut Runtime<'_>, _: EnvId, args: Vec<Value>) -> Result<Step> {
        Ok(Step::Return(Value::list(args)))
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let function = Value::function_with_rest(2, env, collect);
    for count in [0, 1, 2, 3, 1024] {
        let result = rt.call(function.clone(), vec![n("1"); count], SITE);
        if count < 2 {
            assert_eq!(
                result.err().unwrap().to_string(),
                format!("unit.rhm:3:7: expected at least 2 arguments; got {count}")
            );
        } else {
            assert!(matches!(result.unwrap(), Value::List(xs) if xs.len() == count));
        }
    }
    let mut args = vec![n("1")];
    splice_arguments(&mut args, Value::list(vec![n("2"), n("3")]), SITE).unwrap();
    splice_arguments(&mut args, Value::list(vec![]), SITE).unwrap();
    let error = splice_arguments(&mut args, Value::Bool(false), SITE).unwrap_err();
    assert_eq!(error.to_string(), "unit.rhm:3:7: expected a list");
    assert_eq!(Value::list(args).to_string(), "[1, 2, 3]");
}

#[test]
fn immutable_list_edits_and_splits_preserve_originals_and_boundaries() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for len in 0..=6 {
        let original = Value::list((0..len).map(|i| n(&i.to_string())).collect());
        let snapshot = original.to_string();
        for cut in 0..=len {
            let count = n(&cut.to_string());
            let left = rt
                .method(original.clone(), "take", vec![count.clone()], SITE)
                .unwrap();
            let right = rt
                .method(original.clone(), "drop", vec![count.clone()], SITE)
                .unwrap();
            let rebuilt = rt
                .method(left, "append", vec![Value::list(vec![]), right], SITE)
                .unwrap();
            assert!(rebuilt.equals(&original), "split at {cut} of {len}");
            let tail = rt
                .method(original.clone(), "take_last", vec![count.clone()], SITE)
                .unwrap();
            let head = rt
                .method(original.clone(), "drop_last", vec![count.clone()], SITE)
                .unwrap();
            assert!(rt
                .method(head, "append", vec![tail], SITE)
                .unwrap()
                .equals(&original));
            let inserted = rt
                .method(
                    original.clone(),
                    "insert",
                    vec![count.clone(), Value::string("new")],
                    SITE,
                )
                .unwrap();
            assert!(rt
                .method(inserted, "delete", vec![count], SITE)
                .unwrap()
                .equals(&original));
        }
        assert_eq!(original.to_string(), snapshot);
    }
}

#[test]
fn signed_slice_bounds_use_exact_arbitrary_integers_without_wrapping() {
    use rhombus_rust_runtime::number::Number;
    for (bound, expected) in [("-3", 0), ("-1", 2), ("0", 0), ("3", 3)] {
        assert_eq!(
            Number::parse(bound).unwrap().relative_index(3).unwrap(),
            expected
        );
    }
    assert_eq!(
        Number::parse("-1")
            .unwrap()
            .relative_index(usize::MAX)
            .unwrap(),
        usize::MAX - 1
    );
    for bound in [
        "-4",
        "4",
        "-999999999999999999999999999999999999",
        "999999999999999999999999999999999999",
        "1.0",
        "1/2",
        "1e999",
    ] {
        assert!(
            Number::parse(bound).unwrap().relative_index(3).is_err(),
            "{bound}"
        );
    }
}

#[test]
fn invalid_list_arguments_report_language_errors_at_the_method_site() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let original = Value::list(vec![n("1"), n("2")]);
    for (method, args) in [
        ("insert", vec![n("3"), n("9")]),
        ("delete", vec![n("2")]),
        ("append", vec![Value::list(vec![]), n("1")]),
        ("take", vec![n("3")]),
        ("take_last", vec![n("3")]),
        ("drop", vec![n("3")]),
        ("drop_last", vec![n("3")]),
        ("sublist", vec![n("2"), n("1")]),
        ("sublist", vec![n("0"), n("3")]),
        ("sublist", vec![n("-1"), n("1")]),
        ("slice", vec![n("-3")]),
        ("slice", vec![n("0"), n("-3")]),
        ("slice", vec![n("2"), n("1")]),
        ("slice", vec![n("0"), n("3")]),
        ("slice", vec![n("1.0")]),
        ("slice", vec![]),
        ("slice", vec![n("0"), n("1"), n("2")]),
        ("sublist", vec![n("0")]),
    ] {
        let error = rt
            .method(original.clone(), method, args, SITE)
            .err()
            .expect(method);
        assert!(
            error.to_string().starts_with("unit.rhm:3:7:"),
            "{method}: {error}"
        );
        assert_eq!(original.to_string(), "[1, 2]");
    }
    for method in [
        "insert",
        "delete",
        "take",
        "take_last",
        "drop",
        "drop_last",
        "sublist",
        "slice",
    ] {
        for bad in [
            n("-1"),
            n("1/2"),
            n("1.0"),
            n("999999999999999999999999999999999999"),
            Value::Bool(false),
        ] {
            // -1 is valid only for the signed slice overload.
            if method == "slice" && bad.equals(&n("-1")) {
                continue;
            }
            let args = if matches!(method, "insert" | "sublist") {
                vec![bad, n("1")]
            } else {
                vec![bad]
            };
            assert!(
                rt.method(original.clone(), method, args, SITE).is_err(),
                "{method}"
            );
        }
    }
    for method in [
        "insert",
        "delete",
        "append",
        "take",
        "take_last",
        "drop",
        "drop_last",
        "sublist",
        "slice",
    ] {
        let args = match method {
            "insert" | "sublist" => vec![n("0"), n("0")],
            "append" => vec![],
            _ => vec![n("0")],
        };
        assert!(
            rt.method(Value::Bool(false), method, args, SITE).is_err(),
            "{method}"
        );
    }
}

#[test]
fn runtime_module_guards_still_reject_private_members_without_method_fallback() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    rt.bind(env, "hidden", n("42"));
    rt.bind(env, "shown", Value::list(vec![n("1")]));
    let module = Value::module(env, vec!["shown".to_owned()]);
    for name in ["hidden", "length"] {
        let error = rt.module_member(&module, name, SITE).err().unwrap();
        assert_eq!(
            error.to_string(),
            format!("unit.rhm:3:7: module does not export {name}")
        );
    }
    let shown = rt.member(module, "shown", SITE).unwrap();
    assert_eq!(
        rt.method(shown, "length", vec![], SITE)
            .unwrap()
            .to_string(),
        "1"
    );
}

#[test]
fn unicode_string_boundaries_reconstruct_text_and_count_encoded_bytes() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for text in ["", "ASCII", "a😀é文", "👩‍💻", "\0a\n"] {
        let value = Value::string(text);
        let length = text.chars().count();
        assert_eq!(
            rt.method(value.clone(), "utf8_length", vec![], SITE)
                .unwrap()
                .to_string(),
            text.len().to_string()
        );
        for cut in 0..=length {
            let left = rt
                .method(
                    value.clone(),
                    "substring",
                    vec![n("0"), n(&cut.to_string())],
                    SITE,
                )
                .unwrap();
            let right = rt
                .method(value.clone(), "slice", vec![n(&cut.to_string())], SITE)
                .unwrap();
            let bytes = rt
                .method(left.clone(), "utf8_length", vec![], SITE)
                .unwrap();
            let remaining = rt
                .method(right.clone(), "utf8_length", vec![], SITE)
                .unwrap();
            assert_eq!(
                binary("+", bytes, remaining, SITE).unwrap().to_string(),
                text.len().to_string()
            );
            assert!(rt
                .method(left, "append", vec![right], SITE)
                .unwrap()
                .equals(&value));
        }
        assert_eq!(value.to_string(), text);
    }
}

#[test]
fn string_search_reports_scalar_offsets_and_preserves_empty_pattern_rules() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let text = Value::string("a😀é文");
    for (pattern, expected) in [
        ("", "0"),
        ("a", "0"),
        ("😀", "1"),
        ("́", "3"),
        ("文", "4"),
        ("missing", "#false"),
    ] {
        assert_eq!(
            rt.method(text.clone(), "find", vec![Value::string(pattern)], SITE)
                .unwrap()
                .to_string(),
            expected
        );
    }
    for method in ["contains", "starts_with", "ends_with"] {
        assert!(rt
            .method(Value::string(""), method, vec![Value::string("")], SITE)
            .unwrap()
            .equals(&Value::Bool(true)));
    }
    assert!(rt
        .method(
            Value::string("é"),
            "contains",
            vec![Value::string("é")],
            SITE
        )
        .unwrap()
        .equals(&Value::Bool(false)));
}

#[test]
fn string_type_arity_and_bound_failures_remain_source_located_language_errors() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let text = Value::string("a😀");
    for (method, args) in [
        ("substring", vec![n("1")]),
        ("substring", vec![n("2"), n("1")]),
        ("substring", vec![n("0"), n("3")]),
        ("slice", vec![]),
        ("slice", vec![n("-3")]),
        ("slice", vec![n("0"), n("3")]),
        ("slice", vec![n("2"), n("1")]),
        ("utf8_length", vec![n("0"), n("3")]),
        ("utf8_length", vec![n("1"), n("0")]),
        ("utf8_length", vec![n("0"), n("1"), n("2")]),
        ("append", vec![Value::string("valid"), Value::Char('x')]),
        ("find", vec![]),
        ("contains", vec![Value::Bool(false)]),
        ("starts_with", vec![Value::list(vec![])]),
        ("ends_with", vec![Value::string("a"), Value::string("b")]),
    ] {
        let error = rt.method(text.clone(), method, args, SITE).err().unwrap();
        assert!(
            error.to_string().starts_with("unit.rhm:3:7:"),
            "{method}: {error}"
        );
    }
    for method in ["substring", "slice", "utf8_length"] {
        for bad in [
            n("1.0"),
            n("1/2"),
            n("99999999999999999999999999999999"),
            n("-99999999999999999999999999999999"),
        ] {
            let args = if method == "substring" {
                vec![bad, n("2")]
            } else {
                vec![bad]
            };
            assert!(
                rt.method(text.clone(), method, args, SITE).is_err(),
                "{method}"
            );
        }
    }
    for method in [
        "substring",
        "find",
        "contains",
        "starts_with",
        "ends_with",
        "utf8_length",
    ] {
        assert!(
            rt.method(Value::Bool(false), method, vec![], SITE).is_err(),
            "{method}"
        );
    }
    assert_eq!(text.to_string(), "a😀");
}

#[test]
fn module_exports_capture_lexical_environments_and_keep_selected_bindings_live() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let root = rt.scope(None);
    rt.declare(root, "chosen", true);
    rt.initialize(root, "chosen", n("1"));
    let later = rt.scope(Some(root));
    rt.bind(later, "chosen", n("100"));
    let early_export = Value::module_bindings(vec![("chosen".to_owned(), root)]);
    let late_export = Value::module_bindings(vec![("chosen".to_owned(), later)]);
    rt.assign(root, "chosen", n("2"), SITE).unwrap();
    assert_eq!(
        rt.member(early_export, "chosen", SITE).unwrap().to_string(),
        "2"
    );
    assert_eq!(
        rt.member(late_export, "chosen", SITE).unwrap().to_string(),
        "100"
    );
}

#[test]
fn list_pattern_extraction_checks_shapes_and_preserves_the_original() {
    let source = Value::list(vec![n("1"), n("2"), n("3")]);
    let selected = destructure_list(source.clone(), 2, true, SITE).unwrap();
    assert_eq!(Value::list(selected).to_string(), "[1, 2, [3]]");
    assert_eq!(source.to_string(), "[1, 2, 3]");
    assert!(destructure_list(Value::list(vec![]), 0, false, SITE)
        .unwrap()
        .is_empty());
    assert_eq!(
        Value::list(destructure_list(Value::list(vec![]), 0, true, SITE).unwrap()).to_string(),
        "[[]]"
    );
    assert_eq!(
        Value::list(destructure_list(source, 3, true, SITE).unwrap()).to_string(),
        "[1, 2, 3, []]"
    );
}

#[test]
fn invalid_list_patterns_report_type_count_and_source_without_panics() {
    for (value, required, rest, expected) in [
        (n("1"), 0, false, "binding pattern expected a list"),
        (
            Value::list(vec![n("1")]),
            2,
            false,
            "expected exactly 2 list elements, got 1",
        ),
        (
            Value::list(vec![n("1")]),
            0,
            false,
            "expected exactly 0 list elements, got 1",
        ),
        (
            Value::list(vec![]),
            1,
            true,
            "expected at least 1 list element, got 0",
        ),
        (
            Value::list(vec![]),
            usize::MAX,
            true,
            "binding pattern expected at least",
        ),
    ] {
        let error = destructure_list(value, required, rest, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn list_shape_probes_distinguish_mismatch_from_success_without_modifying_values() {
    let value = Value::list(vec![n("1"), n("2"), n("3")]);
    assert!(try_destructure_list(&value, 2, false).is_none());
    assert!(try_destructure_list(&value, 4, true).is_none());
    assert_eq!(
        Value::list(try_destructure_list(&value, 1, true).unwrap()).to_string(),
        "[1, [2, 3]]"
    );
    assert_eq!(
        Value::list(try_destructure_list(&value, 3, false).unwrap()).to_string(),
        "[1, 2, 3]"
    );
    assert_eq!(value.to_string(), "[1, 2, 3]");
    assert!(try_destructure_list(&Value::Void, 0, true).is_none());
    assert!(try_destructure_list(&Value::string("abc"), 0, true).is_none());
    assert!(try_destructure_list(&n("1"), 0, true).is_none());
    assert!(try_destructure_list(&value, usize::MAX, true).is_none());
    assert!(try_destructure_list(&Value::list(vec![]), 0, false)
        .unwrap()
        .is_empty());
}

#[test]
fn iteration_retains_shared_storage_and_locates_unsupported_sequences() {
    use std::rc::Rc;
    let values = Rc::new(vec![n("1"), Value::string("日本語")]);
    let mut retained = iteration_sequence(Value::List(values.clone()), SITE).unwrap();
    assert_eq!(Rc::strong_count(&values), 2);
    assert_eq!(retained.next().unwrap().to_string(), "1");
    assert_eq!(retained.next().unwrap().to_string(), "日本語");
    assert!(retained.next().is_none());
    assert!(retained.next().is_none());
    assert!(iteration_sequence(Value::list(vec![]), SITE)
        .unwrap()
        .next()
        .is_none());
    for value in [n("1"), Value::Void, Value::Bool(false)] {
        let error = iteration_sequence(value, SITE).err().unwrap();
        assert!(error.to_string().starts_with(
            "unit.rhm:3:7: for expected a list, string, byte string or range sequence"
        ));
    }
}

#[test]
fn finite_ranges_preserve_bounds_equality_and_display_without_canonicalizing() {
    let exclusive = op("..", "1", "3");
    let same = op("..", "1", "3");
    let inclusive = op("..=", "1", "2");
    assert!(exclusive.equals(&same));
    assert!(!exclusive.equals(&inclusive));
    assert_eq!(exclusive.to_string(), "1 .. 3");
    assert_eq!(op("..=", "-3", "-1").to_string(), "-3 ..= -1");
    assert_eq!(op("..", "2/2", "6/2").to_string(), "1 .. 3");
    assert_eq!(
        Value::list(vec![exclusive, inclusive]).to_string(),
        "[1 .. 3, 1 ..= 2]"
    );
}

#[test]
fn range_cursors_are_fresh_lazy_fused_and_do_not_narrow_arbitrary_integers() {
    let range = op("..", "1", "3");
    let mut a = iteration_sequence(range.clone(), SITE).unwrap();
    let mut b = iteration_sequence(range, SITE).unwrap();
    assert_eq!(a.next().unwrap().to_string(), "1");
    assert_eq!(a.next().unwrap().to_string(), "2");
    assert!(a.next().is_none());
    assert!(a.next().is_none());
    assert_eq!(b.next().unwrap().to_string(), "1");
    let huge = "10000000000000000000000000000000000000000";
    let first = iteration_sequence(op("..", "0", huge), SITE)
        .unwrap()
        .take(3)
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert_eq!(first, ["0", "1", "2"]);
    let range = op("..=", huge, "10000000000000000000000000000000000000002");
    let values = iteration_sequence(range, SITE)
        .unwrap()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        [
            huge,
            "10000000000000000000000000000000000000001",
            "10000000000000000000000000000000000000002"
        ]
    );
    assert!(iteration_sequence(op("..", "7", "7"), SITE)
        .unwrap()
        .next()
        .is_none());
    assert_eq!(
        iteration_sequence(op("..=", "7", "7"), SITE)
            .unwrap()
            .count(),
        1
    );
    let values = iteration_sequence(op("..", "-3", "-1"), SITE)
        .unwrap()
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    assert_eq!(values, ["-3", "-2"]);
}

#[test]
fn invalid_range_bounds_are_source_located_errors() {
    for operator in ["..", "..="] {
        for (start, end, message) in [
            (n("3"), n("1"), "starting point must be less than or equal"),
            (n("1.0"), n("3"), "exact integer"),
            (n("1"), n("3.0"), "exact integer"),
            (n("1/2"), n("3"), "exact integer"),
            (Value::Bool(false), n("3"), "exact integer"),
            (n("1"), Value::string("3"), "exact integer"),
        ] {
            let error = binary(operator, start, end, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
            assert!(error.message.contains(message), "{error}");
        }
    }
}

#[test]
fn range_membership_and_empty_checks_validate_types_and_arity_without_breaking_strings() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let r = op("..", "1", "3");
    assert!(rt
        .method(r.clone(), "contains", vec![n("2")], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(r.clone(), "contains", vec![n("3")], SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
    assert!(rt
        .method(op("..=", "1", "3"), "contains", vec![n("3")], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(op("..", "7", "7"), "is_empty", vec![], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(op("..=", "7", "7"), "is_empty", vec![], SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
    for value in [n("1.0"), n("3/2"), Value::string("2"), Value::Void] {
        let error = rt
            .method(r.clone(), "contains", vec![value], SITE)
            .err()
            .unwrap();
        assert!(error
            .to_string()
            .starts_with("unit.rhm:3:7: range expected an exact integer"));
    }
    assert!(rt.method(r.clone(), "contains", vec![], SITE).is_err());
    assert!(rt.method(r, "is_empty", vec![n("1")], SITE).is_err());
    assert!(rt
        .method(
            Value::string("日本語"),
            "contains",
            vec![Value::string("本")],
            SITE
        )
        .unwrap()
        .equals(&Value::Bool(true)));
}

#[test]
fn range_list_conversion_preserves_exact_values_endpoints_and_independent_storage() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (operator, start, end, expected) in [
        ("..", "1", "4", "[1, 2, 3]"),
        ("..=", "1", "4", "[1, 2, 3, 4]"),
        ("..", "4", "4", "[]"),
        ("..=", "4", "4", "[4]"),
        ("..=", "-3", "-1", "[-3, -2, -1]"),
        (
            "..=",
            "1000000000000000000000000000000",
            "1000000000000000000000000000001",
            "[1000000000000000000000000000000, 1000000000000000000000000000001]",
        ),
    ] {
        let range = op(operator, start, end);
        let values = rt.method(range.clone(), "to_list", vec![], SITE).unwrap();
        assert_eq!(values.to_string(), expected);
        assert!(values.equals(&rt.method(range, "to_list", vec![], SITE).unwrap()));
    }
    let error = rt
        .method(
            op("..", "0", "100000000000000000000"),
            "to_list",
            vec![n("1")],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error
        .to_string()
        .starts_with("unit.rhm:3:7: expected 0 arguments"));
}

#[test]
fn range_list_budget_checks_exact_lengths_before_iteration_or_splice_mutation() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    // Inclusive length is end-start+1, and exclusive length is end-start.
    for (operator, end) in [("..", "1000000"), ("..=", "999999")] {
        let values = rt
            .method(op(operator, "0", end), "to_list", vec![], SITE)
            .unwrap();
        assert_eq!(
            rt.method(values.clone(), "length", vec![], SITE)
                .unwrap()
                .to_string(),
            "1000000"
        );
        assert_eq!(
            rt.method(values, "get", vec![n("999999")], SITE)
                .unwrap()
                .to_string(),
            "999999"
        );
    }
    for (operator, end) in [
        ("..", "1000001"),
        ("..=", "1000000"),
        (
            "..",
            "10000000000000000000000000000000000000000000000000000000000",
        ),
    ] {
        let range = op(operator, "0", end);
        let error = rt
            .method(range.clone(), "to_list", vec![], SITE)
            .err()
            .unwrap();
        assert!(error
            .to_string()
            .starts_with("unit.rhm:3:7: range list conversion exceeds"));
        let mut arguments = vec![n("42")];
        let error = splice_arguments(&mut arguments, range.clone(), SITE).unwrap_err();
        assert!(error
            .to_string()
            .starts_with("unit.rhm:3:7: range list conversion exceeds"));
        assert_eq!(arguments.len(), 1);
        assert_eq!(arguments[0].to_string(), "42");
        // The eager conversion limit must not restrict a lazy cursor.
        assert_eq!(iteration_sequence(range, SITE).unwrap().take(3).count(), 3);
    }
}

#[test]
fn range_splices_append_empty_inclusive_and_reusable_ranges() {
    let mut args = vec![n("9")];
    let range = op("..=", "-2", "0");
    splice_arguments(&mut args, range.clone(), SITE).unwrap();
    splice_arguments(&mut args, op("..", "7", "7"), SITE).unwrap();
    splice_arguments(&mut args, range, SITE).unwrap();
    assert_eq!(Value::list(args).to_string(), "[9, -2, -1, 0, -2, -1, 0]");
}

#[test]
fn stepped_range_cursors_are_lazy_independent_exact_and_fused() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (operator, start, end, step, expected) in [
        ("..", "1", "6", "2", "[1, 3, 5]"),
        ("..=", "1", "5", "2", "[1, 3, 5]"),
        ("..=", "-5", "-1", "2", "[-5, -3, -1]"),
        ("..", "3", "3", "2", "[]"),
        ("..=", "3", "3", "2", "[3]"),
        (
            "..",
            "1",
            "5",
            "100000000000000000000000000000000000000",
            "[1]",
        ),
        ("..", "1", "4", "2/2", "[1, 2, 3]"),
        (
            "..=",
            "1000000000000000000000000000000",
            "1000000000000000000000000000003",
            "2",
            "[1000000000000000000000000000000, 1000000000000000000000000000002]",
        ),
    ] {
        let seq = rt
            .method(op(operator, start, end), "step_by", vec![n(step)], SITE)
            .unwrap();
        let mut a = iteration_sequence(seq.clone(), SITE).unwrap();
        let b = iteration_sequence(seq, SITE).unwrap();
        assert_eq!(Value::list(a.by_ref().collect()).to_string(), expected);
        assert!(a.next().is_none());
        assert!(a.next().is_none());
        assert_eq!(Value::list(b.collect()).to_string(), expected);
    }
    let seq = rt
        .method(
            op("..", "0", "100000000000000000000000000000000000000"),
            "to_sequence",
            vec![],
            SITE,
        )
        .unwrap();
    let mut a = iteration_sequence(seq.clone(), SITE).unwrap();
    let mut b = iteration_sequence(seq, SITE).unwrap();
    assert_eq!(a.next().unwrap().to_string(), "0");
    assert_eq!(a.next().unwrap().to_string(), "1");
    assert_eq!(b.next().unwrap().to_string(), "0");
}

#[test]
fn range_sequences_preserve_identity_and_are_not_implicit_listables() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let range = op("..", "0", "5");
    for method in ["to_sequence", "step_by"] {
        let args = if method == "step_by" {
            vec![n("2")]
        } else {
            vec![]
        };
        let seq = rt
            .method(range.clone(), method, args.clone(), SITE)
            .unwrap();
        let other = rt.method(range.clone(), method, args, SITE).unwrap();
        assert!(seq.equals(&seq.clone()));
        assert!(!seq.equals(&other));
        assert!(!seq.equals(&range));
        assert_eq!(seq.to_string(), "Sequence.make(...)");
        let mut arguments = vec![n("7")];
        let error = splice_arguments(&mut arguments, seq, SITE).unwrap_err();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a list");
        assert_eq!(arguments.len(), 1);
    }
}

#[test]
fn range_sequence_methods_check_positive_exact_steps_and_arity_even_when_empty() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for range in [op("..", "0", "5"), op("..", "0", "0")] {
        for step in [
            n("0"),
            n("-1"),
            n("2.0"),
            n("1/2"),
            Value::Bool(false),
            Value::string("2"),
        ] {
            let error = rt
                .method(range.clone(), "step_by", vec![step], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: range step_by expected a positive exact integer"
            );
        }
        for (method, args, message) in [
            ("step_by", vec![], "expected 1 arguments; got 0"),
            (
                "step_by",
                vec![n("1"), n("2")],
                "expected 1 arguments; got 2",
            ),
            ("to_sequence", vec![n("1")], "expected 0 arguments; got 1"),
        ] {
            let error = rt.method(range.clone(), method, args, SITE).err().unwrap();
            assert_eq!(error.to_string(), format!("unit.rhm:3:7: {message}"));
        }
    }
}

#[test]
fn range_slice_overloads_agree_with_two_indices_at_every_scalar_boundary() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for text in ["", "a", "😀", "é", "a😀文éz"] {
        let length = text.chars().count();
        let list = Value::list((0..length).map(|i| n(&i.to_string())).collect());
        for start in 0..=length {
            for end in start..=length {
                for operator in ["..", "..="] {
                    if operator == "..=" && start == end {
                        continue;
                    }
                    let upper = if operator == "..=" { end - 1 } else { end };
                    let selection = op(operator, &start.to_string(), &upper.to_string());
                    for (receiver, method) in [
                        (Value::string(text), "substring"),
                        (list.clone(), "sublist"),
                    ] {
                        let actual = rt
                            .method(receiver.clone(), method, vec![selection.clone()], SITE)
                            .unwrap();
                        let expected = rt
                            .method(
                                receiver,
                                method,
                                vec![n(&start.to_string()), n(&end.to_string())],
                                SITE,
                            )
                            .unwrap();
                        assert!(actual.equals(&expected), "{text:?}: {start}..{end}");
                    }
                }
            }
        }
    }
}

#[test]
fn range_slice_errors_validate_exact_bounds_types_and_arity_without_wrapping() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (receiver, method) in [
        (Value::string("a😀文"), "substring"),
        (Value::list(vec![n("1"), n("2"), n("3")]), "sublist"),
    ] {
        for (selection, message) in [
            (op("..", "-1", "0"), "starting point must be nonnegative"),
            (op("..", "0", "4"), "exceeds collection length"),
            (op("..=", "3", "3"), "exceeds collection length"),
            (op("..", "4", "4"), "exceeds collection length"),
            (
                op("..=", "0", "100000000000000000000000000000000000000000"),
                "exceeds collection length",
            ),
            (
                op(
                    "..",
                    "100000000000000000000000000000000000000000",
                    "100000000000000000000000000000000000000000",
                ),
                "exceeds collection length",
            ),
        ] {
            let error = rt
                .method(receiver.clone(), method, vec![selection], SITE)
                .err()
                .unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
            assert!(error.message.contains(message), "{error}");
        }
        let sequence = rt
            .method(op("..", "0", "1"), "to_sequence", vec![], SITE)
            .unwrap();
        for argument in [
            n("1"),
            Value::Bool(false),
            Value::string("1..2"),
            Value::list(vec![]),
            sequence,
        ] {
            let error = rt
                .method(receiver.clone(), method, vec![argument], SITE)
                .err()
                .unwrap();
            assert!(error.to_string().starts_with(&format!(
                "unit.rhm:3:7: {method} with one argument expected a range"
            )));
        }
        for args in [vec![], vec![n("0"), n("1"), n("2")]] {
            let error = rt
                .method(receiver.clone(), method, args, SITE)
                .err()
                .unwrap();
            assert!(
                error
                    .to_string()
                    .starts_with("unit.rhm:3:7: expected 1 to 2 arguments"),
                "{error}"
            );
        }
        // Range values select slices only through the method overloads.
        assert!(index(receiver, op("..", "0", "1"), SITE).is_err());
    }
}

#[test]
fn character_order_uses_unicode_scalars_and_rejects_mixed_types_at_the_operator() {
    for (a, b) in [('a', 'b'), ('\0', 'a'), ('文', '😀'), ('😀', '\u{10ffff}')] {
        for (operator, expected) in [("<", true), ("<=", true), (">", false), (">=", false)] {
            assert!(binary(operator, Value::Char(a), Value::Char(b), SITE)
                .unwrap()
                .equals(&Value::Bool(expected)));
        }
        assert!(binary("<=", Value::Char(a), Value::Char(a), SITE)
            .unwrap()
            .equals(&Value::Bool(true)));
        assert!(binary(">=", Value::Char(b), Value::Char(b), SITE)
            .unwrap()
            .equals(&Value::Bool(true)));
    }
    for other in [n("1"), Value::string("a"), Value::Bool(false), Value::Void] {
        for (left, right) in [(Value::Char('a'), other.clone()), (other, Value::Char('a'))] {
            let error = binary("<", left, right, SITE).err().unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: comparison expected two numbers, two characters, or two strings"
            );
        }
    }
    assert!(!Value::Char('a').equals(&Value::string("a")));
}

#[test]
fn character_to_int_preserves_unicode_scalar_values_and_validates_receivers_and_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for ch in ['\0', '\n', '\'', '\\', '\u{301}', '文', '😀', '\u{10ffff}'] {
        assert_eq!(
            rt.method(Value::Char(ch), "to_int", vec![], SITE)
                .unwrap()
                .to_string(),
            (ch as u32).to_string()
        );
    }
    let error = rt
        .method(Value::Char('a'), "to_int", vec![n("1")], SITE)
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unit.rhm:3:7: expected 0 arguments; got 1"
    );
    for receiver in [
        n("1"),
        Value::string("a"),
        Value::Bool(false),
        Value::list(vec![]),
    ] {
        let error = rt.method(receiver, "to_int", vec![], SITE).err().unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: to_int expected a character"
        );
    }
}

#[test]
fn string_cursors_share_storage_and_yield_complete_unicode_scalars_independently() {
    use std::rc::Rc;
    let storage: Rc<str> = Rc::from("a😀é\0");
    let mut first = iteration_sequence(Value::String(storage.clone()), SITE).unwrap();
    assert_eq!(Rc::strong_count(&storage), 2);
    let mut second = iteration_sequence(Value::String(storage.clone()), SITE).unwrap();
    assert_eq!(Rc::strong_count(&storage), 3);
    assert!(first.next().unwrap().equals(&Value::Char('a')));
    assert!(first.next().unwrap().equals(&Value::Char('😀')));
    assert!(second.next().unwrap().equals(&Value::Char('a')));
    drop(storage);
    assert!(first.next().unwrap().equals(&Value::Char('e')));
    assert!(first.next().unwrap().equals(&Value::Char('\u{301}')));
    assert!(first.next().unwrap().equals(&Value::Char('\0')));
    assert!(first.next().is_none());
    assert!(first.next().is_none());
    assert!(second.next().unwrap().equals(&Value::Char('😀')));
    let mut empty = iteration_sequence(Value::string(""), SITE).unwrap();
    assert!(empty.next().is_none());
    assert!(empty.next().is_none());
}

#[test]
fn string_sequence_values_are_reusable_identity_values_with_shared_storage() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let storage: Rc<str> = Rc::from("😀\u{200d}文");
    let seq = rt
        .method(Value::String(storage.clone()), "to_sequence", vec![], SITE)
        .unwrap();
    assert_eq!(Rc::strong_count(&storage), 2);
    assert!(seq.equals(&seq.clone()));
    let other = rt
        .method(Value::String(storage.clone()), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(!seq.equals(&other));
    assert_eq!(seq.to_string(), "Sequence.make(...)");
    let expected = Value::list(vec![
        Value::Char('😀'),
        Value::Char('\u{200d}'),
        Value::Char('文'),
    ]);
    for _ in 0..2 {
        let values = iteration_sequence(seq.clone(), SITE).unwrap().collect();
        assert!(Value::list(values).equals(&expected));
    }
    assert!(!seq.equals(&Value::String(storage)));
}

#[test]
fn explicit_string_list_conversion_and_sequence_arity_preserve_nonlistable_strings() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (text, chars) in [
        ("", vec![]),
        ("a😀é\0", vec!['a', '😀', 'e', '\u{301}', '\0']),
        ("\u{10ffff}", vec!['\u{10ffff}']),
    ] {
        let value = rt
            .method(Value::string(text), "to_list", vec![], SITE)
            .unwrap();
        assert!(value.equals(&Value::list(chars.into_iter().map(Value::Char).collect())));
    }
    for method in ["to_list", "to_sequence"] {
        let error = rt
            .method(Value::string(""), method, vec![n("1")], SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: expected 0 arguments; got 1"
        );
    }
    let sequence = rt
        .method(Value::string("abc"), "to_sequence", vec![], SITE)
        .unwrap();
    for value in [Value::string("abc"), Value::string(""), sequence] {
        let mut args = vec![n("7")];
        let error = splice_arguments(&mut args, value, SITE).unwrap_err();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a list");
        assert_eq!(args.len(), 1);
    }
}

#[test]
fn exact_zero_addition_and_multiplication_preserve_numeric_identities() {
    for value in ["-0.0", "0.0", "1.5", "-2.0"] {
        assert!(op("+", "0", value).equals(&n(value)));
        assert!(op("+", value, "0").equals(&n(value)));
        assert!(op("*", "0", value).equals(&n("0")));
        assert!(op("*", value, "0").equals(&n("0")));
    }
    for value in [op("/", "1.0", "0.0"), op("/", "0.0", "0.0")] {
        assert!(binary("*", n("0"), value.clone(), SITE)
            .unwrap()
            .equals(&n("0")));
        assert!(binary("*", value, n("0"), SITE).unwrap().equals(&n("0")));
    }
    assert!(op("*", "0.0", "1.0").equals(&n("0.0")));
    assert!(op("+", "0.0", "-0.0").equals(&n("0.0")));
}

#[test]
fn list_callbacks_validate_unary_contracts_even_for_empty_lists() {
    fn unused(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        panic!("empty list must not invoke callbacks")
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for method in ["map", "find", "find_index", "for_each"] {
        for callback in [
            n("9"),
            Value::function(0, env, unused),
            Value::function(2, env, unused),
            Value::function_with_rest(2, env, unused),
        ] {
            let error = rt
                .method(Value::list(vec![]), method, vec![callback], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: expected a function accepting 1 argument"
            );
        }
        for callback in [
            Value::function(1, env, unused),
            Value::function_with_defaults(0, 2, env, unused),
            Value::function_with_rest(0, env, unused),
            Value::Builtin("error"),
            Value::Builtin("print"),
            Value::Builtin("List"),
        ] {
            let result = rt
                .method(Value::list(vec![]), method, vec![callback], SITE)
                .unwrap();
            match method {
                "map" => assert!(result.equals(&Value::list(vec![]))),
                "for_each" => assert!(matches!(result, Value::Void)),
                _ => assert!(result.equals(&Value::Bool(false))),
            }
        }
    }
    assert!(output.is_empty());
}

#[test]
fn list_search_returns_original_identity_or_exact_index_and_stops_early() {
    fn predicate(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        let count = rt.get(env, "count", SITE)?;
        rt.assign(env, "count", binary("+", count, n("1"), SITE)?, SITE)?;
        if matches!(args[0], Value::Bool(_)) {
            Ok(Step::Return(Value::Bool(false)))
        } else {
            Ok(Step::Return(Value::Void))
        }
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    rt.declare(env, "count", true);
    rt.initialize(env, "count", n("0"));
    let selected = Value::function(1, env, predicate);
    let items = Value::list(vec![Value::Bool(false), selected.clone(), n("3")]);
    let callback = Value::function(1, env, predicate);
    let result = rt
        .method(items.clone(), "find", vec![callback.clone()], SITE)
        .unwrap();
    assert!(result.equals(&selected));
    assert!(rt.get(env, "count", SITE).unwrap().equals(&n("2")));
    rt.assign(env, "count", n("0"), SITE).unwrap();
    let index = rt
        .method(items.clone(), "find_index", vec![callback.clone()], SITE)
        .unwrap();
    assert!(index.equals(&n("1")));
    assert!(rt.get(env, "count", SITE).unwrap().equals(&n("2")));
    rt.assign(env, "count", n("0"), SITE).unwrap();
    assert!(matches!(
        rt.method(items, "for_each", vec![callback], SITE).unwrap(),
        Value::Void
    ));
    assert!(rt.get(env, "count", SITE).unwrap().equals(&n("3")));
}

#[test]
fn list_callback_methods_check_receivers_arity_and_preserve_string_find() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for method in ["map", "find", "find_index", "for_each"] {
        assert!(rt
            .method(Value::list(vec![]), method, vec![], SITE)
            .err()
            .unwrap()
            .message
            .contains("expected 1 arguments"));
        assert!(rt
            .method(
                Value::list(vec![]),
                method,
                vec![Value::Builtin("List"); 2],
                SITE
            )
            .err()
            .unwrap()
            .message
            .contains("expected 1 arguments"));
    }
    assert!(rt
        .method(n("1"), "find_index", vec![Value::Builtin("List")], SITE)
        .err()
        .unwrap()
        .message
        .contains("expected a list"));
    assert!(rt
        .method(
            Value::string("aλ😀"),
            "find",
            vec![Value::string("😀")],
            SITE
        )
        .unwrap()
        .equals(&n("2")));
}

#[test]
fn native_aggregate_functions_keep_order_exactness_and_validate_after_zero() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get(env, "math", SITE).unwrap();
    let sum = rt.member(prefix.clone(), "sum", SITE).unwrap();
    let product = rt.member(prefix, "product", SITE).unwrap();
    for (function, args, expected) in [
        (sum.clone(), vec![], "0"),
        (product.clone(), vec![], "1"),
        (sum.clone(), vec![n("1/3"), n("1/6")], "1/2"),
        (sum.clone(), vec![n("-0.0")], "-0.0"),
        (sum, vec![n("1e16"), n("-1e16"), n("1.0")], "1.0"),
        (product.clone(), vec![n("0"), n("1.0")], "0"),
    ] {
        assert!(rt.call(function, args, SITE).unwrap().equals(&n(expected)));
    }
    let error = rt
        .call(product, vec![n("0"), Value::string("bad")], SITE)
        .err()
        .unwrap();
    assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
}

#[test]
fn native_character_constructor_checks_exact_unicode_scalar_boundaries() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get(env, "Char", SITE).unwrap();
    let convert = rt.member(prefix, "from_int", SITE).unwrap();
    for (input, expected) in [
        ("0", '\0'),
        ("65/1", 'A'),
        ("955", 'λ'),
        ("128512", '😀'),
        ("55295", '\u{d7ff}'),
        ("57344", '\u{e000}'),
        ("1114111", '\u{10ffff}'),
    ] {
        assert!(rt
            .call(convert.clone(), vec![n(input)], SITE)
            .unwrap()
            .equals(&Value::Char(expected)));
    }
    for input in [
        "-1",
        "1/2",
        "65.0",
        "55296",
        "57343",
        "1114112",
        "1000000000000000000000000000000000000000",
    ] {
        let error = rt
            .call(convert.clone(), vec![n(input)], SITE)
            .err()
            .unwrap();
        assert!(
            error
                .to_string()
                .starts_with("unit.rhm:3:7: Char.from_int expected an exact Unicode scalar"),
            "{input}: {error}"
        );
    }
    assert!(rt.call(convert.clone(), vec![], SITE).is_err());
    assert!(rt.call(convert, vec![n("65"), n("66")], SITE).is_err());
}

#[test]
fn native_function_exports_are_unary_callbacks_and_do_not_bypass_user_exports() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let math = rt.get(env, "math", SITE).unwrap();
    let char_prefix = rt.get(env, "Char", SITE).unwrap();
    let sum = rt.member(math.clone(), "sum", SITE).unwrap();
    let convert = rt.member(char_prefix, "from_int", SITE).unwrap();
    assert!(rt
        .method(Value::list(vec![]), "map", vec![convert.clone()], SITE)
        .unwrap()
        .equals(&Value::list(vec![])));
    assert!(rt
        .method(Value::list(vec![n("65")]), "map", vec![convert], SITE)
        .unwrap()
        .equals(&Value::list(vec![Value::Char('A')])));
    assert!(rt
        .method(Value::list(vec![n("2")]), "map", vec![sum], SITE)
        .unwrap()
        .equals(&Value::list(vec![n("2")])));
    assert!(rt.member(math, "unknown", SITE).is_err());
    let user = Value::module_bindings(vec![]);
    assert!(rt.member(user.clone(), "sum", SITE).is_err());
    rt.declare(env, "math", false);
    rt.initialize(env, "math", user.clone());
    assert!(rt.get(env, "math", SITE).unwrap().equals(&user));
}

#[test]
fn function_iteration_visits_parallel_lists_in_order_and_discards_for_each_results() {
    fn collect(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        let row = Value::list(args);
        let calls = rt.get(env, "calls", SITE)?;
        let calls = rt.method(calls, "add", vec![row.clone()], SITE)?;
        rt.assign(env, "calls", calls, SITE)?;
        Ok(Step::Return(row))
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    rt.declare(env, "calls", true);
    rt.initialize(env, "calls", Value::list(vec![]));
    let f = Value::function(2, env, collect);
    let a = Value::list(vec![n("1"), n("2")]);
    let b = Value::list(vec![n("3"), n("4")]);
    let expected = Value::list(vec![
        Value::list(vec![n("1"), n("3")]),
        Value::list(vec![n("2"), n("4")]),
    ]);
    let prefix = rt.get(env, "Function", SITE).unwrap();
    let mapper = rt.member(prefix, "map", SITE).unwrap();
    let result = rt
        .call(mapper, vec![f.clone(), a.clone(), b.clone()], SITE)
        .unwrap();
    assert!(result.equals(&expected));
    assert!(rt.get(env, "calls", SITE).unwrap().equals(&expected));
    rt.assign(env, "calls", Value::list(vec![]), SITE).unwrap();
    assert!(matches!(
        rt.method(f, "for_each", vec![a.clone(), b], SITE).unwrap(),
        Value::Void
    ));
    assert!(rt.get(env, "calls", SITE).unwrap().equals(&expected));
    assert!(a.equals(&Value::list(vec![n("1"), n("2")])));
}

#[test]
fn function_iteration_validates_all_lists_lengths_and_arities_even_when_empty() {
    fn unused(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        panic!("callback must not run")
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let one = Value::function(1, env, unused);
    let two = Value::function(2, env, unused);
    let empty = Value::list(vec![]);
    for name in ["map", "for_each"] {
        for (callback, args, message) in [
            (one.clone(), vec![], "expected at least 1 arguments"),
            (one.clone(), vec![empty.clone(), n("9")], "expected a list"),
            (
                one.clone(),
                vec![empty.clone(), Value::list(vec![n("1")])],
                "same length",
            ),
            (
                one.clone(),
                vec![empty.clone(), empty.clone()],
                "function accepting 2 arguments",
            ),
            (
                two.clone(),
                vec![empty.clone()],
                "function accepting 1 argument",
            ),
        ] {
            let error = rt.method(callback, name, args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
            assert!(error.message.contains(message), "{error}");
        }
        assert!(rt
            .method(two.clone(), name, vec![empty.clone(), empty.clone()], SITE)
            .is_ok());
    }
    let prefix = rt.get(env, "Function", SITE).unwrap();
    for name in ["map", "for_each"] {
        let function = rt.member(prefix.clone(), name, SITE).unwrap();
        assert!(rt.call(function.clone(), vec![two.clone()], SITE).is_err());
        let error = rt
            .call(function.clone(), vec![n("9"), empty.clone()], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("expected a function"));
        let error = rt
            .method(empty.clone(), "map", vec![function], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("function accepting 1 argument"));
    }
}

#[test]
fn function_iteration_checks_builtin_callback_arity_and_preserves_inner_failures() {
    fn fail(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        Err(Error::new("inner failure").at(Site {
            file: "callback.rhm",
            line: 7,
            column: 3,
        }))
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let a = Value::list(vec![n("1"), n("2")]);
    let b = Value::list(vec![n("3"), n("4")]);
    let math = rt.get(env, "math", SITE).unwrap();
    let sum = rt.member(math, "sum", SITE).unwrap();
    assert!(rt
        .method(sum, "map", vec![a.clone(), b.clone()], SITE)
        .unwrap()
        .equals(&Value::list(vec![n("4"), n("6")])));
    let char_prefix = rt.get(env, "Char", SITE).unwrap();
    let convert = rt.member(char_prefix, "from_int", SITE).unwrap();
    assert!(rt
        .method(
            convert,
            "map",
            vec![Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
    for name in ["map", "for_each"] {
        let error = rt
            .method(
                Value::function(2, env, fail),
                name,
                vec![a.clone(), b.clone()],
                SITE,
            )
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "callback.rhm:7:3: inner failure");
    }
    assert!(rt
        .call(Value::Builtin("math.sum"), vec![n("1")], SITE)
        .unwrap()
        .equals(&n("1")));
}

#[test]
fn list_sort_preserves_exactness_unicode_stability_and_original_values() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (input, expected) in [
        (
            Value::list(vec![
                n("9007199254740993"),
                n("9007199254740992.0"),
                n("1/3"),
                n("-2"),
            ]),
            "[-2, 1/3, 9007199254740992.0, 9007199254740993]",
        ),
        (
            Value::list(vec![
                Value::string("😀"),
                Value::string("λ"),
                Value::string(""),
                Value::string("A"),
            ]),
            "[\"\", \"A\", \"λ\", \"😀\"]",
        ),
        (
            Value::list(vec![Value::Char('😀'), Value::Char('A'), Value::Char('λ')]),
            "[Char\"A\", Char\"λ\", Char\"😀\"]",
        ),
        (Value::list(vec![]), "[]"),
        (Value::list(vec![Value::Bool(false)]), "[#false]"),
    ] {
        let original = input.to_string();
        let result = rt.method(input.clone(), "sort", vec![], SITE).unwrap();
        assert_eq!(result.to_string(), expected);
        assert_eq!(input.to_string(), original);
    }
    fn key(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        let calls = binary("+", rt.get(env, "calls", SITE)?, n("1"), SITE)?;
        rt.assign(env, "calls", calls, SITE)?;
        // Growing the environment arena must not invalidate any sort inputs.
        rt.scope(Some(env));
        Ok(Step::Return(binary(
            "<",
            index(args[0].clone(), n("0"), SITE)?,
            index(args[1].clone(), n("0"), SITE)?,
            SITE,
        )?))
    }
    let env = rt.scope(None);
    rt.declare(env, "calls", true);
    rt.initialize(env, "calls", n("0"));
    let input = Value::list(
        (0..4096)
            .rev()
            .map(|i| {
                Value::list(vec![
                    Value::Number(number::Number::integer(i % 17)),
                    Value::Number(number::Number::integer(i)),
                ])
            })
            .collect(),
    );
    let result = rt
        .method(
            input.clone(),
            "sort",
            vec![Value::function(2, env, key)],
            SITE,
        )
        .unwrap();
    // Equal-key rows keep their descending original order, including uneven runs.
    let mut expected = Vec::new();
    for key in 0..17 {
        for i in (0..4096).rev().filter(|i| i % 17 == key) {
            expected.push(Value::list(vec![
                Value::Number(number::Number::integer(key)),
                Value::Number(number::Number::integer(i)),
            ]));
        }
    }
    assert!(result.equals(&Value::list(expected)));
    assert!(
        binary("<=", rt.get(env, "calls", SITE).unwrap(), n("49152"), SITE)
            .unwrap()
            .truthy()
    );
    assert_eq!(
        index(index(input, n("0"), SITE).unwrap(), n("1"), SITE)
            .unwrap()
            .to_string(),
        "4095"
    );
}

#[test]
fn list_sort_validates_comparators_before_even_empty_or_singleton_inputs() {
    fn unused(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        panic!("comparator must not run")
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    for input in [Value::list(vec![]), Value::list(vec![n("1")])] {
        for callback in [
            n("9"),
            Value::function(1, env, unused),
            Value::function(3, env, unused),
            Value::Builtin("Char.from_int"),
        ] {
            let error = rt
                .method(input.clone(), "sort", vec![callback], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: expected a function accepting 2 arguments"
            );
        }
        for callback in [
            Value::function(2, env, unused),
            Value::function_with_defaults(1, 3, env, unused),
            Value::function_with_rest(0, env, unused),
            Value::Builtin("math.sum"),
        ] {
            assert!(rt
                .method(input.clone(), "sort", vec![callback], SITE)
                .unwrap()
                .equals(&input));
        }
    }
    assert!(rt
        .method(n("1"), "sort", vec![], SITE)
        .err()
        .unwrap()
        .message
        .contains("expected a list"));
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![n("1"), n("2")], SITE)
        .err()
        .unwrap()
        .message
        .contains("0 to 1"));
    for input in [
        Value::list(vec![Value::Bool(false), Value::Bool(true)]),
        Value::list(vec![n("1"), Value::string("a")]),
    ] {
        assert!(rt.method(input, "sort", vec![], SITE).is_err());
    }
}

#[test]
fn list_sort_stops_on_inner_errors_and_handles_inconsistent_comparators_without_panicking() {
    fn fail(rt: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        rt.call(Value::Builtin("print"), vec![Value::string("once")], SITE)?;
        Err(Error::new("comparison failed").at(Site {
            file: "sort-callback.rhm",
            line: 8,
            column: 4,
        }))
    }
    fn constant(rt: &mut Runtime<'_>, env: EnvId, _: Vec<Value>) -> Result<Step> {
        Ok(Step::Return(rt.get(env, "result", SITE)?))
    }
    let mut out = Vec::new();
    {
        let mut rt = Runtime::new(&mut out);
        let env = rt.scope(None);
        let input = Value::list(vec![n("3"), n("1"), n("2")]);
        let error = rt
            .method(
                input.clone(),
                "sort",
                vec![Value::function(2, env, fail)],
                SITE,
            )
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "sort-callback.rhm:8:4: comparison failed"
        );
        for value in [Value::Bool(false), Value::Bool(true), n("0"), Value::Void] {
            let scope = rt.scope(None);
            rt.bind(scope, "result", value.clone());
            let result = rt
                .method(
                    input.clone(),
                    "sort",
                    vec![Value::function(2, scope, constant)],
                    SITE,
                )
                .unwrap();
            // Inconsistent comparators have no specified ordering, but sorting
            // must still terminate and preserve every original element.
            let restored = rt.method(result.clone(), "sort", vec![], SITE).unwrap();
            assert_eq!(restored.to_string(), "[1, 2, 3]");
            if !value.truthy() {
                assert!(result.equals(&input));
            }
            assert_eq!(input.to_string(), "[3, 1, 2]");
        }
    }
    assert_eq!(out, b"once");
}

#[test]
fn unary_numeric_rounding_preserves_exact_rationals_and_rounds_halves_to_even() {
    use number::Number;
    for (input, expected) in [
        ("-7/2", ["-4", "-3", "-4", "-3"]),
        ("-5/2", ["-3", "-2", "-2", "-2"]),
        ("-3/2", ["-2", "-1", "-2", "-1"]),
        ("-1/2", ["-1", "0", "0", "0"]),
        ("-1/3", ["-1", "0", "0", "0"]),
        ("0", ["0", "0", "0", "0"]),
        ("1/3", ["0", "1", "0", "0"]),
        ("1/2", ["0", "1", "0", "0"]),
        ("3/2", ["1", "2", "2", "1"]),
        ("5/2", ["2", "3", "2", "2"]),
        ("7/2", ["3", "4", "4", "3"]),
        (
            "9007199254740995/2",
            [
                "4503599627370497",
                "4503599627370498",
                "4503599627370498",
                "4503599627370497",
            ],
        ),
        (
            "-9007199254740995/2",
            [
                "-4503599627370498",
                "-4503599627370497",
                "-4503599627370498",
                "-4503599627370497",
            ],
        ),
        (
            "1000000000000000000000000000001/2",
            [
                "500000000000000000000000000000",
                "500000000000000000000000000001",
                "500000000000000000000000000000",
                "500000000000000000000000000000",
            ],
        ),
    ] {
        let input = Number::parse(input).unwrap();
        for (op, expected) in ["floor", "ceiling", "round", "truncate"]
            .into_iter()
            .zip(expected)
        {
            let result = input.unary_math(op).unwrap();
            assert!(matches!(&result, Number::Exact(_)));
            assert_eq!(result.to_string(), expected, "{op}({input})");
        }
    }
    for (input, expected) in [
        ("-5/3", "5/3"),
        ("5/3", "5/3"),
        ("0", "0"),
        (
            "-999999999999999999999999999999",
            "999999999999999999999999999999",
        ),
    ] {
        let result = Number::parse(input).unwrap().unary_math("abs").unwrap();
        assert!(matches!(&result, Number::Exact(_)));
        assert_eq!(result.to_string(), expected);
    }
    assert!(Number::integer(0).unary_math("unknown").is_err());
}

#[test]
fn unary_numeric_rounding_preserves_inexactness_signed_zero_and_nonfinite_values() {
    use number::Number;
    for (input, expected) in [
        ("-2.5", ["-3.0", "-2.0", "-2.0", "-2.0"]),
        ("-1.5", ["-2.0", "-1.0", "-2.0", "-1.0"]),
        ("-0.5", ["-1.0", "-0.0", "-0.0", "-0.0"]),
        ("0.5", ["0.0", "1.0", "0.0", "0.0"]),
        ("1.5", ["1.0", "2.0", "2.0", "1.0"]),
        ("2.5", ["2.0", "3.0", "2.0", "2.0"]),
    ] {
        for (op, expected) in ["floor", "ceiling", "round", "truncate"]
            .into_iter()
            .zip(expected)
        {
            let result = Number::parse(input).unwrap().unary_math(op).unwrap();
            assert!(matches!(&result, Number::Inexact(_)));
            assert_eq!(result.to_string(), expected, "{op}({input})");
        }
    }
    for op in ["abs", "floor", "ceiling", "round", "truncate"] {
        let Number::Inexact(zero) = Number::Inexact(-0.0).unary_math(op).unwrap() else {
            panic!()
        };
        assert_eq!(
            zero.to_bits(),
            if op == "abs" { 0.0_f64 } else { -0.0_f64 }.to_bits()
        );
        for input in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let Number::Inexact(result) = Number::Inexact(input).unary_math(op).unwrap() else {
                panic!()
            };
            if input.is_nan() {
                assert!(result.is_nan());
            } else {
                assert_eq!(result, if op == "abs" { input.abs() } else { input });
            }
        }
    }
}

#[test]
fn native_unary_numeric_functions_are_saved_unary_callbacks_with_source_located_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get(env, "math", SITE).unwrap();
    for (name, expected) in [
        ("abs", "3/2"),
        ("floor", "-2"),
        ("ceiling", "-1"),
        ("round", "-2"),
        ("truncate", "-1"),
        ("exact", "-3/2"),
        ("inexact", "-1.5"),
    ] {
        let function = rt.member(prefix.clone(), name, SITE).unwrap();
        assert!(rt
            .call(function.clone(), vec![n("-3/2")], SITE)
            .unwrap()
            .equals(&n(expected)));
        let mapped = rt
            .method(
                Value::list(vec![n("-3/2")]),
                "map",
                vec![function.clone()],
                SITE,
            )
            .unwrap();
        assert!(mapped.equals(&Value::list(vec![n(expected)])));
        assert!(rt
            .method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .is_ok());
        assert!(rt
            .method(
                function.clone(),
                "map",
                vec![Value::list(vec![]), Value::list(vec![])],
                SITE
            )
            .err()
            .unwrap()
            .message
            .contains("function accepting 2 arguments"));
        for args in [vec![], vec![n("1"), n("2")]] {
            let error = rt.call(function.clone(), args, SITE).err().unwrap();
            assert!(error
                .to_string()
                .starts_with("unit.rhm:3:7: expected 1 arguments"));
        }
        for input in [
            Value::Bool(false),
            Value::Char('1'),
            Value::string("1"),
            Value::list(vec![]),
        ] {
            let error = rt.call(function.clone(), vec![input], SITE).err().unwrap();
            assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
        }
    }
}

#[test]
fn composition_propagates_pre_arity_preserves_identity_and_integrates_with_callbacks() {
    fn collect(_: &mut Runtime<'_>, _: EnvId, args: Vec<Value>) -> Result<Step> {
        Ok(Step::Return(Value::list(args)))
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let post = Value::Builtin("List");
    for (pre, args) in [
        (Value::function(2, env, collect), vec![n("1"), n("2")]),
        (Value::function_with_defaults(0, 2, env, collect), vec![]),
        (
            Value::function_with_rest(1, env, collect),
            vec![n("1"), n("2"), n("3")],
        ),
    ] {
        let composed = rt.compose(post.clone(), pre.clone(), SITE).unwrap();
        assert!(composed.equals(&composed.clone()));
        assert!(!composed.equals(&rt.compose(post.clone(), pre, SITE).unwrap()));
        let result = rt.call(composed.clone(), args.clone(), SITE).unwrap();
        assert!(result.equals(&Value::list(vec![Value::list(args)])));
    }
    let composed = rt
        .compose(
            Value::Builtin("math.abs"),
            Value::Builtin("math.round"),
            SITE,
        )
        .unwrap();
    let result = rt
        .method(
            Value::list(vec![n("-3/2"), n("-1/2")]),
            "map",
            vec![composed.clone()],
            SITE,
        )
        .unwrap();
    assert!(result.equals(&Value::list(vec![n("2"), n("0")])));
    assert!(rt
        .method(composed, "map", vec![Value::list(vec![n("-3/2")])], SITE)
        .unwrap()
        .equals(&Value::list(vec![n("2")])));
    let binary = rt
        .compose(post, Value::function(2, env, collect), SITE)
        .unwrap();
    assert!(rt
        .method(Value::list(vec![]), "map", vec![binary.clone()], SITE)
        .err()
        .unwrap()
        .message
        .contains("function accepting 1 argument"));
    assert!(rt
        .call(binary, vec![n("1")], SITE)
        .err()
        .unwrap()
        .message
        .contains("expected 2 arguments; got 1"));
}

#[test]
fn composition_validates_operands_and_preserves_inner_failures_and_call_state() {
    fn unused(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        panic!("must not run")
    }
    fn fail(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        Err(Error::new("inner composition failure").at(Site {
            file: "inner-compose.rhm",
            line: 8,
            column: 2,
        }))
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    for (post, pre, message) in [
        (
            n("9"),
            Value::Builtin("List"),
            "compose expected a post function",
        ),
        (
            Value::function(2, env, unused),
            n("9"),
            "compose expected a pre function",
        ),
        (
            Value::function(2, env, unused),
            Value::Builtin("List"),
            "function accepting 1 argument",
        ),
    ] {
        let error = rt.compose(post, pre, SITE).err().unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        assert!(error.message.contains(message));
    }
    for (post, pre) in [
        (Value::Builtin("List"), Value::function(1, env, fail)),
        (Value::function(1, env, fail), Value::Builtin("List")),
    ] {
        let function = rt.compose(post, pre, SITE).unwrap();
        let error = rt.call(function, vec![n("1")], SITE).err().unwrap();
        assert_eq!(
            error.to_string(),
            "inner-compose.rhm:8:2: inner composition failure"
        );
    }
    assert!(rt
        .call(Value::Builtin("math.abs"), vec![n("-2")], SITE)
        .unwrap()
        .equals(&n("2")));
}

#[test]
fn composition_arena_handles_growth_long_post_chains_and_bounded_pre_nesting() {
    fn identity(_: &mut Runtime<'_>, _: EnvId, mut args: Vec<Value>) -> Result<Step> {
        Ok(Step::Return(args.remove(0)))
    }
    fn grow(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        for _ in 0..1000 {
            rt.compose(
                Value::Builtin("List"),
                Value::function(1, env, identity),
                SITE,
            )?;
        }
        Ok(Step::Return(args[0].clone()))
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let id = Value::function(1, env, identity);
    let growing = rt
        .compose(id.clone(), Value::function(1, env, grow), SITE)
        .unwrap();
    assert!(rt
        .call(growing, vec![n("7")], SITE)
        .unwrap()
        .equals(&n("7")));
    let mut post_chain = id.clone();
    for _ in 0..10000 {
        post_chain = rt.compose(post_chain, id.clone(), SITE).unwrap();
    }
    assert!(rt
        .call(post_chain, vec![n("7")], SITE)
        .unwrap()
        .equals(&n("7")));
    let mut pre_chain = id.clone();
    for _ in 0..300 {
        pre_chain = rt.compose(id.clone(), pre_chain, SITE).unwrap();
    }
    let error = rt.call(pre_chain, vec![n("7")], SITE).err().unwrap();
    assert!(error.message.contains("non-tail call depth limit"));
    assert!(rt.call(id, vec![n("8")], SITE).unwrap().equals(&n("8")));
    // Runtime teardown drops arena handles rather than recursively dropping an
    // ownership chain through the 10,000 composed functions.
}

#[test]
fn string_order_is_scalar_lexicographic_without_normalization_or_case_folding() {
    for (a, b) in [
        ("", "\0"),
        ("a", "aa"),
        ("A", "a"),
        ("e\u{301}", "é"),
        ("文", "😀"),
        ("\u{e000}", "\u{10000}"),
        ("😀", "\u{10ffff}"),
    ] {
        for (op, forward, reverse, equal) in [
            ("<", true, false, false),
            ("<=", true, false, true),
            (">", false, true, false),
            (">=", false, true, true),
        ] {
            for (left, right, expected) in [(a, b, forward), (b, a, reverse), (a, a, equal)] {
                assert!(
                    binary(op, Value::string(left), Value::string(right), SITE)
                        .unwrap()
                        .equals(&Value::Bool(expected)),
                    "{left:?} {op} {right:?}"
                );
            }
        }
    }
}

#[test]
fn string_order_rejects_mixed_types_in_both_directions_with_source_location() {
    for other in [
        n("1"),
        Value::Char('a'),
        Value::Bool(false),
        Value::Void,
        Value::list(vec![]),
    ] {
        for (left, right) in [
            (Value::string("a"), other.clone()),
            (other, Value::string("a")),
        ] {
            for op in ["<", "<=", ">", ">="] {
                let error = binary(op, left.clone(), right.clone(), SITE).err().unwrap();
                assert_eq!(
                    error.to_string(),
                    "unit.rhm:3:7: comparison expected two numbers, two characters, or two strings"
                );
            }
        }
    }
}

#[test]
fn numeric_extrema_preserve_exact_values_and_apply_inexact_contagion_during_the_fold() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (name, args, expected) in [
        ("math.min", vec![n("7")], n("7")),
        ("math.max", vec![n("7/3")], n("7/3")),
        ("math.min", vec![n("5/3"), n("-7/3"), n("1/2")], n("-7/3")),
        (
            "math.max",
            vec![n("9007199254740992"), n("9007199254740993")],
            n("9007199254740993"),
        ),
        ("math.min", vec![n("1"), n("2.0")], n("1.0")),
        ("math.max", vec![n("2"), n("1.0")], n("2.0")),
        (
            "math.max",
            vec![n("9007199254740993"), n("9007199254740992.0")],
            n("9007199254740992.0"),
        ),
    ] {
        assert!(rt
            .call(Value::Builtin(name), args, SITE)
            .unwrap()
            .equals(&expected));
    }
    let denominator = format!("1{}", "0".repeat(400));
    let tiny = n(&format!("-1/{denominator}"));
    for (args, expected) in [
        (vec![tiny.clone(), n("0"), n("1.0")], n("-0.0")),
        (vec![tiny.clone(), n("1.0"), n("0")], n("0.0")),
        (vec![n("1.0"), tiny, n("0")], n("0.0")),
    ] {
        assert!(rt
            .call(Value::Builtin("math.min"), args, SITE)
            .unwrap()
            .equals(&expected));
    }
    for name in ["math.min", "math.max"] {
        for (a, b) in [
            ("-0.0", "0.0"),
            ("0.0", "-0.0"),
            ("0", "-0.0"),
            ("-0.0", "0"),
        ] {
            let expected = if b == "0" { n("0.0") } else { n(b) };
            assert!(rt
                .call(Value::Builtin(name), vec![n(a), n(b)], SITE)
                .unwrap()
                .equals(&expected));
        }
        let tiny = n(&format!("-1/{denominator}"));
        assert!(rt
            .call(Value::Builtin(name), vec![tiny, n("0.0")], SITE)
            .unwrap()
            .equals(&n("0.0")));
        for position in 0..3 {
            let mut args = vec![n("1"), n("2"), n("3")];
            args[position] = Value::Number(number::Number::Inexact(f64::NAN));
            assert_eq!(
                rt.call(Value::Builtin(name), args, SITE)
                    .unwrap()
                    .to_string(),
                "#nan"
            );
        }
    }
}

#[test]
fn numeric_extrema_validate_arity_types_and_callback_metadata_even_for_empty_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for name in ["math.min", "math.max"] {
        let f = Value::Builtin(name);
        assert!(rt
            .call(f.clone(), vec![], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("unit.rhm:3:7: expected at least 1 arguments; got 0"));
        for args in [
            vec![Value::Bool(false)],
            vec![
                Value::Number(number::Number::Inexact(f64::NAN)),
                Value::string("bad"),
            ],
            vec![n("1"), Value::Char('a')],
        ] {
            assert_eq!(
                rt.call(f.clone(), args, SITE).err().unwrap().to_string(),
                "unit.rhm:3:7: expected a number"
            );
        }
        assert!(rt
            .method(Value::list(vec![]), "map", vec![f.clone()], SITE)
            .is_ok());
        assert!(rt
            .method(Value::list(vec![]), "sort", vec![f.clone()], SITE)
            .is_ok());
        assert!(rt.compose(Value::Builtin("List"), f.clone(), SITE).is_ok());
        assert!(rt.compose(f.clone(), Value::Builtin("List"), SITE).is_ok());
    }
}

#[test]
fn special_real_literal_parsing_round_trips_and_keeps_ieee_arithmetic_and_equality() {
    for (literal, expected) in [
        ("#inf", f64::INFINITY),
        ("#neginf", f64::NEG_INFINITY),
        ("#nan", f64::NAN),
    ] {
        let value = Value::number(literal).unwrap();
        assert!(value.equals(&Value::Number(number::Number::Inexact(expected))));
        assert_eq!(value.to_string(), literal);
        assert!(Value::number(&value.to_string()).unwrap().equals(&value));
        for operator in ["<", "<=", ">", ">="] {
            assert!(binary(operator, n("#nan"), value.clone(), SITE)
                .unwrap()
                .equals(&Value::Bool(false)));
            assert!(binary(operator, value.clone(), n("#nan"), SITE)
                .unwrap()
                .equals(&Value::Bool(false)));
        }
    }
    assert!(unary("-", n("#inf"), SITE).unwrap().equals(&n("#neginf")));
    assert!(unary("-", n("#neginf"), SITE).unwrap().equals(&n("#inf")));
    assert!(op("+", "#inf", "#neginf").equals(&n("#nan")));
    assert!(op("/", "1", "#inf").equals(&n("0.0")));
    assert!(op("/", "1", "#neginf").equals(&n("-0.0")));
    assert!(op("*", "0", "#inf").equals(&n("0")));
    assert!(op("*", "0.0", "#inf").equals(&n("#nan")));
    for source in ["#i_nf", "#n_an", "#Inf", "#infinity", "#nan0", "-#inf"] {
        assert!(Value::number(source).is_err(), "{source}");
    }
}

#[test]
fn unbounded_range_cursors_are_lazy_exact_independent_and_accept_positive_steps() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let r = rt
        .call(Value::Builtin("Range.from"), vec![n("-2")], SITE)
        .unwrap();
    let same = rt
        .call(Value::Builtin("Range.from"), vec![n("-2")], SITE)
        .unwrap();
    assert!(r.equals(&same));
    assert!(!r.equals(&op("..", "-2", "100")));
    assert_eq!(r.to_string(), "-2 ..");
    assert!(rt
        .method(r.clone(), "is_empty", vec![], SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
    for (x, expected) in [
        ("-3", false),
        ("-2", true),
        ("1000000000000000000000000000000", true),
    ] {
        assert!(rt
            .method(r.clone(), "contains", vec![n(x)], SITE)
            .unwrap()
            .equals(&Value::Bool(expected)));
    }
    let seq = rt.method(r.clone(), "to_sequence", vec![], SITE).unwrap();
    let mut a = iteration_sequence(seq.clone(), SITE).unwrap();
    let mut b = iteration_sequence(seq, SITE).unwrap();
    assert!(a.next().unwrap().equals(&n("-2")));
    assert!(a.next().unwrap().equals(&n("-1")));
    assert!(b.next().unwrap().equals(&n("-2")));
    let step = n("1000000000000000000000000000000");
    let seq = rt.method(r, "step_by", vec![step.clone()], SITE).unwrap();
    let xs: Vec<_> = iteration_sequence(seq, SITE).unwrap().take(3).collect();
    assert_eq!(xs.len(), 3);
    assert!(xs[0].equals(&n("-2")));
    assert!(xs[1].equals(&binary("+", n("-2"), step.clone(), SITE).unwrap()));
    assert!(xs[2].equals(&binary("+", xs[1].clone(), step, SITE).unwrap()));
}

#[test]
fn unbounded_ranges_are_not_listable_but_slice_to_the_collection_end() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (start, expected) in [("0", "a😀文"), ("1", "😀文"), ("3", "")] {
        let r = rt
            .call(Value::Builtin("Range.from"), vec![n(start)], SITE)
            .unwrap();
        assert!(rt
            .method(Value::string("a😀文"), "substring", vec![r.clone()], SITE)
            .unwrap()
            .equals(&Value::string(expected)));
        let error = rt.method(r.clone(), "to_list", vec![], SITE).err().unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: unbounded range is not listable"
        );
        let mut args = vec![n("9")];
        assert_eq!(
            splice_arguments(&mut args, r, SITE)
                .unwrap_err()
                .to_string(),
            "unit.rhm:3:7: unbounded range is not listable"
        );
        assert_eq!(args.len(), 1);
    }
    let r = rt
        .call(Value::Builtin("Range.from"), vec![n("1")], SITE)
        .unwrap();
    assert!(rt
        .method(
            Value::list(vec![n("1"), n("2"), n("3")]),
            "sublist",
            vec![r],
            SITE
        )
        .unwrap()
        .equals(&Value::list(vec![n("2"), n("3")])));
    for start in ["-1", "4", "1000000000000000000000000000000"] {
        let r = rt
            .call(Value::Builtin("Range.from"), vec![n(start)], SITE)
            .unwrap();
        assert!(rt
            .method(Value::string("a😀文"), "substring", vec![r.clone()], SITE)
            .is_err());
        assert!(rt
            .method(Value::list(vec![]), "sublist", vec![r], SITE)
            .is_err());
    }
}

#[test]
fn unbounded_range_constructor_validates_contracts_and_has_unary_callback_metadata() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let f = Value::Builtin("Range.from");
    for args in [vec![], vec![n("1"), n("2")]] {
        assert!(rt
            .call(f.clone(), args, SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("expected 1 arguments"));
    }
    for start in [n("1.0"), n("1/2"), n("#inf"), Value::Bool(false)] {
        assert_eq!(
            rt.call(f.clone(), vec![start], SITE)
                .err()
                .unwrap()
                .to_string(),
            "unit.rhm:3:7: range expected an exact integer"
        );
    }
    assert!(rt
        .method(Value::list(vec![]), "map", vec![f.clone()], SITE)
        .is_ok());
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![f], SITE)
        .is_err());
    let r = rt
        .call(Value::Builtin("Range.from"), vec![n("0")], SITE)
        .unwrap();
    for step in [n("0"), n("-1"), n("1.0"), n("1/2")] {
        assert!(rt.method(r.clone(), "step_by", vec![step], SITE).is_err());
    }
    assert!(rt
        .method(r, "to_list", vec![n("1")], SITE)
        .err()
        .unwrap()
        .to_string()
        .contains("expected 0 arguments"));
}

#[test]
fn range_inspection_preserves_exact_endpoints_and_reports_infinity_only_when_unbounded() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let huge = "100000000000000000000000000000000000000000000000000";
    for (range, start, end, included) in [
        (op("..", "-3", "-3"), n("-3"), n("-3"), false),
        (op("..=", "-3", "-3"), n("-3"), n("-3"), true),
        (op("..=", "0", huge), n("0"), n(huge), true),
        (
            rt.call(Value::Builtin("Range.from"), vec![n(huge)], SITE)
                .unwrap(),
            n(huge),
            n("#inf"),
            false,
        ),
    ] {
        for (method, expected) in [
            ("start", start),
            ("end", end),
            ("includes_start", Value::Bool(true)),
            ("includes_end", Value::Bool(included)),
        ] {
            assert!(
                rt.method(range.clone(), method, vec![], SITE)
                    .unwrap()
                    .equals(&expected),
                "{method}"
            );
        }
        for method in [
            "start",
            "end",
            "includes_start",
            "includes_end",
            "canonicalize",
        ] {
            let error = rt
                .method(range.clone(), method, vec![n("0")], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: expected 0 arguments; got 1"
            );
        }
    }
}

#[test]
fn range_canonicalization_preserves_integer_membership_slices_and_shared_canonical_values() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (source, expected) in [
        (op("..", "-2", "-2"), op("..", "-2", "-2")),
        (op("..=", "-2", "-2"), op("..", "-2", "-1")),
        (op("..=", "-2", "1"), op("..", "-2", "2")),
        (
            op(
                "..=",
                "9999999999999999999999999999999999999999",
                "9999999999999999999999999999999999999999",
            ),
            op(
                "..",
                "9999999999999999999999999999999999999999",
                "10000000000000000000000000000000000000000",
            ),
        ),
    ] {
        let before = source.to_string();
        let canonical = rt
            .method(source.clone(), "canonicalize", vec![], SITE)
            .unwrap();
        assert!(canonical.equals(&expected));
        assert_eq!(source.to_string(), before);
        assert!(rt
            .method(source.clone(), "to_list", vec![], SITE)
            .unwrap()
            .equals(
                &rt.method(canonical.clone(), "to_list", vec![], SITE)
                    .unwrap()
            ));
        for value in ["-3", "-2", "-1", "0", "1", "2"] {
            assert!(rt
                .method(source.clone(), "contains", vec![n(value)], SITE)
                .unwrap()
                .equals(
                    &rt.method(canonical.clone(), "contains", vec![n(value)], SITE)
                        .unwrap()
                ));
        }
        let again = rt
            .method(canonical.clone(), "canonicalize", vec![], SITE)
            .unwrap();
        let (Value::Range(a), Value::Range(b)) = (&canonical, &again) else {
            panic!()
        };
        assert!(std::rc::Rc::ptr_eq(a, b));
    }
    let unbounded = rt
        .call(Value::Builtin("Range.from"), vec![n("-1")], SITE)
        .unwrap();
    let canonical = rt
        .method(unbounded.clone(), "canonicalize", vec![], SITE)
        .unwrap();
    let (Value::Range(a), Value::Range(b)) = (&unbounded, &canonical) else {
        panic!()
    };
    assert!(std::rc::Rc::ptr_eq(a, b));
    let values: Vec<_> = iteration_sequence(canonical.clone(), SITE)
        .unwrap()
        .take(3)
        .collect();
    assert!(Value::list(values).equals(&Value::list(vec![n("-1"), n("0"), n("1")])));
    assert!(rt.method(canonical, "to_list", vec![], SITE).is_err());
    let canonical = rt
        .method(op("..=", "1", "2"), "canonicalize", vec![], SITE)
        .unwrap();
    assert!(rt
        .method(Value::string("a😀文z"), "substring", vec![canonical], SITE)
        .unwrap()
        .equals(&Value::string("😀文")));
}

#[test]
fn list_membership_and_removal_use_structural_equality_and_preserve_source_storage() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let xs = Value::list(vec![n("1"), n("2"), n("3"), n("2")]);
    for (target, found, index, removed) in [
        (
            n("2"),
            true,
            n("1"),
            Value::list(vec![n("1"), n("3"), n("2")]),
        ),
        (
            n("1"),
            true,
            n("0"),
            Value::list(vec![n("2"), n("3"), n("2")]),
        ),
        (n("2.0"), false, Value::Bool(false), xs.clone()),
        (n("9"), false, Value::Bool(false), xs.clone()),
    ] {
        assert!(rt
            .method(xs.clone(), "contains", vec![target.clone()], SITE)
            .unwrap()
            .equals(&Value::Bool(found)));
        assert!(rt
            .method(xs.clone(), "index", vec![target.clone()], SITE)
            .unwrap()
            .equals(&index));
        let result = rt.method(xs.clone(), "remove", vec![target], SITE).unwrap();
        assert!(result.equals(&removed));
        assert!(xs.equals(&Value::list(vec![n("1"), n("2"), n("3"), n("2")])));
        if !found {
            let (Value::List(a), Value::List(b)) = (&xs, &result) else {
                panic!()
            };
            assert!(std::rc::Rc::ptr_eq(a, b));
        }
    }
    let nested = Value::list(vec![
        Value::list(vec![Value::Bool(false)]),
        Value::Bool(false),
    ]);
    assert!(rt
        .method(
            nested.clone(),
            "index",
            vec![Value::list(vec![Value::Bool(false)])],
            SITE
        )
        .unwrap()
        .equals(&n("0")));
    assert!(rt
        .method(nested, "contains", vec![Value::Bool(false)], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(
            Value::string("a😀文"),
            "contains",
            vec![Value::string("😀")],
            SITE
        )
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(op("..=", "1", "3"), "contains", vec![n("3")], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
}

#[test]
fn list_search_comparators_receive_target_first_stop_early_and_keep_inner_errors() {
    fn compare(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        let calls = rt.get(env, "calls", SITE)?;
        let calls = rt.method(calls, "add", vec![Value::list(args.clone())], SITE)?;
        rt.assign(env, "calls", calls, SITE)?;
        Ok(Step::Return(binary(
            "<",
            args[0].clone(),
            args[1].clone(),
            SITE,
        )?))
    }
    fn fail(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        Err(Error::new("comparison failed").at(Site {
            file: "equality.rhm",
            line: 8,
            column: 4,
        }))
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    rt.declare(env, "calls", true);
    rt.initialize(env, "calls", Value::list(vec![]));
    let predicate = Value::function(2, env, compare);
    let xs = Value::list(vec![n("1"), n("3"), n("9")]);
    for (method, expected) in [("index", n("1")), ("contains", Value::Bool(true))] {
        rt.assign(env, "calls", Value::list(vec![]), SITE).unwrap();
        assert!(rt
            .method(xs.clone(), method, vec![n("2"), predicate.clone()], SITE)
            .unwrap()
            .equals(&expected));
        assert!(rt
            .get(env, "calls", SITE)
            .unwrap()
            .equals(&Value::list(vec![
                Value::list(vec![n("2"), n("1")]),
                Value::list(vec![n("2"), n("3")])
            ])));
        assert!(rt
            .method(
                xs.clone(),
                method,
                vec![n("2"), Value::Builtin("List")],
                SITE
            )
            .unwrap()
            .equals(&if method == "index" {
                n("0")
            } else {
                Value::Bool(true)
            }));
        let error = rt
            .method(
                xs.clone(),
                method,
                vec![n("2"), Value::function(2, env, fail)],
                SITE,
            )
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "equality.rhm:8:4: comparison failed");
    }
}

#[test]
fn list_membership_validates_empty_receiver_callback_and_method_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for method in ["contains", "index"] {
        for xs in [Value::list(vec![]), Value::list(vec![n("1")])] {
            for args in [vec![], vec![n("1"), Value::Builtin("List"), n("2")]] {
                let error = rt.method(xs.clone(), method, args, SITE).err().unwrap();
                assert!(error
                    .to_string()
                    .starts_with("unit.rhm:3:7: expected 1 to 2 arguments"));
            }
            for callback in [n("2"), Value::Builtin("to_string")] {
                let error = rt
                    .method(xs.clone(), method, vec![n("1"), callback], SITE)
                    .err()
                    .unwrap();
                assert_eq!(
                    error.to_string(),
                    "unit.rhm:3:7: expected a function accepting 2 arguments"
                );
            }
        }
        assert!(rt
            .method(
                Value::list(vec![]),
                method,
                vec![n("1"), Value::Builtin("List")],
                SITE
            )
            .unwrap()
            .equals(&Value::Bool(false)));
    }
    for args in [vec![], vec![n("1"), n("2")]] {
        assert!(rt
            .method(Value::list(vec![]), "remove", args, SITE)
            .is_err());
    }
    assert!(rt.method(n("1"), "index", vec![n("1")], SITE).is_err());
    assert!(rt.method(n("1"), "remove", vec![n("1")], SITE).is_err());
}

#[test]
fn string_constructors_preserve_scalars_and_are_saved_native_callbacks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get(env, "String", SITE).unwrap();
    let make = rt.member(prefix.clone(), "make", SITE).unwrap();
    let from_list = rt.member(prefix, "from_list", SITE).unwrap();
    let chars = Value::list(vec![
        Value::Char('a'),
        Value::Char('😀'),
        Value::Char('\0'),
        Value::Char('\u{10FFFF}'),
    ]);
    assert!(rt
        .call(from_list.clone(), vec![chars.clone()], SITE)
        .unwrap()
        .equals(&Value::string("a😀\0\u{10FFFF}")));
    assert!(chars.equals(&Value::list(vec![
        Value::Char('a'),
        Value::Char('😀'),
        Value::Char('\0'),
        Value::Char('\u{10FFFF}')
    ])));
    for (count, c, expected) in [("0", '😀', ""), ("2/1", '😀', "😀😀"), ("2", '\0', "\0\0")]
    {
        assert!(rt
            .call(make.clone(), vec![n(count), Value::Char(c)], SITE)
            .unwrap()
            .equals(&Value::string(expected)));
    }
    assert!(rt
        .method(
            Value::list(vec![chars]),
            "map",
            vec![from_list.clone()],
            SITE
        )
        .unwrap()
        .equals(&Value::list(vec![Value::string("a😀\0\u{10FFFF}")])));
    assert!(rt
        .method(Value::list(vec![]), "map", vec![make.clone()], SITE)
        .is_err());
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![make], SITE)
        .is_ok());
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![from_list], SITE)
        .is_err());
    rt.declare(env, "String", false);
    rt.initialize(env, "String", n("42"));
    assert!(rt.get(env, "String", SITE).unwrap().equals(&n("42")));
}

#[test]
fn string_constructors_reject_invalid_types_arity_counts_and_oversized_byte_lengths() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let make = Value::Builtin("String.make");
    let from_list = Value::Builtin("String.from_list");
    for args in [vec![], vec![n("1")], vec![n("1"), Value::Char('a'), n("2")]] {
        assert!(rt.call(make.clone(), args, SITE).is_err());
    }
    for args in [vec![], vec![Value::list(vec![]), n("2")]] {
        assert!(rt.call(from_list.clone(), args, SITE).is_err());
    }
    for count in [
        "-1",
        "1/2",
        "2.0",
        "#inf",
        "#nan",
        "1000000000000000000000000000000000000",
    ] {
        let error = rt
            .call(make.clone(), vec![n(count), Value::Char('a')], SITE)
            .err()
            .unwrap();
        assert!(
            error.to_string().starts_with("unit.rhm:3:7:"),
            "{count}: {error}"
        );
    }
    for bad in [Value::string("a"), n("65"), Value::Bool(false)] {
        assert_eq!(
            rt.call(make.clone(), vec![n("0"), bad.clone()], SITE)
                .err()
                .unwrap()
                .to_string(),
            "unit.rhm:3:7: String.make expected a character"
        );
        assert_eq!(
            rt.call(
                from_list.clone(),
                vec![Value::list(vec![Value::Char('a'), bad])],
                SITE
            )
            .err()
            .unwrap()
            .to_string(),
            "unit.rhm:3:7: String.from_list expected a list of characters"
        );
    }
    assert!(rt
        .call(from_list, vec![Value::string("abc")], SITE)
        .is_err());
    for (count, c) in [
        ("16777217", 'a'),
        ("4194305", '😀'),
        ("18446744073709551615", '😀'),
    ] {
        let error = rt
            .call(make.clone(), vec![n(count), Value::Char(c)], SITE)
            .err()
            .unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        if count != "18446744073709551615" || usize::BITS == 64 {
            assert!(error.message.contains("16777216 UTF-8 bytes"));
        }
    }
}

#[test]
fn string_make_accepts_the_exact_utf8_byte_budget_without_splitting_scalars() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let result = rt
        .call(
            Value::Builtin("String.make"),
            vec![n("4194304"), Value::Char('😀')],
            SITE,
        )
        .unwrap();
    let Value::String(text) = result else {
        panic!()
    };
    assert_eq!(text.len(), 16 * 1024 * 1024);
    assert_eq!(text.chars().count(), 4_194_304);
    assert!(text.chars().all(|c| c == '😀'));
}

#[test]
fn membership_operators_match_list_equality_and_negate_boolean_results() {
    let rows = [
        (n("1"), Value::list(vec![n("1")]), true),
        (n("1.0"), Value::list(vec![n("1")]), false),
        (n("#nan"), Value::list(vec![n("#nan")]), true),
        (n("0.0"), Value::list(vec![n("-0.0")]), false),
        (
            Value::Bool(false),
            Value::list(vec![Value::Bool(false)]),
            true,
        ),
        (
            Value::list(vec![n("1")]),
            Value::list(vec![Value::list(vec![n("1")])]),
            true,
        ),
        (
            Value::Char('😀'),
            Value::list(vec![Value::string("😀")]),
            false,
        ),
        (
            Value::Builtin("List"),
            Value::list(vec![Value::Builtin("List")]),
            true,
        ),
        (n("1"), Value::list(vec![]), false),
    ];
    for (value, list, expected) in rows {
        for (op, expected) in [("in", expected), ("!in", !expected)] {
            assert!(binary(op, value.clone(), list.clone(), SITE)
                .unwrap()
                .equals(&Value::Bool(expected)));
        }
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let xs = Value::list(vec![n("1"), n("2"), n("3")]);
    for target in [n("2"), n("4")] {
        assert!(binary("in", target.clone(), xs.clone(), SITE)
            .unwrap()
            .equals(
                &rt.method(xs.clone(), "contains", vec![target], SITE)
                    .unwrap()
            ));
    }
    assert!(xs.equals(&Value::list(vec![n("1"), n("2"), n("3")])));
}

#[test]
fn membership_operators_test_ranges_without_enumerating_or_narrowing_bounds() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let huge = "100000000000000000000000000000000000000000000000000";
    let unbounded = rt
        .call(Value::Builtin("Range.from"), vec![n("-1")], SITE)
        .unwrap();
    for (value, range, expected) in [
        (n("-2"), op("..=", "-2", "2"), true),
        (n("2"), op("..", "-2", "2"), false),
        (n("0"), op("..", "0", "0"), false),
        (n("0"), op("..=", "0", "0"), true),
        (n("2/1"), op("..=", "0", "2"), true),
        (n(huge), op("..", "0", huge), false),
        (n(huge), unbounded.clone(), true),
        (n("-2"), unbounded.clone(), false),
    ] {
        assert!(binary("in", value.clone(), range.clone(), SITE)
            .unwrap()
            .equals(&Value::Bool(expected)));
        assert!(binary("!in", value, range, SITE)
            .unwrap()
            .equals(&Value::Bool(!expected)));
    }
    for value in [n("2.0"), n("1/2"), n("#inf"), Value::Bool(false)] {
        for operator in ["in", "!in"] {
            assert_eq!(
                binary(operator, value.clone(), unbounded.clone(), SITE)
                    .err()
                    .unwrap()
                    .to_string(),
                "unit.rhm:3:7: range expected an exact integer"
            );
        }
    }
}

#[test]
fn membership_operators_reject_strings_sequences_and_other_noncontainers() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let seq = rt
        .method(op("..", "0", "3"), "to_sequence", vec![], SITE)
        .unwrap();
    for container in [
        Value::string("abc"),
        n("3"),
        Value::Bool(false),
        seq,
        Value::module_bindings(vec![]),
    ] {
        for operator in ["in", "!in"] {
            assert_eq!(
                binary(operator, n("1"), container.clone(), SITE)
                    .err()
                    .unwrap()
                    .to_string(),
                "unit.rhm:3:7: membership expected a list or range on the right"
            );
        }
    }
}

#[test]
fn numeric_conversions_recover_binary_rationals_and_round_trip_finite_float_boundaries() {
    use rhombus_rust_runtime::number::Number;
    assert!(Number::parse("0.1")
        .unwrap()
        .to_exact()
        .unwrap()
        .equals(&Number::parse("3602879701896397/36028797018963968").unwrap()));
    for source in ["0", "-3/7", "123456789012345678901234567890123456789/17"] {
        let input = Number::parse(source).unwrap();
        assert!(input.to_exact().unwrap().equals(&input));
    }
    // Exercise both signs, subnormals, normal/subnormal boundary, maximum finite,
    // and representative significands. Conversion must preserve every binary bit
    // except that exact arithmetic has only one zero.
    for bits in [
        0,
        1,
        2,
        0x000f_ffff_ffff_ffff,
        0x0010_0000_0000_0000,
        0x3fb9_9999_9999_999a,
        0x3ff0_0000_0000_0001,
        0x7fef_ffff_ffff_ffff,
    ] {
        for sign in [0, 1 << 63] {
            let input = f64::from_bits(bits | sign);
            let exact = Number::Inexact(input).to_exact().unwrap();
            assert!(matches!(exact, Number::Exact(_)));
            let expected = if input == 0.0 { 0 } else { input.to_bits() };
            assert_eq!(exact.as_f64().to_bits(), expected);
        }
    }
    for input in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        assert_eq!(
            Number::Inexact(input).to_exact().unwrap_err().message,
            "math.exact expected a finite real number"
        );
    }
}

#[test]
fn numeric_conversions_round_exact_ratios_and_preserve_existing_inexact_values() {
    use rhombus_rust_runtime::number::Number;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (input, expected) in [
        ("1/3".to_owned(), 1.0 / 3.0),
        ("9007199254740993".to_owned(), 9007199254740992.0),
        ("9007199254740995".to_owned(), 9007199254740996.0),
        (format!("1{}", "0".repeat(400)), f64::INFINITY),
        (format!("-1/1{}", "0".repeat(400)), -0.0),
        (
            format!("1{}1/3{}1", "0".repeat(399), "0".repeat(399)),
            1.0 / 3.0,
        ),
    ] {
        let result = rt
            .call(Value::Builtin("math.inexact"), vec![n(&input)], SITE)
            .unwrap();
        assert!(
            result.equals(&Value::Number(Number::Inexact(expected))),
            "{input}: {result}"
        );
    }
    for bits in [
        0,
        1 << 63,
        1,
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        0x7ff8_1234_5678_9abc,
    ] {
        let result = rt
            .call(
                Value::Builtin("math.inexact"),
                vec![Value::Number(Number::Inexact(f64::from_bits(bits)))],
                SITE,
            )
            .unwrap();
        let Value::Number(Number::Inexact(result)) = result else {
            panic!()
        };
        assert_eq!(result.to_bits(), bits);
    }
}

#[test]
fn string_join_handles_empty_fields_unicode_optional_separator_and_native_callback_arities() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get(env, "String", SITE).unwrap();
    let join = rt.member(prefix, "join", SITE).unwrap();
    for (parts, separator, expected) in [
        (vec![], None, ""),
        (vec!["λ😀"], None, "λ😀"),
        (vec!["Hello", "World"], None, "Hello World"),
        (vec!["", "", "a", ""], Some("-"), "--a-"),
        (vec!["a\u{301}", "😀", "\0"], Some("λ"), "a\u{301}λ😀λ\0"),
        (vec!["ab", "cd"], Some(""), "abcd"),
    ] {
        let mut args = vec![Value::list(parts.into_iter().map(Value::string).collect())];
        if let Some(separator) = separator {
            args.push(Value::string(separator));
        }
        let result = rt.call(join.clone(), args, SITE).unwrap();
        assert!(result.equals(&Value::string(expected)));
    }
    for args in [
        vec![n("1")],
        vec![Value::list(vec![Value::string("a"), n("2")])],
        vec![Value::list(vec![]), n("3")],
        vec![],
        vec![Value::list(vec![]), Value::string(""), Value::string("")],
    ] {
        assert!(rt
            .call(join.clone(), args, SITE)
            .err()
            .unwrap()
            .to_string()
            .starts_with("unit.rhm:3:7:"));
    }
    let mapped = rt
        .method(
            Value::list(vec![Value::list(vec![
                Value::string("a"),
                Value::string("b"),
            ])]),
            "map",
            vec![join.clone()],
            SITE,
        )
        .unwrap();
    assert!(mapped.equals(&Value::list(vec![Value::string("a b")])));
    // Its optional separator makes join a valid two-argument callback as well.
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![join], SITE)
        .is_ok());
}

#[test]
fn literal_string_replace_changes_only_first_match_and_keeps_replacement_metacharacters_literal() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (text, from, to, expected) in [
        ("aaaa", "aa", "x", "xaa"),
        ("aaa", "aa", "λ", "λa"),
        ("λ😀λ", "λ", "\0", "\0😀λ"),
        ("a\u{301}a", "a", "$1\\1", "$1\\1\u{301}a"),
        ("abc", "b", "", "ac"),
        ("", "", "😀", "😀"),
        ("λ😀", "", "x", "xλ😀"),
        ("abc", "missing", "x", "abc"),
    ] {
        let receiver = Value::string(text);
        let result = rt
            .method(
                receiver.clone(),
                "replace",
                vec![Value::string(from), Value::string(to)],
                SITE,
            )
            .unwrap();
        assert!(result.equals(&Value::string(expected)));
        assert!(receiver.equals(&Value::string(text)));
        let function_result = rt
            .call(
                Value::Builtin("String.replace"),
                vec![receiver, Value::string(from), Value::string(to)],
                SITE,
            )
            .unwrap();
        assert!(function_result.equals(&result));
    }
    for args in [
        vec![],
        vec![Value::string("x")],
        vec![n("0"), Value::string("x")],
        vec![Value::string("missing"), n("1")],
    ] {
        let error = rt
            .method(Value::string("abc"), "replace", args, SITE)
            .err()
            .unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
    assert!(rt
        .call(
            Value::Builtin("String.replace"),
            vec![n("1"), n("2"), n("3")],
            SITE
        )
        .is_err());
    assert!(rt
        .method(
            Value::list(vec![]),
            "map",
            vec![Value::Builtin("String.replace")],
            SITE
        )
        .err()
        .unwrap()
        .message
        .contains("function accepting 1 argument"));
}

#[test]
fn string_join_and_replace_check_the_utf8_result_budget_before_copying() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let boundary = Value::string(&"😀".repeat(4_194_304));
    let parts = Value::list(vec![boundary.clone()]);
    assert!(rt
        .call(Value::Builtin("String.join"), vec![parts.clone()], SITE)
        .unwrap()
        .equals(&boundary));
    for args in [
        vec![
            Value::list(vec![boundary.clone(), Value::string("x")]),
            Value::string(""),
        ],
        vec![
            Value::list(vec![Value::string(""), Value::string("")]),
            Value::string(&"x".repeat(16 * 1024 * 1024 + 1)),
        ],
    ] {
        assert!(rt
            .call(Value::Builtin("String.join"), args, SITE)
            .err()
            .unwrap()
            .message
            .contains("16777216 UTF-8 bytes"));
    }
    assert!(rt
        .method(
            boundary.clone(),
            "replace",
            vec![Value::string("😀"), Value::string("aaaa")],
            SITE
        )
        .unwrap()
        .equals(&Value::string(&format!("aaaa{}", "😀".repeat(4_194_303)))));
    assert!(rt
        .method(
            boundary,
            "replace",
            vec![Value::string(""), Value::string("x")],
            SITE
        )
        .err()
        .unwrap()
        .message
        .contains("16777216 UTF-8 bytes"));
}

#[test]
fn symbols_and_keywords_preserve_kind_unicode_content_and_name_equality() {
    for name in [
        "apple", "", "a b", "λ😀", "e\u{301}", "\0", "a|b", "~name", "1",
    ] {
        let symbol = Value::symbol(name);
        let keyword = Value::keyword(name);
        assert!(symbol.equals(&Value::symbol(name)));
        assert!(keyword.equals(&Value::keyword(name)));
        assert!(!symbol.equals(&keyword));
        assert!(!symbol.equals(&Value::string(name)));
        assert!(!keyword.equals(&Value::string(name)));
        assert_eq!(symbol.to_string(), name);
        assert_eq!(keyword.to_string(), name);
        assert!(symbol.truthy());
        assert!(keyword.truthy());
    }
    assert!(!Value::symbol("é").equals(&Value::symbol("e\u{301}")));
    assert_eq!(
        Value::list(vec![Value::symbol("apple"), Value::keyword("key")]).to_string(),
        "[#'apple, #'~key]"
    );
    assert_eq!(
        Value::list(vec![Value::symbol("a b"), Value::keyword("a|b")]).to_string(),
        "[#'#{|a b|}, #'~#{|a\\|b|}]"
    );
    assert!(
        binary("+&", Value::keyword("key"), Value::string("!"), SITE)
            .unwrap()
            .equals(&Value::string("key!"))
    );
    assert!(binary(
        "in",
        Value::symbol("a"),
        Value::list(vec![Value::keyword("a"), Value::symbol("a")]),
        SITE
    )
    .unwrap()
    .equals(&Value::Bool(true)));
}

#[test]
fn symbols_and_keywords_compare_lexically_only_with_their_own_kind() {
    for make in [Value::symbol, Value::keyword] {
        for (left, right) in [("", "a"), ("a", "b"), ("z", "λ"), ("λ", "😀")] {
            for (op, expected) in [("<", true), ("<=", true), (">", false), (">=", false)] {
                assert!(binary(op, make(left), make(right), SITE)
                    .unwrap()
                    .equals(&Value::Bool(expected)));
            }
            assert!(binary("<=", make(left), make(left), SITE)
                .unwrap()
                .equals(&Value::Bool(true)));
        }
    }
    for (left, right) in [
        (Value::symbol("a"), Value::keyword("a")),
        (Value::symbol("a"), Value::string("a")),
        (n("1"), Value::keyword("a")),
        (Value::Char('a'), Value::symbol("a")),
    ] {
        assert_eq!(
            binary("<", left, right, SITE).err().unwrap().to_string(),
            "unit.rhm:3:7: comparison expected two symbols or two keywords of the same kind"
        );
    }
}

#[test]
fn symbol_and_keyword_conversions_are_saved_unary_callbacks_with_located_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for (prefix, member, input, expected) in [
        (
            "Symbol",
            "from_string",
            Value::string("λ😀"),
            Value::symbol("λ😀"),
        ),
        (
            "Keyword",
            "from_string",
            Value::string("λ😀"),
            Value::keyword("λ😀"),
        ),
        (
            "Keyword",
            "from_symbol",
            Value::symbol("λ😀"),
            Value::keyword("λ😀"),
        ),
    ] {
        let namespace = rt.get(env, prefix, SITE).unwrap();
        let function = rt.member(namespace, member, SITE).unwrap();
        assert!(rt
            .call(function.clone(), vec![input.clone()], SITE)
            .unwrap()
            .equals(&expected));
        assert!(rt
            .method(
                Value::list(vec![input]),
                "map",
                vec![function.clone()],
                SITE
            )
            .unwrap()
            .equals(&Value::list(vec![expected])));
        assert!(rt
            .method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .is_ok());
        assert!(rt
            .method(Value::list(vec![]), "sort", vec![function.clone()], SITE)
            .err()
            .unwrap()
            .message
            .contains("function accepting 2 arguments"));
        for args in [
            vec![],
            vec![n("1")],
            vec![Value::Bool(false)],
            vec![n("1"), n("2")],
        ] {
            assert!(rt
                .call(function.clone(), args, SITE)
                .err()
                .unwrap()
                .to_string()
                .starts_with("unit.rhm:3:7:"));
        }
    }
    assert!(rt
        .call(
            Value::Builtin("Keyword.from_symbol"),
            vec![Value::keyword("a")],
            SITE
        )
        .is_err());
    assert!(rt
        .call(
            Value::Builtin("Symbol.from_string"),
            vec![Value::symbol("a")],
            SITE
        )
        .is_err());
}

#[test]
fn primitive_annotation_matrix_preserves_exactness_numeric_boundaries_and_truthiness() {
    let annotations = [
        "Any",
        "Never",
        "Boolean",
        "True",
        "False",
        "Number",
        "Real",
        "Rational",
        "Exact",
        "Inexact",
        "Int",
        "Nat",
        "Integral",
        "Flonum",
        "Char",
        "String",
        "Symbol",
        "Keyword",
        "List",
        "NonemptyList",
        "Function",
        "Range",
        "Void",
    ];
    for (value, expected) in [
        (
            n("0"),
            "Any True Number Real Rational Exact Int Nat Integral",
        ),
        (
            n("-3/1"),
            "Any True Number Real Rational Exact Int Integral",
        ),
        (n("1/3"), "Any True Number Real Rational Exact"),
        (
            n("-0.0"),
            "Any True Number Real Rational Inexact Integral Flonum",
        ),
        (n("1.5"), "Any True Number Real Rational Inexact Flonum"),
        (n("5e-324"), "Any True Number Real Rational Inexact Flonum"),
        (
            n("1e300"),
            "Any True Number Real Rational Inexact Integral Flonum",
        ),
        (n("#inf"), "Any True Number Real Inexact Flonum"),
        (n("#neginf"), "Any True Number Real Inexact Flonum"),
        (n("#nan"), "Any True Number Real Inexact Flonum"),
        (Value::Bool(false), "Any Boolean False"),
        (Value::Bool(true), "Any Boolean True"),
        (Value::Void, "Any True Void"),
        (Value::string(""), "Any True String"),
        (Value::Char('\0'), "Any True Char"),
        (Value::symbol(""), "Any True Symbol"),
        (Value::keyword(""), "Any True Keyword"),
        (Value::list(vec![]), "Any True List"),
        (
            Value::list(vec![Value::Bool(false)]),
            "Any True List NonemptyList",
        ),
        (
            Value::list(vec![Value::list(vec![])]),
            "Any True List NonemptyList",
        ),
        (Value::Builtin("List"), "Any True Function"),
        (
            binary("..", n("1"), n("3"), SITE).unwrap(),
            "Any True Range",
        ),
    ] {
        for annotation in annotations {
            assert_eq!(
                annotation_matches(&value, annotation).unwrap(),
                expected.split(' ').any(|a| a == annotation),
                "{value} is_a {annotation}"
            );
        }
    }
    let huge = n(&format!("1{}", "0".repeat(400)));
    assert!(annotation_matches(&huge, "Nat").unwrap());
    assert!(annotation_matches(&huge, "Int").unwrap());
    assert!(!annotation_matches(&huge, "Flonum").unwrap());
    assert!(annotation_matches(&huge, "Unknown").is_err());
}

#[test]
fn function_and_range_annotations_do_not_confuse_native_values_with_sequences_or_namespaces() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let id = Value::function(1, env, |_, _, mut args| Ok(Step::Return(args.remove(0))));
    assert!(annotation_matches(&id, "Function").unwrap());
    let composed = rt.compose(id.clone(), id, SITE).unwrap();
    assert!(annotation_matches(&composed, "Function").unwrap());
    let math = rt.get(env, "math", SITE).unwrap();
    assert!(!annotation_matches(&math, "Function").unwrap());
    let range = rt
        .call(Value::Builtin("Range.from"), vec![n("0")], SITE)
        .unwrap();
    assert!(annotation_matches(&range, "Range").unwrap());
    let sequence = rt.method(range, "to_sequence", vec![], SITE).unwrap();
    assert!(!annotation_matches(&sequence, "Range").unwrap());
    let sequence = rt
        .method(Value::string("abc"), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(!annotation_matches(&sequence, "String").unwrap());
}

#[test]
fn checked_annotations_return_original_storage_and_preserve_float_bits() {
    use std::rc::Rc;
    for original in [
        Value::string("λ😀"),
        Value::list(vec![n("1")]),
        Value::symbol("same"),
        Value::keyword("same"),
    ] {
        let annotation = match original {
            Value::String(_) => "String",
            Value::List(_) => "List",
            Value::Symbol(_) => "Symbol",
            _ => "Keyword",
        };
        let checked = check_annotation(original.clone(), annotation, SITE).unwrap();
        match (&original, &checked) {
            (Value::String(a), Value::String(b))
            | (Value::Symbol(a), Value::Symbol(b))
            | (Value::Keyword(a), Value::Keyword(b)) => assert!(Rc::ptr_eq(a, b)),
            (Value::List(a), Value::List(b)) => assert!(Rc::ptr_eq(a, b)),
            _ => panic!(),
        }
    }
    use rhombus_rust_runtime::number::Number;
    for bits in [
        0x8000000000000000,
        0x7ff8000000001234,
        0xfff0000000000000,
        1,
    ] {
        let checked = check_annotation(
            Value::Number(Number::Inexact(f64::from_bits(bits))),
            "Flonum",
            SITE,
        )
        .unwrap();
        let Value::Number(Number::Inexact(value)) = checked else {
            panic!()
        };
        assert_eq!(value.to_bits(), bits);
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let function = rt.get(env, "print", SITE).unwrap();
    let checked = check_annotation(function, "Function", SITE).unwrap();
    rt.call(checked, vec![Value::string("callable")], SITE)
        .unwrap();
    assert_eq!(output, b"callable");
}

#[test]
fn checked_annotations_use_predicate_semantics_and_source_located_failures() {
    assert!(check_annotation(n("1"), "Int", SITE)
        .unwrap()
        .equals(&n("1")));
    assert!(check_annotation(Value::Void, "True", SITE).is_ok());
    assert!(check_annotation(Value::Bool(false), "False", SITE).is_ok());
    for (value, annotation, expected) in [
        (
            n("1.0"),
            "Int",
            "annotation check failed: expected Int; given 1.0",
        ),
        (
            Value::string("wrong"),
            "Number",
            "annotation check failed: expected Number; given \"wrong\"",
        ),
        (
            Value::Void,
            "Never",
            "annotation check failed: expected Never; given #void",
        ),
        (
            n("1"),
            "Unknown",
            "unsupported primitive annotation Unknown",
        ),
    ] {
        let error = check_annotation(value, annotation, SITE).err().unwrap();
        assert_eq!(error.to_string(), format!("unit.rhm:3:7: {expected}"));
    }
}

#[test]
fn string_segmentation_preserves_literal_empty_fields_overlap_and_unicode() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (text, separator, expected) in [
        ("  a  ", " ", vec!["", "a", ""]),
        ("aaXaa", "a", vec!["", "X", ""]),
        ("aaa", "a", vec!["", ""]),
        ("aaaa", "aa", vec![]),
        ("ababa", "aba", vec![]),
        ("", "x", vec![]),
        ("", "", vec!["", ""]),
        ("λ😀", "", vec!["", "λ", "😀", ""]),
        ("λa\u{301}😀a\u{301}λ", "a\u{301}", vec!["λ", "😀", "λ"]),
        ("a.*b.*c", ".*", vec!["a", "b", "c"]),
        ("a\0b\0c", "\0", vec!["a", "b", "c"]),
    ] {
        let result = rt
            .call(
                Value::Builtin("String.split"),
                vec![Value::string(text), Value::string(separator)],
                SITE,
            )
            .unwrap();
        assert!(
            result.equals(&Value::list(
                expected.into_iter().map(Value::string).collect()
            )),
            "{text:?} {separator:?}: {result}"
        );
    }
    for (text, separator, expected) in [
        ("aaXaa", "a", "aXa"),
        ("ababa", "aba", ""),
        ("aaaa", "aa", ""),
        ("abc", "", "abc"),
        ("abc", "longer", "abc"),
        ("λ😀λ", "λ", "😀"),
        ("ax\n", "x", "ax\n"),
    ] {
        let result = rt
            .method(
                Value::string(text),
                "trim",
                vec![Value::string(separator)],
                SITE,
            )
            .unwrap();
        assert!(
            result.equals(&Value::string(expected)),
            "{text:?} {separator:?}: {result}"
        );
    }
}

#[test]
fn string_default_split_and_trim_use_distinct_public_ascii_whitespace_sets() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for scalar in (0..128).chain([
        0x85, 0xa0, 0x1680, 0x2000, 0x2007, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000, 0x301, 0x1f600,
    ]) {
        let c = char::from_u32(scalar).unwrap();
        // Unicode-only whitespace and combining characters must survive.
        let text = format!("{c}x{c}");
        let trimmed = rt
            .method(Value::string(&text), "trim", vec![], SITE)
            .unwrap();
        let split = rt
            .method(Value::string(&text), "split", vec![], SITE)
            .unwrap();
        let trim_space = matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c');
        let split_space = trim_space && c != '\x0b';
        assert!(
            trimmed.equals(&Value::string(if trim_space { "x" } else { &text })),
            "U+{scalar:04X}"
        );
        assert!(
            split.equals(&Value::list(vec![Value::string(if split_space {
                "x"
            } else {
                &text
            })])),
            "U+{scalar:04X}"
        );
    }
}

#[test]
fn string_segmentation_checks_optional_native_arities_types_and_result_limits() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["String.split", "String.trim"] {
        let (prefix, member) = name.split_once('.').unwrap();
        let namespace = rt.get(env, prefix, SITE).unwrap();
        let function = rt.member(namespace, member, SITE).unwrap();
        // An optional separator permits callbacks receiving either one or two
        // arguments, including empty inputs that do not invoke the callback.
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        rt.method(Value::list(vec![]), "sort", vec![function], SITE)
            .unwrap();
        for args in [
            vec![],
            vec![Value::string("x"), Value::string("x"), Value::string("x")],
            vec![n("1")],
            vec![Value::string(""), n("1")],
        ] {
            let error = rt.call(Value::Builtin(name), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
        let error = rt.method(n("1"), member, vec![], SITE).err().unwrap();
        assert!(error.message.contains("expected a string"));
        let error = rt
            .call(
                Value::Builtin(name),
                vec![Value::string(&"x".repeat(16 * 1024 * 1024 + 1))],
                SITE,
            )
            .err()
            .unwrap();
        assert!(error.message.contains("16777216 UTF-8 bytes"));
    }
    let fields = rt
        .method(
            Value::string(&"|".repeat(1_000_001)),
            "split",
            vec![Value::string("|")],
            SITE,
        )
        .unwrap();
    let Value::List(fields) = fields else {
        panic!()
    };
    assert_eq!(fields.len(), 1_000_000);
    drop(fields);
    let error = rt
        .method(
            Value::string(&"|".repeat(1_000_002)),
            "split",
            vec![Value::string("|")],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("1000000 fields"));
}

#[test]
fn rational_components_reduce_exact_fractions_without_rounding_large_integers() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (source, numerator, denominator) in [
        ("256/6", "128", "3"),
        ("-256/6", "-128", "3"),
        ("0", "0", "1"),
        ("-17", "-17", "1"),
        ("6/256", "3", "128"),
    ] {
        let value = n(source);
        let num = rt
            .call(Value::Builtin("math.numerator"), vec![value.clone()], SITE)
            .unwrap();
        let den = rt
            .call(
                Value::Builtin("math.denominator"),
                vec![value.clone()],
                SITE,
            )
            .unwrap();
        assert!(num.equals(&n(numerator)));
        assert!(den.equals(&n(denominator)));
        assert!(binary("/", num, den, SITE).unwrap().equals(&value));
    }
    let huge = format!("1{}", "0".repeat(400));
    for source in [huge.clone(), format!("{huge}/3"), format!("-1/{huge}")] {
        let value = n(&source);
        let num = rt
            .call(Value::Builtin("math.numerator"), vec![value.clone()], SITE)
            .unwrap();
        let den = rt
            .call(
                Value::Builtin("math.denominator"),
                vec![value.clone()],
                SITE,
            )
            .unwrap();
        assert!(binary("/", num, den, SITE).unwrap().equals(&value));
    }
}

#[test]
fn rational_components_preserve_float_exactness_zero_signs_and_subnormal_denominators() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (source, numerator, denominator) in [
        ("-0.0", "-0.0", "1.0"),
        ("0.0", "0.0", "1.0"),
        ("0.125", "1.0", "8.0"),
        ("-0.125", "-1.0", "8.0"),
        ("0.1", "3602879701896397.0", "36028797018963968.0"),
        ("-0.1", "-3602879701896397.0", "36028797018963968.0"),
        ("5e-324", "1.0", "#inf"),
        ("-5e-324", "-1.0", "#inf"),
        ("2.2250738585072014e-308", "1.0", "4.49423283715579e307"),
        ("1.1125369292536007e-308", "1.0", "8.98846567431158e307"),
        ("2.225073858507201e-308", "4503599627370495.0", "#inf"),
        ("1e300", "1e300", "1.0"),
        ("1.7976931348623157e308", "1.7976931348623157e308", "1.0"),
    ] {
        let num = rt
            .call(Value::Builtin("math.numerator"), vec![n(source)], SITE)
            .unwrap();
        let den = rt
            .call(Value::Builtin("math.denominator"), vec![n(source)], SITE)
            .unwrap();
        assert!(num.equals(&n(numerator)), "numerator({source}): {num}");
        assert!(den.equals(&n(denominator)), "denominator({source}): {den}");
    }
}

#[test]
fn rational_components_validate_non_finite_values_native_arities_and_callback_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let math = rt.get(env, "math", SITE).unwrap();
    for (member, name) in [
        ("numerator", "math.numerator"),
        ("denominator", "math.denominator"),
    ] {
        let function = rt.member(math.clone(), member, SITE).unwrap();
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        let error = rt
            .method(Value::list(vec![]), "sort", vec![function], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("function accepting 2 arguments"));
        for value in [n("#inf"), n("#neginf"), n("#nan")] {
            let error = rt
                .call(Value::Builtin(name), vec![value], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                format!("unit.rhm:3:7: {name} expected a finite rational number")
            );
        }
        for args in [
            vec![],
            vec![n("1"), n("2")],
            vec![Value::Bool(false)],
            vec![Value::string("1/3")],
        ] {
            let error = rt.call(Value::Builtin(name), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
    }
}

#[test]
fn rational_divisors_reduce_arbitrary_precision_fractions_without_narrowing() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (name, sources, expected) in [
        ("math.gcd", vec![], "0"),
        ("math.lcm", vec![], "1"),
        ("math.gcd", vec!["-18"], "18"),
        ("math.lcm", vec!["-18"], "18"),
        ("math.gcd", vec!["0", "0"], "0"),
        ("math.lcm", vec!["0", "0"], "0"),
        ("math.gcd", vec!["-18", "24", "30"], "6"),
        ("math.lcm", vec!["-18", "24", "30"], "360"),
        ("math.gcd", vec!["1/2", "1/3", "1/4"], "1/12"),
        ("math.lcm", vec!["1/2", "1/3", "1/4"], "1"),
        ("math.gcd", vec!["-2/3", "4/9"], "2/9"),
        ("math.lcm", vec!["-2/3", "4/9"], "4/3"),
    ] {
        let args = sources.iter().map(|s| n(s)).collect();
        let result = rt.call(Value::Builtin(name), args, SITE).unwrap();
        assert!(result.equals(&n(expected)), "{name}({sources:?}): {result}");
    }
    let huge = format!("1{}", "0".repeat(400));
    for (name, args, expected) in [
        (
            "math.gcd",
            vec![
                n(&format!("3{}", "0".repeat(400))),
                n(&format!("6{}", "0".repeat(400))),
            ],
            n(&format!("3{}", "0".repeat(400))),
        ),
        (
            "math.lcm",
            vec![n(&format!("3/{huge}")), n(&format!("6/{huge}"))],
            n(&format!("6/{huge}")),
        ),
        ("math.lcm", vec![n(&format!("1/{huge}")), n("0")], n("0")),
    ] {
        assert!(rt
            .call(Value::Builtin(name), args, SITE)
            .unwrap()
            .equals(&expected));
    }
}

#[test]
fn rational_divisors_preserve_float_contagion_zero_rules_and_exact_binary_reduction() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (name, sources, expected) in [
        ("math.gcd", vec!["6.0", "9"], "3.0"),
        ("math.lcm", vec!["6.0", "9"], "18.0"),
        ("math.gcd", vec!["0.1", "0.2"], "0.1"),
        ("math.lcm", vec!["0.1", "0.2"], "0.2"),
        ("math.gcd", vec!["1/2", "0.25"], "0.25"),
        ("math.lcm", vec!["1/2", "0.25"], "0.5"),
        ("math.gcd", vec!["-0.0"], "0.0"),
        ("math.lcm", vec!["-0.0"], "0.0"),
        ("math.gcd", vec!["0", "-0.0"], "0.0"),
        ("math.lcm", vec!["0", "2.5"], "0"),
        ("math.lcm", vec!["2.5", "0"], "0"),
        ("math.lcm", vec!["0", "-0.0", "2.5"], "0.0"),
        ("math.lcm", vec!["0.0", "2.5", "0"], "0.0"),
        // Native reduction keeps exact denominators even when the public
        // implementation overflows a floating intermediate and rejects them.
        ("math.gcd", vec!["5e-324", "1.0"], "5e-324"),
        ("math.lcm", vec!["5e-324", "1.0"], "1.0"),
        ("math.gcd", vec!["-5e-324", "0.0"], "5e-324"),
        ("math.lcm", vec!["-5e-324", "0.0"], "0.0"),
    ] {
        let result = rt
            .call(
                Value::Builtin(name),
                sources.iter().map(|s| n(s)).collect(),
                SITE,
            )
            .unwrap();
        assert!(result.equals(&n(expected)), "{name}({sources:?}): {result}");
    }
    // The exact result's numerator and denominator must not be converted
    // separately to floats (both are larger than the float exponent range).
    let denominator = format!("1{}", "0".repeat(400));
    let large = n(&format!("{denominator}1/{denominator}"));
    let result = rt
        .call(Value::Builtin("math.gcd"), vec![large, n("0.0")], SITE)
        .unwrap();
    assert!(result.equals(&n("10.0")));
    let a = n("1.7976931348623157e308");
    let result = rt
        .call(Value::Builtin("math.lcm"), vec![a, n("3")], SITE)
        .unwrap();
    assert!(result.equals(&n("#inf")));
}

#[test]
fn rational_divisors_validate_all_inputs_even_after_zero_and_accept_variadic_callbacks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let math = rt.get(env, "math", SITE).unwrap();
    for (member, name) in [("gcd", "math.gcd"), ("lcm", "math.lcm")] {
        let function = rt.member(math.clone(), member, SITE).unwrap();
        for method in ["map", "sort"] {
            rt.method(Value::list(vec![]), method, vec![function.clone()], SITE)
                .unwrap();
        }
        for value in [n("#inf"), n("#neginf"), n("#nan")] {
            let error = rt
                .call(Value::Builtin(name), vec![n("0"), value], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                format!("unit.rhm:3:7: {name} expected a finite rational number")
            );
        }
        for value in [
            Value::Bool(false),
            Value::string("1/3"),
            Value::list(vec![]),
        ] {
            let error = rt
                .call(Value::Builtin(name), vec![n("0"), value], SITE)
                .err()
                .unwrap();
            assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
        }
    }
}

#[test]
fn result_annotation_checks_preserve_storage_float_bits_and_exactness() {
    use std::rc::Rc;
    for (original, annotation) in [
        (Value::string("λ😀"), "String"),
        (Value::symbol("hello"), "Symbol"),
        (Value::keyword("hello"), "Keyword"),
        (Value::list(vec![n("1")]), "List"),
    ] {
        let checked = check_result_annotation(original.clone(), annotation, SITE).unwrap();
        match (&original, &checked) {
            (Value::String(a), Value::String(b))
            | (Value::Symbol(a), Value::Symbol(b))
            | (Value::Keyword(a), Value::Keyword(b)) => assert!(Rc::ptr_eq(a, b)),
            (Value::List(a), Value::List(b)) => assert!(Rc::ptr_eq(a, b)),
            _ => panic!(),
        }
    }
    for bits in [
        0.0f64.to_bits(),
        (-0.0f64).to_bits(),
        0x7ff8_0000_0000_0042,
        f64::INFINITY.to_bits(),
    ] {
        let value = Value::Number(rhombus_rust_runtime::number::Number::Inexact(
            f64::from_bits(bits),
        ));
        let checked = check_result_annotation(value, "Flonum", SITE).unwrap();
        let Value::Number(rhombus_rust_runtime::number::Number::Inexact(value)) = checked else {
            panic!()
        };
        assert_eq!(value.to_bits(), bits);
    }
    assert!(check_result_annotation(n("1/3"), "Exact", SITE)
        .unwrap()
        .equals(&n("1/3")));
    assert!(check_result_annotation(n("1.0"), "Integral", SITE)
        .unwrap()
        .equals(&n("1.0")));
    assert!(check_result_annotation(Value::Void, "Any", SITE)
        .unwrap()
        .equals(&Value::Void));
}

#[test]
fn result_annotation_failures_distinguish_result_context_and_preserve_the_annotation_site() {
    for (value, annotation, shown) in [
        (n("1.0"), "Int", "1.0"),
        (Value::Bool(false), "True", "#false"),
        (Value::Void, "Never", "#void"),
        (Value::string("wrong"), "Number", "\"wrong\""),
    ] {
        let error = check_result_annotation(value, annotation, SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), format!("unit.rhm:3:7: function result annotation failed: expected {annotation}; given {shown}"));
    }
    let error = check_result_annotation(n("1"), "Missing", SITE)
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unit.rhm:3:7: unsupported primitive annotation Missing"
    );
}

const CHARACTER_FUNCTIONS: &[(&str, &str)] = &[
    ("is_alphabetic", "Char.is_alphabetic"),
    ("is_lowercase", "Char.is_lowercase"),
    ("is_uppercase", "Char.is_uppercase"),
    ("is_numeric", "Char.is_numeric"),
    ("is_whitespace", "Char.is_whitespace"),
    ("is_blank", "Char.is_blank"),
    ("to_int", "Char.to_int"),
    ("utf8_length", "Char.utf8_length"),
];

#[test]
fn character_properties_classify_ascii_and_match_receiver_namespace_function_results() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for scalar in 0..128u8 {
        let c = scalar as char;
        let expected = [
            c.is_ascii_alphabetic(),
            c.is_ascii_lowercase(),
            c.is_ascii_uppercase(),
            c.is_ascii_digit(),
            matches!(scalar, 9..=13 | 32),
            matches!(scalar, 9 | 32),
        ];
        for ((member, function), expected) in CHARACTER_FUNCTIONS.iter().take(6).zip(expected) {
            let receiver = rt.method(Value::Char(c), member, vec![], SITE).unwrap();
            let qualified = rt
                .call(Value::Builtin(function), vec![Value::Char(c)], SITE)
                .unwrap();
            assert!(
                receiver.equals(&Value::Bool(expected)),
                "U+{scalar:04X}.{member}: {receiver}"
            );
            assert!(qualified.equals(&receiver));
        }
    }
}

#[test]
fn character_properties_cover_unicode_letters_numbers_combining_marks_and_horizontal_whitespace() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    // Alphabetic, lowercase, uppercase, numeric, whitespace, blank.
    for (c, expected) in [
        ('λ', [true, true, false, false, false, false]),
        ('Λ', [true, false, true, false, false, false]),
        ('ª', [true, true, false, false, false, false]),
        ('Ⅷ', [true, false, true, true, false, false]),
        ('²', [false, false, false, true, false, false]),
        ('四', [true, false, false, true, false, false]),
        ('\u{0345}', [true, true, false, false, false, false]),
        ('\u{0301}', [false; 6]),
        ('😀', [false; 6]),
        ('\u{0085}', [false, false, false, false, true, false]),
        ('\u{2028}', [false, false, false, false, true, false]),
        ('\u{2029}', [false, false, false, false, true, false]),
        ('\u{200b}', [false; 6]),
        ('\u{180e}', [false; 6]),
        ('\u{10ffff}', [false; 6]),
    ] {
        for ((member, function), expected) in CHARACTER_FUNCTIONS.iter().take(6).zip(expected) {
            let actual = rt.method(Value::Char(c), member, vec![], SITE).unwrap();
            assert!(
                actual.equals(&Value::Bool(expected)),
                "U+{:04X}.{member}: {actual}",
                c as u32
            );
            assert!(rt
                .call(Value::Builtin(function), vec![Value::Char(c)], SITE)
                .unwrap()
                .equals(&actual));
        }
    }
    let blanks = [
        0x9, 0x20, 0xa0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2007,
        0x2008, 0x2009, 0x200a, 0x202f, 0x205f, 0x3000,
    ];
    for scalar in blanks.into_iter().chain([
        0xa, 0xb, 0xc, 0xd, 0x85, 0x180e, 0x200b, 0x2028, 0x2029, 0xfeff,
    ]) {
        let c = char::from_u32(scalar).unwrap();
        let actual = rt.method(Value::Char(c), "is_blank", vec![], SITE).unwrap();
        assert!(
            actual.equals(&Value::Bool(blanks.contains(&scalar))),
            "U+{scalar:04X}: {actual}"
        );
    }
}

#[test]
fn character_scalar_conversions_and_utf8_lengths_preserve_string_dispatch() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (scalar, bytes) in [
        (0, 1),
        (0x7f, 1),
        (0x80, 2),
        (0x7ff, 2),
        (0x800, 3),
        (0xd7ff, 3),
        (0xe000, 3),
        (0xffff, 3),
        (0x10000, 4),
        (0x10ffff, 4),
    ] {
        let c = char::from_u32(scalar).unwrap();
        for (member, function, expected) in [
            ("to_int", "Char.to_int", n(&scalar.to_string())),
            ("utf8_length", "Char.utf8_length", n(&bytes.to_string())),
        ] {
            assert!(rt
                .method(Value::Char(c), member, vec![], SITE)
                .unwrap()
                .equals(&expected));
            assert!(rt
                .call(Value::Builtin(function), vec![Value::Char(c)], SITE)
                .unwrap()
                .equals(&expected));
        }
    }
    assert!(rt
        .method(Value::string("λ😀"), "utf8_length", vec![], SITE)
        .unwrap()
        .equals(&n("6")));
    assert!(rt
        .method(Value::string(""), "utf8_length", vec![], SITE)
        .unwrap()
        .equals(&n("0")));
}

#[test]
fn character_functions_validate_receivers_arities_and_empty_callback_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Char", SITE).unwrap();
    for (member, name) in CHARACTER_FUNCTIONS {
        let function = rt.member(namespace.clone(), member, SITE).unwrap();
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        let error = rt
            .method(Value::list(vec![]), "sort", vec![function], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("function accepting 2 arguments"));
        for args in [vec![], vec![Value::Char('a'), Value::Char('b')]] {
            let error = rt.call(Value::Builtin(name), args, SITE).err().unwrap();
            assert!(error
                .to_string()
                .starts_with("unit.rhm:3:7: expected 1 arguments; got"));
        }
        for value in [
            n("97"),
            Value::string("a"),
            Value::Bool(false),
            Value::list(vec![]),
        ] {
            let error = rt
                .call(Value::Builtin(name), vec![value], SITE)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                format!("unit.rhm:3:7: {member} expected a character")
            );
        }
        let error = rt
            .method(Value::Char('a'), member, vec![n("1")], SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: expected 0 arguments; got 1"
        );
    }
}

#[test]
fn string_namespace_functions_match_receiver_results_on_unicode_scalar_boundaries() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    let text = Value::string("aλ😀z");
    for (member, args, expected) in [
        ("length", vec![], n("4")),
        ("get", vec![n("2")], Value::Char('😀')),
        ("append", vec![Value::string("!")], Value::string("aλ😀z!")),
        ("substring", vec![n("1"), n("3")], Value::string("λ😀")),
        (
            "substring",
            vec![binary("..=", n("1"), n("2"), SITE).unwrap()],
            Value::string("λ😀"),
        ),
        ("slice", vec![n("-3"), n("-1")], Value::string("λ😀")),
        ("slice", vec![n("-2")], Value::string("😀z")),
        ("find", vec![Value::string("😀")], n("2")),
        ("contains", vec![Value::string("λ😀")], Value::Bool(true)),
        ("starts_with", vec![Value::string("aλ")], Value::Bool(true)),
        ("ends_with", vec![Value::string("z")], Value::Bool(true)),
        ("utf8_length", vec![n("1"), n("3")], n("6")),
        (
            "to_list",
            vec![],
            Value::list(vec![
                Value::Char('a'),
                Value::Char('λ'),
                Value::Char('😀'),
                Value::Char('z'),
            ]),
        ),
    ] {
        let function = rt.member(namespace.clone(), member, SITE).unwrap();
        let mut arguments = vec![text.clone()];
        arguments.extend(args.clone());
        let native = rt.call(function, arguments, SITE).unwrap();
        let method = rt.method(text.clone(), member, args, SITE).unwrap();
        assert!(native.equals(&expected), "{member}: {native}");
        assert!(method.equals(&expected), "{member}: {method}");
    }
    let function = rt.member(namespace, "to_sequence", SITE).unwrap();
    let sequence = rt.call(function, vec![text.clone()], SITE).unwrap();
    for _ in 0..2 {
        let values = Value::list(
            iteration_sequence(sequence.clone(), SITE)
                .unwrap()
                .collect(),
        );
        assert!(values.equals(&rt.method(text.clone(), "to_list", vec![], SITE).unwrap()));
    }
    for (text, scalar) in [
        ("\0", '\0'),
        ("\u{10ffff}", '\u{10ffff}'),
        ("e\u{301}", 'e'),
    ] {
        let expected = Value::Char(scalar);
        assert!(rt
            .call(
                Value::Builtin("String.get"),
                vec![Value::string(text), n("0")],
                SITE
            )
            .unwrap()
            .equals(&expected));
        assert!(index(Value::string(text), n("0"), SITE)
            .unwrap()
            .equals(&expected));
    }
}

const STRING_SELECTOR_FUNCTIONS: &[(&str, &str, usize, Option<usize>)] = &[
    ("length", "String.length", 1, Some(1)),
    ("get", "String.get", 2, Some(2)),
    ("append", "String.append", 0, None),
    ("substring", "String.substring", 2, Some(3)),
    ("slice", "String.slice", 2, Some(3)),
    ("find", "String.find", 2, Some(2)),
    ("contains", "String.contains", 2, Some(2)),
    ("starts_with", "String.starts_with", 2, Some(2)),
    ("ends_with", "String.ends_with", 2, Some(2)),
    ("utf8_length", "String.utf8_length", 1, Some(3)),
    ("to_list", "String.to_list", 1, Some(1)),
    ("to_sequence", "String.to_sequence", 1, Some(1)),
];

#[test]
fn string_namespace_function_arities_cover_empty_callbacks_and_variadic_composition() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    for &(member, name, required, maximum) in STRING_SELECTOR_FUNCTIONS {
        let function = rt.member(namespace.clone(), member, SITE).unwrap();
        assert!(function.equals(&Value::Builtin(name)));
        for count in 1..=4 {
            let mut arguments = vec![function.clone()];
            arguments.extend((0..count).map(|_| Value::list(vec![])));
            let result = rt.call(Value::Builtin("Function.map"), arguments, SITE);
            let accepts = required <= count && maximum.is_none_or(|n| count <= n);
            assert_eq!(result.is_ok(), accepts, "{name}: {count}");
            if let Err(error) = result {
                assert!(error.message.contains("function accepting"));
            }
        }
        if required != 0 {
            let error = rt.call(function.clone(), vec![], SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7: expected"));
        }
        if let Some(maximum) = maximum {
            let error = rt
                .call(function, vec![Value::Void; maximum + 1], SITE)
                .err()
                .unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7: expected"));
        }
    }
    let append = Value::Builtin("String.append");
    assert!(rt
        .call(append.clone(), vec![], SITE)
        .unwrap()
        .equals(&Value::string("")));
    let composed = rt
        .compose(Value::Builtin("String.length"), append, SITE)
        .unwrap();
    assert!(rt
        .call(composed.clone(), vec![], SITE)
        .unwrap()
        .equals(&n("0")));
    assert!(rt
        .call(
            composed,
            vec![Value::string("λ"), Value::string("😀")],
            SITE
        )
        .unwrap()
        .equals(&n("2")));
}

#[test]
fn string_namespace_functions_keep_string_contracts_and_existing_list_char_dispatch() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for &(_, name, required, _) in STRING_SELECTOR_FUNCTIONS {
        let mut arguments = vec![Value::Bool(false)];
        arguments.extend((1..required).map(|_| n("0")));
        let error = rt
            .call(Value::Builtin(name), arguments, SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: expected a string",
            "{name}"
        );
    }
    for (name, arguments, expected) in [
        (
            "String.get",
            vec![Value::string("λ"), n("1")],
            "string index out of range",
        ),
        (
            "String.substring",
            vec![Value::string("aλ"), n("0"), n("3")],
            "string index out of range",
        ),
        (
            "String.find",
            vec![Value::string("λ"), Value::Char('λ')],
            "expected a string",
        ),
        (
            "String.append",
            vec![Value::string("a"), n("1")],
            "expected a string",
        ),
    ] {
        let error = rt
            .call(Value::Builtin(name), arguments, SITE)
            .err()
            .unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        assert!(error.message.contains(expected), "{name}: {error}");
    }
    let list = Value::list(vec![n("10"), n("20")]);
    assert!(rt
        .method(list.clone(), "length", vec![], SITE)
        .unwrap()
        .equals(&n("2")));
    assert!(rt
        .method(list, "get", vec![n("1")], SITE)
        .unwrap()
        .equals(&n("20")));
    assert!(rt
        .method(Value::Char('😀'), "utf8_length", vec![], SITE)
        .unwrap()
        .equals(&n("4")));
    let error = index(Value::string("λ"), n("1"), SITE).err().unwrap();
    assert_eq!(error.to_string(), "unit.rhm:3:7: string index out of range");
}

#[test]
fn expt_function_shares_operator_exactness_domains_and_resource_limits() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let math = rt.get(env, "math", SITE).unwrap();
    let power = rt.member(math, "expt", SITE).unwrap();
    for (base, exponent, expected) in [
        ("2", "100", "1267650600228229401496703205376"),
        ("2/3", "-3", "27/8"),
        ("0", "0", "1"),
        ("9.0", "0.5", "3.0"),
        ("-0.0", "3", "-0.0"),
        ("0.0", "-1", "#inf"),
        ("#nan", "2.0", "#nan"),
    ] {
        let actual = rt
            .call(power.clone(), vec![n(base), n(exponent)], SITE)
            .unwrap();
        assert!(actual.equals(&n(expected)), "{base} ** {exponent}");
    }
    for (base, exponent, message) in [
        ("0", "-1", "division by zero"),
        (
            "4",
            "1/2",
            "exact fractional exponents are not implemented yet",
        ),
        (
            "-1.0",
            "0.5",
            "complex exponent results are not implemented yet",
        ),
        (
            "2",
            "1000001",
            "exact exponent exceeds the current native resource limit (1000000)",
        ),
    ] {
        let error = rt
            .call(power.clone(), vec![n(base), n(exponent)], SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), format!("unit.rhm:3:7: {message}"));
    }
    for args in [
        vec![],
        vec![n("2")],
        vec![n("2"), n("3"), n("4")],
        vec![Value::Bool(false), n("2")],
        vec![n("2"), Value::Bool(false)],
    ] {
        assert!(rt.call(power.clone(), args, SITE).is_err());
    }
}

#[test]
fn expt_callback_contract_checks_two_arguments_even_for_empty_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    rt.call(
        Value::Builtin("Function.map"),
        vec![
            Value::Builtin("math.expt"),
            Value::list(vec![]),
            Value::list(vec![]),
        ],
        SITE,
    )
    .unwrap();
    let error = rt
        .method(
            Value::list(vec![]),
            "map",
            vec![Value::Builtin("math.expt")],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("function accepting 1 argument"));
}

#[test]
fn string_case_conversions_preserve_unicode_expansions_and_context() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    for (method, name) in [("upcase", "String.upcase"), ("downcase", "String.downcase")] {
        let function = rt.member(namespace.clone(), method, SITE).unwrap();
        for (source, upper, lower) in [
            ("", "", ""),
            ("Straße ﬃ", "STRASSE FFI", "straße ﬃ"),
            ("İIıi", "İIII", "i\u{307}iıi"),
            ("ΟΣ", "ΟΣ", "ος"),
            ("ΟΣΑ", "ΟΣΑ", "οσα"),
            ("Σ", "Σ", "σ"),
            ("AΣ\u{301}", "AΣ\u{301}", "aς\u{301}"),
            ("AΣ\u{301}B", "AΣ\u{301}B", "aσ\u{301}b"),
            (
                "a\u{301} 世界 😀\0",
                "A\u{301} 世界 😀\0",
                "a\u{301} 世界 😀\0",
            ),
        ] {
            let expected = Value::string(if method == "upcase" { upper } else { lower });
            let actual = rt
                .call(function.clone(), vec![Value::string(source)], SITE)
                .unwrap();
            assert!(actual.equals(&expected), "{name}({source:?})");
            let actual = rt
                .method(Value::string(source), method, vec![], SITE)
                .unwrap();
            assert!(actual.equals(&expected), "receiver {method}({source:?})");
        }
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        let error = rt
            .method(Value::list(vec![]), "sort", vec![function], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("function accepting 2 arguments"));
    }
}

#[test]
fn string_case_conversions_validate_arities_receivers_and_result_budgets() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (method, name) in [("upcase", "String.upcase"), ("downcase", "String.downcase")] {
        for args in [
            vec![],
            vec![Value::string("a"), Value::string("b")],
            vec![n("1")],
            vec![Value::Char('a')],
        ] {
            let error = rt.call(Value::Builtin(name), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
        assert!(rt.method(n("1"), method, vec![], SITE).is_err());
        assert!(rt
            .method(Value::string("a"), method, vec![n("1")], SITE)
            .is_err());
        // ASCII results at the byte limit remain valid, including unchanged text.
        let text = "a".repeat(16 * 1024 * 1024);
        let value = rt
            .call(Value::Builtin(name), vec![Value::string(&text)], SITE)
            .unwrap();
        let Value::String(converted) = value else {
            panic!("expected converted string")
        };
        assert_eq!(converted.len(), text.len());
    }
    for (name, scalar, bytes) in [("String.upcase", "ΐ", 6), ("String.downcase", "İ", 3)] {
        let text = scalar.repeat((16 * 1024 * 1024) / bytes + 1);
        let error = rt
            .call(Value::Builtin(name), vec![Value::string(&text)], SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: string construction exceeds the current limit (16777216 UTF-8 bytes)"
        );
    }
}

#[test]
fn range_relations_compare_exact_bounds_and_preserve_empty_range_positions() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Range", SITE).unwrap();
    let enclosure = rt.member(namespace.clone(), "encloses", SITE).unwrap();
    let connection = rt.member(namespace, "is_connected", SITE).unwrap();
    for (left, right, enclosed, connected) in [
        (op("..", "1", "5"), op("..", "2", "4"), true, true),
        (op("..", "1", "3"), op("..", "3", "5"), false, true),
        (op("..=", "1", "2"), op("..", "3", "5"), false, false),
        (op("..", "1", "3"), op("..=", "1", "3"), false, true),
        (op("..=", "1", "3"), op("..", "1", "3"), true, true),
        (op("..", "1", "3"), op("..", "3", "3"), true, true),
        (op("..", "1", "3"), op("..", "10", "10"), false, false),
        (op("..", "1", "1"), op("..", "2", "2"), false, false),
        (op("..", "1", "1"), op("..", "1", "1"), true, true),
        (op("..", "1", "1"), op("..", "0", "1"), false, true),
        (op("..", "-5", "-2"), op("..=", "-4", "-3"), true, true),
    ] {
        let actual = rt
            .call(enclosure.clone(), vec![left.clone(), right.clone()], SITE)
            .unwrap();
        assert!(actual.equals(&Value::Bool(enclosed)));
        let actual = rt
            .method(left.clone(), "encloses", vec![right.clone()], SITE)
            .unwrap();
        assert!(actual.equals(&Value::Bool(enclosed)));
        let actual = rt
            .call(connection.clone(), vec![left.clone(), right.clone()], SITE)
            .unwrap();
        assert!(actual.equals(&Value::Bool(connected)));
        // Connection is symmetric for bounded, singleton, and empty ranges.
        let actual = rt.method(right, "is_connected", vec![left], SITE).unwrap();
        assert!(actual.equals(&Value::Bool(connected)));
    }
    for args in [
        vec![],
        vec![op("..", "1", "5")],
        vec![op("..", "1", "5"), op("..", "2", "4"), op("..", "2", "3")],
    ] {
        assert!(rt
            .call(enclosure.clone(), args, SITE)
            .unwrap()
            .equals(&Value::Bool(true)));
    }
    assert!(rt
        .call(
            enclosure,
            vec![op("..", "1", "5"), op("..", "2", "4"), op("..", "1", "3")],
            SITE
        )
        .unwrap()
        .equals(&Value::Bool(false)));
    let huge = n(&format!("1{}", "0".repeat(400)));
    let unbounded = rt
        .call(Value::Builtin("Range.from"), vec![huge.clone()], SITE)
        .unwrap();
    let singleton = binary("..=", huge.clone(), huge, SITE).unwrap();
    assert!(rt
        .method(unbounded.clone(), "encloses", vec![singleton.clone()], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(rt
        .method(singleton.clone(), "encloses", vec![unbounded.clone()], SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
    assert!(rt
        .method(singleton, "is_connected", vec![unbounded], SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
}

#[test]
fn range_relations_validate_all_arguments_arities_and_empty_callback_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let invalid_chain = vec![op("..", "2", "3"), op("..", "1", "4"), n("0")];
    let error = rt
        .call(Value::Builtin("Range.encloses"), invalid_chain, SITE)
        .err()
        .unwrap();
    assert_eq!(error.to_string(), "unit.rhm:3:7: expected a range");
    for args in [
        vec![],
        vec![op("..", "1", "2")],
        vec![op("..", "1", "2"), n("0")],
        vec![n("0"), op("..", "1", "2")],
        vec![op("..", "1", "2"); 3],
    ] {
        assert!(rt
            .call(Value::Builtin("Range.is_connected"), args, SITE)
            .is_err());
    }
    assert!(rt
        .call(Value::Builtin("Range.encloses"), vec![n("1")], SITE)
        .is_err());
    assert!(rt.method(n("1"), "encloses", vec![], SITE).is_err());
    assert!(rt
        .method(n("1"), "is_connected", vec![op("..", "1", "2")], SITE)
        .is_err());
    assert!(rt
        .method(op("..", "1", "2"), "is_connected", vec![], SITE)
        .is_err());
    let seq = rt
        .method(op("..", "1", "2"), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(rt
        .call(Value::Builtin("Range.encloses"), vec![seq], SITE)
        .is_err());
    let error = rt
        .method(
            Value::list(vec![]),
            "map",
            vec![Value::Builtin("Range.is_connected")],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("function accepting 1 argument"));
    rt.call(
        Value::Builtin("Function.map"),
        vec![
            Value::Builtin("Range.is_connected"),
            Value::list(vec![]),
            Value::list(vec![]),
        ],
        SITE,
    )
    .unwrap();
    rt.method(
        Value::list(vec![]),
        "map",
        vec![Value::Builtin("Range.encloses")],
        SITE,
    )
    .unwrap();
}

#[test]
fn exponentiation_identities_preserve_exactness_before_float_conversion() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let huge = format!("1{}", "0".repeat(400));
    let tiny = format!("1/{huge}");
    for (base, power, expected) in [
        ("0", "2.0", "0"),
        ("0", "1/2", "0"),
        ("0", "#inf", "0"),
        ("0", tiny.as_str(), "0"),
        ("0", huge.as_str(), "0"),
        ("1", "#nan", "1"),
        ("1", "#neginf", "1"),
        ("1", "1/2", "1"),
        ("1", huge.as_str(), "1"),
        ("#nan", "0", "1"),
        ("#inf", "0", "1"),
        ("#neginf", "0", "1"),
        ("-0.0", "0", "1"),
        ("1.0", "0", "1"),
        ("0", "-0.0", "1.0"),
        ("0", "#nan", "#nan"),
        ("1.0", "#nan", "1.0"),
        ("-0.0", "3", "-0.0"),
        ("0.0", "-1", "#inf"),
    ] {
        let actual = op("**", base, power);
        assert!(actual.equals(&n(expected)), "{base} ** {power}");
        let actual = rt
            .call(Value::Builtin("math.expt"), vec![n(base), n(power)], SITE)
            .unwrap();
        assert!(actual.equals(&n(expected)), "math.expt({base}, {power})");
    }
}

#[test]
fn exponentiation_identity_domains_do_not_skip_number_validation_or_general_limits() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let huge = format!("1{}", "0".repeat(400));
    for power in [
        "-1".to_owned(),
        "-1.0".to_owned(),
        "#neginf".to_owned(),
        "-1/2".to_owned(),
        format!("-1/{huge}"),
    ] {
        let error = binary("**", n("0"), n(&power), SITE).err().unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: division by zero");
        let error = rt
            .call(Value::Builtin("math.expt"), vec![n("0"), n(&power)], SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: division by zero");
    }
    for (base, power) in [("2", "1000001"), ("-1", "1000001"), ("4", "1/2")] {
        assert!(binary("**", n(base), n(power), SITE).is_err());
    }
    for (base, power) in [
        (n("1"), Value::Bool(false)),
        (n("0"), Value::string("2")),
        (Value::string("base"), n("0")),
    ] {
        let error = binary("**", base.clone(), power.clone(), SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
        let error = rt
            .call(Value::Builtin("math.expt"), vec![base, power], SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
    }
}

#[test]
fn range_span_combines_exact_bounds_inclusion_and_empty_positions_without_mutating_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Range", SITE).unwrap();
    let span = rt.member(namespace, "span", SITE).unwrap();
    for (left, right, expected) in [
        (op("..", "1", "3"), op("..=", "5", "8"), op("..=", "1", "8")),
        (op("..", "1", "3"), op("..=", "2", "3"), op("..=", "1", "3")),
        (op("..=", "1", "3"), op("..", "2", "4"), op("..", "1", "4")),
        (
            op("..", "3", "3"),
            op("..", "10", "10"),
            op("..", "3", "10"),
        ),
        (
            op("..", "-5", "-3"),
            op("..=", "-2", "0"),
            op("..=", "-5", "0"),
        ),
    ] {
        let saved_left = left.to_string();
        let saved_right = right.to_string();
        let actual = rt
            .call(span.clone(), vec![left.clone(), right.clone()], SITE)
            .unwrap();
        assert!(actual.equals(&expected));
        let actual = rt
            .method(right.clone(), "span", vec![left.clone()], SITE)
            .unwrap();
        assert!(actual.equals(&expected));
        assert_eq!(left.to_string(), saved_left);
        assert_eq!(right.to_string(), saved_right);
    }
    let original = op("..=", "2", "4");
    let only = rt.call(span.clone(), vec![original.clone()], SITE).unwrap();
    let receiver_only = rt.method(original.clone(), "span", vec![], SITE).unwrap();
    let (Value::Range(a), Value::Range(b), Value::Range(c)) = (&original, &only, &receiver_only)
    else {
        panic!("expected ranges")
    };
    assert!(std::rc::Rc::ptr_eq(a, b));
    assert!(std::rc::Rc::ptr_eq(a, c));
    let unbounded = rt
        .call(Value::Builtin("Range.from"), vec![n("5")], SITE)
        .unwrap();
    let expected = rt
        .call(Value::Builtin("Range.from"), vec![n("-2")], SITE)
        .unwrap();
    let actual = rt
        .call(
            span.clone(),
            vec![unbounded, op("..", "1", "3"), op("..=", "-2", "8")],
            SITE,
        )
        .unwrap();
    assert!(actual.equals(&expected));
    let huge = n(&format!("1{}", "0".repeat(400)));
    let far = binary("+", huge.clone(), n("5"), SITE).unwrap();
    let left = binary(
        "..",
        huge.clone(),
        binary("+", huge.clone(), n("1"), SITE).unwrap(),
        SITE,
    )
    .unwrap();
    let right = binary("..=", far.clone(), far.clone(), SITE).unwrap();
    let expected = binary("..=", huge, far, SITE).unwrap();
    assert!(rt
        .call(span, vec![left, right], SITE)
        .unwrap()
        .equals(&expected));
}

#[test]
fn range_span_validates_after_unbounded_inputs_and_has_variadic_callback_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let unbounded = rt
        .call(Value::Builtin("Range.from"), vec![n("1")], SITE)
        .unwrap();
    for args in [
        vec![n("1")],
        vec![unbounded.clone(), n("1")],
        vec![op("..", "1", "3"), unbounded, Value::Bool(false)],
    ] {
        let error = rt
            .call(Value::Builtin("Range.span"), args, SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a range");
    }
    let error = rt
        .call(Value::Builtin("Range.span"), vec![], SITE)
        .err()
        .unwrap();
    assert!(error.message.contains("at least 1 arguments"));
    assert!(rt.method(n("1"), "span", vec![], SITE).is_err());
    let seq = rt
        .method(op("..", "1", "3"), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(rt
        .call(Value::Builtin("Range.span"), vec![seq], SITE)
        .is_err());
    rt.method(
        Value::list(vec![]),
        "map",
        vec![Value::Builtin("Range.span")],
        SITE,
    )
    .unwrap();
    rt.call(
        Value::Builtin("Function.map"),
        vec![
            Value::Builtin("Range.span"),
            Value::list(vec![]),
            Value::list(vec![]),
        ],
        SITE,
    )
    .unwrap();
}

#[test]
fn numeric_comparison_functions_compare_chains_without_losing_exact_precision() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (name, values, expected) in [
        ("math.equal", vec!["1", "1.0", "1"], true),
        ("math.equal", vec!["0", "-0.0", "0.0"], true),
        ("math.equal", vec!["1/10", "0.1"], false),
        ("math.equal", vec!["#nan", "#nan"], false),
        ("math.equal", vec!["#inf", "#inf"], true),
        ("math.less", vec!["#neginf", "-1", "0", "#inf"], true),
        ("math.less", vec!["1", "3", "2"], false),
        ("math.less", vec!["1", "1.0"], false),
        (
            "math.less",
            vec!["9007199254740992.0", "9007199254740993"],
            true,
        ),
        ("math.less_or_equal", vec!["1", "1.0", "2"], true),
        ("math.less_or_equal", vec!["#inf", "#inf"], true),
        ("math.greater", vec!["3", "2", "1", "#neginf"], true),
        ("math.greater", vec!["1", "2"], false),
        ("math.greater_or_equal", vec!["3", "3.0", "2"], true),
        ("math.greater_or_equal", vec!["#nan", "#nan"], false),
    ] {
        let actual = rt
            .call(
                Value::Builtin(name),
                values.iter().map(|s| n(s)).collect(),
                SITE,
            )
            .unwrap();
        assert!(actual.equals(&Value::Bool(expected)), "{name}{values:?}");
    }
    let huge = n(&format!("1{}", "0".repeat(400)));
    let actual = rt
        .call(
            Value::Builtin("math.less"),
            vec![huge.clone(), n("#inf")],
            SITE,
        )
        .unwrap();
    assert!(actual.equals(&Value::Bool(true)));
    let actual = rt
        .call(Value::Builtin("math.equal"), vec![huge, n("#inf")], SITE)
        .unwrap();
    assert!(actual.equals(&Value::Bool(false)));
    // Existing structural equality keeps its exactness, signed-zero, and NaN rules.
    assert!(!n("1").equals(&n("1.0")));
    assert!(!n("-0.0").equals(&n("0.0")));
    assert!(n("#nan").equals(&n("#nan")));
}

#[test]
fn numeric_comparison_functions_validate_all_inputs_and_accept_variadic_callbacks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let math = rt.get(env, "math", SITE).unwrap();
    for member in [
        "equal",
        "less",
        "less_or_equal",
        "greater",
        "greater_or_equal",
    ] {
        let function = rt.member(math.clone(), member, SITE).unwrap();
        for args in [vec![], vec![n("#nan")]] {
            assert!(rt
                .call(function.clone(), args, SITE)
                .unwrap()
                .equals(&Value::Bool(true)));
        }
        let actual = rt
            .call(function.clone(), vec![n("#nan"), n("0")], SITE)
            .unwrap();
        assert!(actual.equals(&Value::Bool(false)));
        for args in [
            vec![Value::string("1")],
            vec![n("2"), n("1"), Value::Bool(false)],
            vec![n("#nan"), n("0"), Value::Char('a')],
        ] {
            let error = rt.call(function.clone(), args, SITE).err().unwrap();
            assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
        }
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        rt.method(Value::list(vec![]), "sort", vec![function.clone()], SITE)
            .unwrap();
        rt.call(
            Value::Builtin("Function.map"),
            vec![
                function,
                Value::list(vec![]),
                Value::list(vec![]),
                Value::list(vec![]),
            ],
            SITE,
        )
        .unwrap();
    }
}

#[test]
fn numeric_comparison_operators_preserve_exact_precision_signed_zeros_and_nan_rules() {
    for (operator, left, right, expected) in [
        (".=", "1", "1.0", true),
        (".=", "0", "-0.0", true),
        (".=", "1/10", "0.1", false),
        (".=", "#nan", "#nan", false),
        (".!=", "#nan", "#nan", true),
        (".!=", "0.0", "-0.0", false),
        (".<", "9007199254740992.0", "9007199254740993", true),
        (".<=", "1", "1.0", true),
        (".>", "3", "2", true),
        (".>=", "3", "3.0", true),
        (".<", "#neginf", "0", true),
        (".>", "#inf", "0", true),
        (".=", "#inf", "#inf", true),
    ] {
        assert!(
            op(operator, left, right).equals(&Value::Bool(expected)),
            "{left} {operator} {right}"
        );
    }
    for operator in [".<", ".<=", ".>", ".>="] {
        assert!(op(operator, "#nan", "0").equals(&Value::Bool(false)));
        assert!(op(operator, "0", "#nan").equals(&Value::Bool(false)));
    }
    let huge = n(&format!("1{}", "0".repeat(400)));
    assert!(binary(".<", huge.clone(), n("#inf"), SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(binary(".=", huge, n("#inf"), SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
}

#[test]
fn numeric_comparison_operators_require_numbers_even_for_structurally_comparable_values() {
    for operator in [".=", ".!=", ".<", ".<=", ".>", ".>="] {
        for (left, right) in [
            (Value::string("a"), Value::string("b")),
            (Value::Char('a'), Value::Char('b')),
            (Value::Bool(false), Value::Bool(false)),
            (n("1"), Value::string("1")),
            (Value::list(vec![]), Value::list(vec![])),
        ] {
            let error = binary(operator, left, right, SITE).err().unwrap();
            assert_eq!(error.to_string(), "unit.rhm:3:7: expected a number");
        }
    }
    assert!(binary("<", Value::string("a"), Value::string("b"), SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    assert!(binary("==", n("1"), n("1.0"), SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
}

#[test]
fn list_properties_return_elements_and_an_immutable_tail_without_losing_value_kinds() {
    let mut output = Vec::new();
    let rt = Runtime::new(&mut output);
    let original = Value::list(vec![Value::Bool(false), n("2"), Value::Void]);
    assert!(rt
        .member(original.clone(), "first", SITE)
        .unwrap()
        .equals(&Value::Bool(false)));
    assert!(rt
        .member(original.clone(), "last", SITE)
        .unwrap()
        .equals(&Value::Void));
    assert!(rt
        .member(original.clone(), "rest", SITE)
        .unwrap()
        .equals(&Value::list(vec![n("2"), Value::Void])));
    assert!(rt
        .member(Value::list(vec![n("1")]), "rest", SITE)
        .unwrap()
        .equals(&Value::list(vec![])));
    assert!(original.equals(&Value::list(vec![Value::Bool(false), n("2"), Value::Void])));
    for name in ["first", "last", "rest"] {
        for receiver in [Value::list(vec![]), n("1"), Value::string("a")] {
            let error = rt.member(receiver, name, SITE).err().unwrap();
            assert_eq!(
                error.to_string(),
                "unit.rhm:3:7: list property expected a nonempty list"
            );
        }
    }
}

#[test]
fn list_property_call_targets_keep_module_resolution_and_callable_value_checks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let list = Value::list(vec![Value::Builtin("math.abs")]);
    let target = rt.call_member(&list, "first", SITE).unwrap().unwrap();
    assert!(rt
        .call(target, vec![n("-3")], SITE)
        .unwrap()
        .equals(&n("3")));
    assert!(rt
        .method(list.clone(), "first", vec![n("-4")], SITE)
        .unwrap()
        .equals(&n("4")));
    assert!(rt.call_member(&list, "get", SITE).unwrap().is_none());
    assert!(rt.module_member(&list, "first", SITE).unwrap().is_none());
    let error = rt
        .method(Value::list(vec![n("1")]), "first", vec![], SITE)
        .err()
        .unwrap();
    assert_eq!(error.to_string(), "unit.rhm:3:7: value is not callable");
    let env = rt.scope(None);
    rt.declare(env, "first", false);
    rt.initialize(env, "first", Value::Builtin("math.abs"));
    let module = Value::module(env, vec!["first".to_owned()]);
    let target = rt.call_member(&module, "first", SITE).unwrap().unwrap();
    assert!(rt
        .call(target, vec![n("-5")], SITE)
        .unwrap()
        .equals(&n("5")));
    assert!(rt
        .call_member(&module, "last", SITE)
        .err()
        .unwrap()
        .message
        .contains("does not export"));
}

#[test]
fn nonempty_list_annotations_preserve_storage_and_reject_empty_values() {
    use std::rc::Rc;
    let original = Value::list(vec![Value::Bool(false), Value::Void, Value::list(vec![])]);
    for checked in [
        check_annotation(original.clone(), "NonemptyList", SITE).unwrap(),
        check_result_annotation(original.clone(), "NonemptyList", SITE).unwrap(),
    ] {
        let (Value::List(before), Value::List(after)) = (&original, &checked) else {
            panic!()
        };
        assert!(Rc::ptr_eq(before, after));
        assert!(original.equals(&checked));
    }
    for value in [
        Value::list(vec![]),
        Value::string("a"),
        Value::Bool(false),
        Value::Void,
        Value::Builtin("List"),
    ] {
        assert!(!annotation_matches(&value, "NonemptyList").unwrap());
        let error = check_annotation(value.clone(), "NonemptyList", SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert!(
            error.contains("annotation check failed: expected NonemptyList"),
            "{error}"
        );
        assert!(check_result_annotation(value, "NonemptyList", SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("function result annotation failed: expected NonemptyList"));
    }
}

#[test]
fn function_utilities_handle_positional_values_and_preserve_black_box_identity() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Function", SITE).unwrap();
    let pass = rt.member(namespace.clone(), "pass", SITE).unwrap();
    let count = rt.member(namespace.clone(), "count", SITE).unwrap();
    let opaque = rt.member(namespace, "black_box", SITE).unwrap();
    let closure = Value::function(1, env, |_, _, mut args| Ok(Step::Return(args.remove(0))));
    let composed = rt.compose(opaque.clone(), closure.clone(), SITE).unwrap();
    let range = binary("..", n("1"), n("3"), SITE).unwrap();
    let sequence = rt
        .method(range.clone(), "to_sequence", vec![], SITE)
        .unwrap();
    let mut items = vec![
        n("1/3"),
        n("-0.0"),
        n("#nan"),
        Value::Bool(false),
        Value::Void,
        Value::string("λ😀"),
        Value::Char('λ'),
        Value::symbol("name"),
        Value::keyword("name"),
        Value::list(vec![Value::Bool(false)]),
        closure,
        composed,
        range,
        sequence,
        Value::module(env, vec![]),
        Value::Builtin("Function.count"),
    ];
    for bits in [
        0x8000000000000000,
        0x7ff8000000001234,
        0xfff0000000000000,
        1,
    ] {
        items.push(Value::Number(
            rhombus_rust_runtime::number::Number::Inexact(f64::from_bits(bits)),
        ));
    }
    for original in &items {
        let result = rt
            .call(opaque.clone(), vec![original.clone()], SITE)
            .unwrap();
        assert!(result.equals(original));
        match (original, &result) {
            (Value::String(a), Value::String(b))
            | (Value::Symbol(a), Value::Symbol(b))
            | (Value::Keyword(a), Value::Keyword(b)) => assert!(Rc::ptr_eq(a, b)),
            (Value::List(a), Value::List(b)) => assert!(Rc::ptr_eq(a, b)),
            (
                Value::Number(rhombus_rust_runtime::number::Number::Inexact(a)),
                Value::Number(rhombus_rust_runtime::number::Number::Inexact(b)),
            ) => assert_eq!(a.to_bits(), b.to_bits()),
            _ => {}
        }
    }
    for args in [
        vec![],
        vec![Value::Void],
        items,
        vec![Value::Bool(false); 1000],
    ] {
        assert!(rt
            .call(count.clone(), args.clone(), SITE)
            .unwrap()
            .equals(&Value::Number(
                rhombus_rust_runtime::number::Number::integer(args.len())
            )));
        assert!(matches!(
            rt.call(pass.clone(), args, SITE).unwrap(),
            Value::Void
        ));
    }
    assert!(output.is_empty());
}

#[test]
fn function_utility_arities_drive_callbacks_composition_and_located_failures() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let empty = Value::list(vec![]);
    for name in ["Function.pass", "Function.count", "Function.black_box"] {
        for lists in 1..=3 {
            let args = std::iter::once(Value::Builtin(name))
                .chain(std::iter::repeat_n(empty.clone(), lists))
                .collect();
            let result = rt.call(Value::Builtin("Function.map"), args, SITE);
            assert_eq!(result.is_ok(), name != "Function.black_box" || lists == 1);
        }
    }
    let composed = rt
        .compose(
            Value::Builtin("Function.black_box"),
            Value::Builtin("Function.count"),
            SITE,
        )
        .unwrap();
    assert!(rt
        .call(composed.clone(), vec![], SITE)
        .unwrap()
        .equals(&n("0")));
    assert!(rt
        .call(composed, vec![n("1"), n("2")], SITE)
        .unwrap()
        .equals(&n("2")));
    let composed = rt
        .compose(
            Value::Builtin("Function.count"),
            Value::Builtin("Function.pass"),
            SITE,
        )
        .unwrap();
    assert!(rt
        .call(composed, vec![n("1"), n("2")], SITE)
        .unwrap()
        .equals(&n("1")));
    for args in [vec![], vec![n("1"), n("2")]] {
        let error = rt
            .call(Value::Builtin("Function.black_box"), args, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert!(error.contains("expected 1 arguments"), "{error}");
    }
}

#[test]
fn bit_inspection_matches_signed_machine_integer_semantics_without_float_coercion() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for value in [
        -65537_i64, -256, -129, -128, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 127, 128, 255, 256, 65536,
    ] {
        let length = 64
            - if value < 0 {
                value.leading_ones()
            } else {
                value.leading_zeros()
            };
        let actual = rt
            .call(
                Value::Builtin("bits.length"),
                vec![n(&value.to_string())],
                SITE,
            )
            .unwrap();
        assert!(
            actual.equals(&n(&length.to_string())),
            "length({value}): {actual}"
        );
        for start in [0, 1, 7, 8, 16, 63, 64, 100] {
            for width in [0, 1, 4, 9, 16] {
                let shifted = if start >= 64 {
                    if value < 0 {
                        -1_i128
                    } else {
                        0
                    }
                } else {
                    i128::from(value) >> start
                };
                let expected = shifted & ((1_i128 << width) - 1);
                let actual = rt
                    .call(
                        Value::Builtin("bits.field"),
                        vec![
                            n(&value.to_string()),
                            n(&start.to_string()),
                            n(&(start + width).to_string()),
                        ],
                        SITE,
                    )
                    .unwrap();
                assert!(
                    actual.equals(&n(&expected.to_string())),
                    "field({value}, {start}, {}): {actual}",
                    start + width
                );
            }
        }
    }
}

#[test]
fn bit_fields_keep_exact_huge_positions_sign_extension_and_mask_budget_boundaries() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let huge = op("**", "10", "400");
    let huge_end = binary("+", huge.clone(), n("9"), SITE).unwrap();
    for (input, expected) in [
        (n("-1"), n("511")),
        (n("-256"), n("511")),
        (huge.clone(), n("0")),
        (n("0"), n("0")),
    ] {
        let result = rt
            .call(
                Value::Builtin("bits.field"),
                vec![input, huge.clone(), huge_end.clone()],
                SITE,
            )
            .unwrap();
        assert!(result.equals(&expected));
    }
    for input in [n("-1"), n("0"), huge.clone()] {
        let result = rt
            .call(
                Value::Builtin("bits.field"),
                vec![input, huge.clone(), huge.clone()],
                SITE,
            )
            .unwrap();
        assert!(result.equals(&n("0")));
    }
    let result = rt
        .call(
            Value::Builtin("bits.field"),
            vec![n("255"), n("0"), huge.clone()],
            SITE,
        )
        .unwrap();
    assert!(result.equals(&n("255")));
    let maximum = rt
        .call(
            Value::Builtin("bits.field"),
            vec![n("-1"), n("0"), n("1000000")],
            SITE,
        )
        .unwrap();
    assert!(rt
        .call(Value::Builtin("bits.length"), vec![maximum], SITE)
        .unwrap()
        .equals(&n("1000000")));
    for end in [n("1000001"), huge] {
        let error = rt
            .call(
                Value::Builtin("bits.field"),
                vec![n("-1"), n("0"), end],
                SITE,
            )
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert!(error.contains("mask exceeds the current limit"), "{error}");
    }
}

#[test]
fn bit_namespace_arity_and_contract_checks_apply_even_to_empty_callbacks_and_fields() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "bits", SITE).unwrap();
    for (member, arity) in [("length", 1), ("field", 3)] {
        let function = rt.member(namespace.clone(), member, SITE).unwrap();
        for count in 1..=4 {
            let args = std::iter::once(function.clone())
                .chain(std::iter::repeat_n(Value::list(vec![]), count))
                .collect();
            assert_eq!(
                rt.call(Value::Builtin("Function.map"), args, SITE).is_ok(),
                count == arity
            );
        }
        for count in [0, arity + 1] {
            assert!(rt
                .call(function.clone(), vec![n("0"); count], SITE)
                .is_err());
        }
    }
    for invalid in [
        n("1.0"),
        n("-0.0"),
        n("1/2"),
        n("#inf"),
        n("#nan"),
        Value::Bool(false),
        Value::string("1"),
    ] {
        assert!(rt
            .call(Value::Builtin("bits.length"), vec![invalid.clone()], SITE)
            .is_err());
        for args in [
            vec![invalid.clone(), n("0"), n("0")],
            vec![n("0"), invalid.clone(), n("0")],
            vec![n("0"), n("0"), invalid],
        ] {
            assert!(rt.call(Value::Builtin("bits.field"), args, SITE).is_err());
        }
    }
    for args in [
        vec![n("0"), n("-1"), n("0")],
        vec![n("0"), n("0"), n("-1")],
        vec![n("0"), n("2"), n("1")],
    ] {
        assert!(rt.call(Value::Builtin("bits.field"), args, SITE).is_err());
    }
}

#[test]
fn bitwise_operators_match_signed_integer_logic_and_arbitrary_precision_identities() {
    for a in [-65537_i64, -256, -3, -2, -1, 0, 1, 2, 3, 255, 65536] {
        assert!(unary("bits.not", n(&a.to_string()), SITE)
            .unwrap()
            .equals(&n(&(!a).to_string())));
        for b in [-256_i64, -2, -1, 0, 1, 2, 255, 65537] {
            for (name, expected) in [("bits.and", a & b), ("bits.or", a | b), ("bits.xor", a ^ b)] {
                assert!(binary(name, n(&a.to_string()), n(&b.to_string()), SITE)
                    .unwrap()
                    .equals(&n(&expected.to_string())));
            }
        }
    }
    let huge = op("**", "2", "4096");
    let complement = unary("bits.not", huge.clone(), SITE).unwrap();
    assert!(binary("bits.and", huge.clone(), complement.clone(), SITE)
        .unwrap()
        .equals(&n("0")));
    assert!(binary("bits.or", huge.clone(), complement.clone(), SITE)
        .unwrap()
        .equals(&n("-1")));
    assert!(binary("bits.xor", huge.clone(), complement.clone(), SITE)
        .unwrap()
        .equals(&n("-1")));
    assert!(unary("bits.not", complement, SITE).unwrap().equals(&huge));
}

#[test]
fn bitwise_contracts_reject_non_exact_integers_with_operator_source_locations() {
    for invalid in [
        n("1.0"),
        n("-0.0"),
        n("1/2"),
        n("#inf"),
        n("#nan"),
        Value::Bool(false),
        Value::list(vec![]),
        Value::string("1"),
    ] {
        let error = unary("bits.not", invalid.clone(), SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        for name in ["bits.and", "bits.or", "bits.xor"] {
            for (a, b) in [(invalid.clone(), n("0")), (n("0"), invalid.clone())] {
                let error = binary(name, a, b, SITE).err().unwrap().to_string();
                assert!(error.contains("unit.rhm:3:7"), "{error}");
            }
        }
    }
}

#[test]
fn bitwise_shifts_and_tests_match_signed_integer_semantics() {
    for value in [-65537_i64, -256, -3, -2, -1, 0, 1, 2, 3, 255, 65536] {
        for count in [0, 1, 2, 7, 16, 32, 63, 64, 100] {
            let right = if count >= 64 {
                if value < 0 {
                    -1
                } else {
                    0
                }
            } else {
                value >> count
            };
            let actual = binary(
                "bits.>>",
                n(&value.to_string()),
                n(&count.to_string()),
                SITE,
            )
            .unwrap();
            assert!(
                actual.equals(&n(&right.to_string())),
                "{value} >> {count}: {actual}"
            );
            let bit = if count >= 64 {
                value < 0
            } else {
                ((value >> count) & 1) != 0
            };
            let actual =
                binary("bits.?", n(&value.to_string()), n(&count.to_string()), SITE).unwrap();
            assert!(
                actual.equals(&Value::Bool(bit)),
                "{value} ? {count}: {actual}"
            );
        }
        for count in [0, 1, 7, 32] {
            let expected = i128::from(value) << count;
            let actual = binary(
                "bits.<<",
                n(&value.to_string()),
                n(&count.to_string()),
                SITE,
            )
            .unwrap();
            assert!(actual.equals(&n(&expected.to_string())));
        }
    }
}

#[test]
fn bitwise_shifts_and_tests_handle_huge_positions_and_left_growth_boundaries() {
    let huge = op("**", "10", "400");
    for (value, right, bit) in [
        (n("-256"), n("-1"), true),
        (n("-1"), n("-1"), true),
        (n("0"), n("0"), false),
        (huge.clone(), n("0"), false),
    ] {
        assert!(binary("bits.>>", value.clone(), huge.clone(), SITE)
            .unwrap()
            .equals(&right));
        assert!(binary("bits.?", value, huge.clone(), SITE)
            .unwrap()
            .equals(&Value::Bool(bit)));
    }
    assert!(binary("bits.<<", n("0"), huge.clone(), SITE)
        .unwrap()
        .equals(&n("0")));
    let wide = binary("bits.<<", n("1"), n("1000000"), SITE).unwrap();
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    assert!(rt
        .call(Value::Builtin("bits.length"), vec![wide.clone()], SITE)
        .unwrap()
        .equals(&n("1000001")));
    assert!(binary("bits.>>", wide.clone(), n("1000000"), SITE)
        .unwrap()
        .equals(&n("1")));
    assert!(binary("bits.?", wide, n("1000000"), SITE)
        .unwrap()
        .equals(&Value::Bool(true)));
    for count in [n("1000001"), huge] {
        let error = binary("bits.<<", n("-1"), count, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert!(
            error.contains("left shift exceeds the current limit"),
            "{error}"
        );
    }
}

#[test]
fn bitwise_shifts_and_tests_validate_exact_integer_operands_and_natural_positions() {
    for op in ["bits.<<", "bits.>>", "bits.?"] {
        for invalid in [
            n("1.0"),
            n("-0.0"),
            n("1/2"),
            n("#inf"),
            n("#nan"),
            Value::Bool(false),
            Value::string("1"),
        ] {
            for (left, right) in [(invalid.clone(), n("0")), (n("0"), invalid)] {
                let error = binary(op, left, right, SITE).err().unwrap().to_string();
                assert!(error.contains("unit.rhm:3:7"), "{error}");
            }
        }
        let error = binary(op, n("0"), n("-1"), SITE).err().unwrap().to_string();
        assert!(error.contains("must be nonnegative"), "{error}");
    }
}

#[test]
fn parameter_checks_preserve_storage_numbers_and_report_the_header_site() {
    use std::rc::Rc;
    for (value, annotation) in [
        (Value::string("λ😀"), "String"),
        (Value::list(vec![n("1")]), "NonemptyList"),
    ] {
        let checked = check_parameter_annotation(value.clone(), annotation, SITE).unwrap();
        match (&value, &checked) {
            (Value::String(a), Value::String(b)) => assert!(Rc::ptr_eq(a, b)),
            (Value::List(a), Value::List(b)) => assert!(Rc::ptr_eq(a, b)),
            _ => panic!(),
        }
    }
    for bits in [
        (-0.0f64).to_bits(),
        0x7ff8_0000_0000_0042,
        f64::INFINITY.to_bits(),
    ] {
        let value = Value::Number(number::Number::Inexact(f64::from_bits(bits)));
        let checked = check_parameter_annotation(value, "Flonum", SITE).unwrap();
        let Value::Number(number::Number::Inexact(value)) = checked else {
            panic!()
        };
        assert_eq!(value.to_bits(), bits);
    }
    for (value, annotation) in [
        (n("1.0"), "Int"),
        (Value::Void, "Never"),
        (Value::list(vec![]), "NonemptyList"),
    ] {
        let shown = value.to_string();
        let error = check_parameter_annotation(value, annotation, SITE)
            .err()
            .unwrap();
        assert_eq!(error.to_string(), format!("unit.rhm:3:7: function parameter annotation failed: expected {annotation}; given {shown}"));
    }
    assert!(check_parameter_annotation(n("1/3"), "Rational", SITE)
        .unwrap()
        .equals(&n("1/3")));
    assert!(check_parameter_annotation(Value::Void, "Any", SITE)
        .unwrap()
        .equals(&Value::Void));
}

const NORMALIZATION_FUNCTIONS: &[(&str, &str)] = &[
    ("normalize_nfc", "String.normalize_nfc"),
    ("normalize_nfd", "String.normalize_nfd"),
    ("normalize_nfkc", "String.normalize_nfkc"),
    ("normalize_nfkd", "String.normalize_nfkd"),
];

#[test]
fn unicode_normalization_obeys_canonical_order_composition_and_compatibility() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    for (index, &(method, name)) in NORMALIZATION_FUNCTIONS.iter().enumerate() {
        let function = rt.member(namespace.clone(), method, SITE).unwrap();
        for (source, forms) in [
            ("", ["", "", "", ""]),
            ("e\u{301}", ["é", "e\u{301}", "é", "e\u{301}"]),
            ("\u{212b}", ["Å", "A\u{30a}", "Å", "A\u{30a}"]),
            (
                "①ﬃＡ\u{3000}",
                ["①ﬃＡ\u{3000}", "①ﬃＡ\u{3000}", "1ffiA ", "1ffiA "],
            ),
            (
                "각",
                [
                    "각",
                    "\u{1100}\u{1161}\u{11a8}",
                    "각",
                    "\u{1100}\u{1161}\u{11a8}",
                ],
            ),
            (
                "a\u{315}\u{300}",
                ["à\u{315}", "a\u{300}\u{315}", "à\u{315}", "a\u{300}\u{315}"],
            ),
            (
                "\u{344}",
                [
                    "\u{308}\u{301}",
                    "\u{308}\u{301}",
                    "\u{308}\u{301}",
                    "\u{308}\u{301}",
                ],
            ),
            (
                "\u{1d15e}",
                [
                    "\u{1d157}\u{1d165}",
                    "\u{1d157}\u{1d165}",
                    "\u{1d157}\u{1d165}",
                    "\u{1d157}\u{1d165}",
                ],
            ),
            (
                "😀\0\u{200d}\u{fe0f}",
                [
                    "😀\0\u{200d}\u{fe0f}",
                    "😀\0\u{200d}\u{fe0f}",
                    "😀\0\u{200d}\u{fe0f}",
                    "😀\0\u{200d}\u{fe0f}",
                ],
            ),
        ] {
            let expected = Value::string(forms[index]);
            let actual = rt
                .call(function.clone(), vec![Value::string(source)], SITE)
                .unwrap();
            assert!(actual.equals(&expected), "{name}({source:?}): {actual}");
            assert!(rt
                .method(Value::string(source), method, vec![], SITE)
                .unwrap()
                .equals(&expected));
            assert!(rt
                .call(function.clone(), vec![actual], SITE)
                .unwrap()
                .equals(&expected));
        }
        // Ordinary UAX #15 normalization never inserts stream-safe joiners.
        let run = Value::string(&"\u{301}".repeat(100));
        assert!(rt
            .call(function.clone(), vec![run.clone()], SITE)
            .unwrap()
            .equals(&run));
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        let error = rt
            .method(Value::list(vec![]), "sort", vec![function], SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("function accepting 2 arguments"));
    }
}

#[test]
fn normalization_checks_contracts_and_counts_normalized_utf8_bytes_against_the_budget() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for &(method, name) in NORMALIZATION_FUNCTIONS {
        for args in [
            vec![],
            vec![Value::string(""), n("1")],
            vec![n("1")],
            vec![Value::Char('a')],
        ] {
            let error = rt.call(Value::Builtin(name), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
        assert!(rt.method(n("1"), method, vec![], SITE).is_err());
        assert!(rt
            .method(Value::string(""), method, vec![n("1")], SITE)
            .is_err());
    }
    let limit = 16 * 1024 * 1024;
    let input = "a".repeat(limit);
    let result = rt
        .call(
            Value::Builtin("String.normalize_nfc"),
            vec![Value::string(&input)],
            SITE,
        )
        .unwrap();
    let Value::String(result) = result else {
        panic!("expected a string")
    };
    assert_eq!(result.len(), limit);
    for (name, input) in [
        ("String.normalize_nfd", "é".repeat(limit / 3 + 1)),
        ("String.normalize_nfkd", "㍿".repeat(limit / 12 + 1)),
        ("String.normalize_nfkc", "a".repeat(limit + 1)),
    ] {
        let error = rt
            .call(Value::Builtin(name), vec![Value::string(&input)], SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: string construction exceeds the current limit (16777216 UTF-8 bytes)"
        );
    }
}

#[test]
fn square_roots_preserve_exact_squares_and_handle_inexact_special_values() {
    use num_bigint::BigInt;
    use num_rational::BigRational;
    use number::Number;
    for (input, expected) in [
        ("0", "0"),
        ("1", "1"),
        ("4", "2"),
        ("9/16", "3/4"),
        ("1/100", "1/10"),
    ] {
        assert!(Number::parse(input)
            .unwrap()
            .square_root()
            .unwrap()
            .equals(&Number::parse(expected).unwrap()));
    }
    let root = BigRational::new(BigInt::from(10u8).pow(400), BigInt::from(3u8).pow(200));
    let result = Number::Exact(&root * &root).square_root().unwrap();
    assert!(matches!(&result, Number::Exact(_)));
    assert!(result.equals(&Number::Exact(root)));
    for input in [
        0.0f64,
        -0.0,
        1.0,
        4.0,
        f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
    ] {
        let Number::Inexact(actual) = Number::Inexact(input).square_root().unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), input.sqrt().to_bits());
    }
    let Number::Inexact(nan) = Number::Inexact(f64::NAN).square_root().unwrap() else {
        panic!()
    };
    assert!(nan.is_nan());
    for input in ["-1", "-1/4", "-1.0", "#neginf"] {
        assert!(Number::parse(input)
            .unwrap()
            .square_root()
            .unwrap_err()
            .message
            .contains("complex results are not implemented"));
    }
    for (input, expected) in [("2", std::f64::consts::SQRT_2), ("3/4", 0.75f64.sqrt())] {
        let Number::Inexact(actual) = Number::parse(input).unwrap().square_root().unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
}

#[test]
fn exact_irrational_roots_round_at_binary64_boundaries_without_premature_conversion() {
    use num_bigint::BigInt;
    use num_rational::BigRational;
    use number::Number;
    let two = BigRational::from_integer(BigInt::from(2));
    let epsilon = BigRational::new(BigInt::from(1), BigInt::from(1) << 5000usize);
    let binary = |bits| BigRational::from_float(f64::from_bits(bits)).unwrap();
    for bits in [
        0,
        1,
        2,
        0x000f_ffff_ffff_ffff,
        0x3fef_ffff_ffff_ffff,
        0x3ff0_0000_0000_0000,
        0x7fef_ffff_ffff_fffe,
    ] {
        let midpoint = (binary(bits) + binary(bits + 1)) / &two;
        let boundary = &midpoint * &midpoint;
        // The exactly rational root of the boundary remains exact, even when
        // the root lies halfway between floats or below the smallest float.
        assert!(Number::Exact(boundary.clone())
            .square_root()
            .unwrap()
            .equals(&Number::Exact(midpoint)));
        for (value, expected) in [
            (&boundary - &epsilon, bits),
            (&boundary + &epsilon, bits + 1),
        ] {
            let Number::Inexact(actual) = Number::Exact(value).square_root().unwrap() else {
                panic!()
            };
            assert_eq!(actual.to_bits(), expected, "boundary {bits:x}");
        }
    }
    let next_binade = BigRational::from_integer(BigInt::from(1) << 1024usize);
    let overflow_midpoint = (binary(f64::MAX.to_bits()) + next_binade) / &two;
    let boundary = &overflow_midpoint * &overflow_midpoint;
    for (value, expected) in [
        (&boundary - &epsilon, f64::MAX),
        (&boundary + &epsilon, f64::INFINITY),
    ] {
        let Number::Inexact(actual) = Number::Exact(value).square_root().unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    let huge = BigInt::from(10u8).pow(400) + BigInt::from(1);
    for (value, expected) in [
        (BigRational::from_integer(huge.clone()), 1e200f64),
        (BigRational::new(BigInt::from(1), huge), 1e-200f64),
    ] {
        let Number::Inexact(actual) = Number::Exact(value).square_root().unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
}

#[test]
fn square_root_native_contracts_and_callback_arity_are_source_located() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "math", SITE).unwrap();
    let function = rt.member(namespace, "sqrt", SITE).unwrap();
    assert!(rt
        .call(function.clone(), vec![n("9/16")], SITE)
        .unwrap()
        .equals(&n("3/4")));
    rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
        .unwrap();
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![function.clone()], SITE)
        .err()
        .unwrap()
        .message
        .contains("function accepting 2 arguments"));
    for args in [
        vec![],
        vec![n("4"), n("9")],
        vec![Value::string("4")],
        vec![Value::Bool(false)],
        vec![n("-1")],
        vec![n("#neginf")],
    ] {
        let error = rt.call(function.clone(), args, SITE).err().unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
}

#[test]
fn real_trigonometry_preserves_exact_zero_and_inexact_special_values() {
    use number::Number;
    for (name, operation) in [
        ("sin", f64::sin as fn(f64) -> f64),
        ("cos", f64::cos),
        ("tan", f64::tan),
    ] {
        let exact = Number::parse("0").unwrap().trigonometric(name).unwrap();
        assert!(exact.equals(&Number::integer(usize::from(name == "cos"))));
        for input in [
            0.0,
            -0.0,
            0.5,
            -0.5,
            1.0,
            -1.0,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            f64::MAX,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            let Number::Inexact(actual) = Number::Inexact(input).trigonometric(name).unwrap()
            else {
                panic!()
            };
            let expected = operation(input);
            if expected.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_eq!(actual.to_bits(), expected.to_bits(), "{name}({input})");
            }
        }
        for source in ["1/2", "-1/2", "1", "-1", "1e200"] {
            let input = Number::parse(source).unwrap();
            let Number::Inexact(actual) = input.trigonometric(name).unwrap() else {
                panic!()
            };
            assert_eq!(actual.to_bits(), operation(input.as_f64()).to_bits());
        }
        let huge = Number::Exact(num_rational::BigRational::from_integer(
            num_bigint::BigInt::from(10u8).pow(400),
        ));
        let Number::Inexact(actual) = huge.trigonometric(name).unwrap() else {
            panic!()
        };
        assert!(actual.is_nan());
        let tiny = Number::Exact(num_rational::BigRational::new(
            num_bigint::BigInt::from(-1),
            num_bigint::BigInt::from(10u8).pow(400),
        ));
        let Number::Inexact(actual) = tiny.trigonometric(name).unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), operation(-0.0).to_bits());
    }
    assert!(Number::integer(0).trigonometric("unknown").is_err());
}

#[test]
fn trigonometric_native_functions_validate_unary_callbacks_and_source_errors() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["sin", "cos", "tan"] {
        let namespace = rt.get(env, "math", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        assert!(rt
            .call(function.clone(), vec![n("0")], SITE)
            .unwrap()
            .equals(&n(if name == "cos" { "1" } else { "0" })));
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        assert!(rt
            .method(Value::list(vec![]), "sort", vec![function.clone()], SITE)
            .err()
            .unwrap()
            .message
            .contains("function accepting 2 arguments"));
        for args in [
            vec![],
            vec![n("0"), n("1")],
            vec![Value::string("0")],
            vec![Value::Bool(false)],
            vec![Value::list(vec![])],
        ] {
            let error = rt.call(function.clone(), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
    }
}

#[test]
fn range_intersections_preserve_bound_positions_inclusion_and_shared_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Range", SITE).unwrap();
    let intersect = rt.member(namespace, "intersect", SITE).unwrap();
    for (left, right, expected) in [
        (op("..", "1", "3"), op("..", "3", "5"), op("..", "3", "3")),
        (op("..=", "1", "3"), op("..", "3", "5"), op("..=", "3", "3")),
        (op("..", "1", "3"), op("..", "4", "5"), Value::Bool(false)),
        (op("..", "3", "3"), op("..=", "1", "3"), op("..", "3", "3")),
        (op("..", "3", "3"), op("..=", "3", "3"), op("..", "3", "3")),
        (op("..", "3", "3"), op("..", "4", "4"), Value::Bool(false)),
        (op("..=", "1", "3"), op("..", "1", "3"), op("..", "1", "3")),
        (
            op("..=", "1", "3"),
            op("..=", "2", "3"),
            op("..=", "2", "3"),
        ),
        (
            op("..", "-5", "-1"),
            op("..=", "-3", "0"),
            op("..", "-3", "-1"),
        ),
    ] {
        let saved = (left.to_string(), right.to_string());
        assert!(rt
            .call(intersect.clone(), vec![left.clone(), right.clone()], SITE)
            .unwrap()
            .equals(&expected));
        assert!(rt
            .method(right.clone(), "intersect", vec![left.clone()], SITE)
            .unwrap()
            .equals(&expected));
        assert_eq!((left.to_string(), right.to_string()), saved);
    }
    let original = op("..=", "2", "4");
    let only = rt
        .call(intersect.clone(), vec![original.clone()], SITE)
        .unwrap();
    let receiver_only = rt
        .method(original.clone(), "intersect", vec![], SITE)
        .unwrap();
    let (Value::Range(a), Value::Range(b), Value::Range(c)) = (&original, &only, &receiver_only)
    else {
        panic!()
    };
    assert!(std::rc::Rc::ptr_eq(a, b));
    assert!(std::rc::Rc::ptr_eq(a, c));
    let from = |rt: &mut Runtime<'_>, value| {
        rt.call(Value::Builtin("Range.from"), vec![n(value)], SITE)
            .unwrap()
    };
    let lower = from(&mut rt, "1");
    let upper = from(&mut rt, "5");
    assert!(rt
        .call(intersect.clone(), vec![lower.clone(), upper.clone()], SITE)
        .unwrap()
        .equals(&upper));
    assert!(rt
        .call(
            intersect.clone(),
            vec![upper.clone(), lower.clone(), op("..=", "-2", "5")],
            SITE
        )
        .unwrap()
        .equals(&op("..=", "5", "5")));
    assert!(rt
        .call(
            intersect.clone(),
            vec![op("..=", "-2", "5"), upper, lower],
            SITE
        )
        .unwrap()
        .equals(&op("..=", "5", "5")));
    let huge = n(&format!("1{}", "0".repeat(400)));
    let end = binary("+", huge.clone(), n("5"), SITE).unwrap();
    let left = binary("..=", huge.clone(), end.clone(), SITE).unwrap();
    let right = binary("..", huge.clone(), end.clone(), SITE).unwrap();
    assert!(rt
        .call(intersect, vec![left, right.clone()], SITE)
        .unwrap()
        .equals(&right));
}

#[test]
fn range_intersection_validates_after_disjoint_results_and_accepts_variadic_callbacks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let intersect = Value::Builtin("Range.intersect");
    for args in [
        vec![n("1")],
        vec![op("..", "1", "2"), op("..", "3", "4"), n("1")],
        vec![op("..", "1", "2"), Value::Bool(false)],
    ] {
        let error = rt.call(intersect.clone(), args, SITE).err().unwrap();
        assert_eq!(error.to_string(), "unit.rhm:3:7: expected a range");
    }
    assert!(rt
        .call(intersect.clone(), vec![], SITE)
        .err()
        .unwrap()
        .message
        .contains("at least 1 arguments"));
    assert!(rt.method(n("1"), "intersect", vec![], SITE).is_err());
    let sequence = rt
        .method(op("..", "1", "3"), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(rt.call(intersect.clone(), vec![sequence], SITE).is_err());
    rt.method(Value::list(vec![]), "map", vec![intersect.clone()], SITE)
        .unwrap();
    rt.call(
        Value::Builtin("Function.map"),
        vec![intersect, Value::list(vec![]), Value::list(vec![])],
        SITE,
    )
    .unwrap();
}

#[test]
fn grapheme_counts_and_spans_use_extended_clusters_and_scalar_slice_bounds() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (text, count, span) in [
        ("", 0, 0),
        ("abc", 3, 1),
        ("éx", 2, 2),
        ("\r\nx", 2, 2),
        ("🇯🇵🇺🇸", 2, 2),
        ("👨‍👩‍👧‍👦!", 2, 7),
        ("👍🏽a", 2, 2),
        ("각a", 2, 3),
        ("1️⃣x", 2, 3),
        ("\0é", 2, 1),
        ("́̀x", 2, 2),
    ] {
        for (name, expected) in [("grapheme_count", count), ("grapheme_span", span)] {
            let text = Value::string(text);
            assert!(rt
                .method(text.clone(), name, vec![], SITE)
                .unwrap()
                .equals(&n(&expected.to_string())));
            let function = if name == "grapheme_count" {
                Value::Builtin("String.grapheme_count")
            } else {
                Value::Builtin("String.grapheme_span")
            };
            assert!(rt
                .call(function, vec![text], SITE)
                .unwrap()
                .equals(&n(&expected.to_string())));
        }
    }
    let text = Value::string("aé🇯🇵z");
    for (start, end, count, span) in [
        (0, 6, 4, 1),
        (1, 6, 3, 2),
        (1, 2, 1, 1),
        (2, 3, 1, 1),
        (3, 5, 1, 2),
        (4, 6, 2, 1),
        (6, 6, 0, 0),
    ] {
        for (name, expected) in [("grapheme_count", count), ("grapheme_span", span)] {
            assert!(rt
                .method(
                    text.clone(),
                    name,
                    vec![n(&start.to_string()), n(&end.to_string())],
                    SITE
                )
                .unwrap()
                .equals(&n(&expected.to_string())));
        }
    }
    // A long single cluster must be handled without a fixed look-behind limit.
    let long = format!("a{}b", "́".repeat(10000));
    assert!(rt
        .method(Value::string(&long), "grapheme_count", vec![], SITE)
        .unwrap()
        .equals(&n("2")));
    assert!(rt
        .method(Value::string(&long), "grapheme_span", vec![], SITE)
        .unwrap()
        .equals(&n("10001")));
}

#[test]
fn grapheme_functions_validate_bounds_types_sources_and_optional_callback_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["grapheme_count", "grapheme_span"] {
        let namespace = rt.get(env, "String", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        for args in [
            vec![],
            vec![Value::string("a"), n("0"), n("1"), n("2")],
            vec![n("1")],
            vec![Value::string("a"), n("-1")],
            vec![Value::string("a"), n("0.0")],
            vec![Value::string("a"), n("1/2")],
            vec![Value::string("a"), n("2")],
            vec![Value::string("a"), n("1"), n("0")],
            vec![Value::string("a"), n("0"), n("2")],
            vec![Value::string("a"), n(&format!("1{}", "0".repeat(400)))],
        ] {
            let error = rt.call(function.clone(), args, SITE).err().unwrap();
            assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        }
        assert!(rt.method(n("0"), name, vec![], SITE).is_err());
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        rt.call(
            Value::Builtin("Function.map"),
            vec![
                function.clone(),
                Value::list(vec![]),
                Value::list(vec![]),
                Value::list(vec![]),
            ],
            SITE,
        )
        .unwrap();
        assert!(rt
            .call(
                Value::Builtin("Function.map"),
                vec![
                    function,
                    Value::list(vec![]),
                    Value::list(vec![]),
                    Value::list(vec![]),
                    Value::list(vec![])
                ],
                SITE
            )
            .is_err());
    }
}

#[test]
fn inverse_trigonometry_checks_exact_domains_and_preserves_real_identities() {
    use number::Number;
    for (op, input) in [("asin", "0"), ("acos", "1"), ("atan", "0")] {
        assert!(Number::parse(input)
            .unwrap()
            .inverse_trigonometric(op)
            .unwrap()
            .equals(&Number::integer(0)));
    }
    for (op, function) in [
        ("asin", f64::asin as fn(f64) -> f64),
        ("acos", f64::acos),
        ("atan", f64::atan),
    ] {
        for value in [-1.0, -0.5, -0.0, 0.0, 0.5, 1.0, f64::NAN] {
            let Number::Inexact(actual) = Number::Inexact(value).inverse_trigonometric(op).unwrap()
            else {
                panic!()
            };
            let expected = function(value);
            if expected.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
    }
    for op in ["asin", "acos"] {
        let denominator = num_bigint::BigInt::from(10u8).pow(400);
        let near_one =
            num_rational::BigRational::new(&denominator + num_bigint::BigInt::from(1), denominator);
        for input in [
            Number::Exact(near_one.clone()),
            Number::Exact(-near_one),
            Number::Inexact(f64::INFINITY),
            Number::Inexact(f64::NEG_INFINITY),
        ] {
            assert!(input
                .inverse_trigonometric(op)
                .unwrap_err()
                .message
                .contains("complex results"));
        }
    }
    assert!(Number::integer(0).inverse_trigonometric("unknown").is_err());
}

#[test]
fn two_argument_atan_scales_exact_coordinates_and_preserves_signed_axes() {
    use number::Number;
    let huge = num_bigint::BigInt::from(10u8).pow(400);
    for scale in [
        num_rational::BigRational::from_integer(huge.clone()),
        num_rational::BigRational::new(num_bigint::BigInt::from(1), huge),
    ] {
        for (y, x) in [(1, 2), (-1, 2), (1, -2), (-1, -2), (1, 0), (-1, 0), (0, -1)] {
            let a = Number::Exact(&scale * num_bigint::BigInt::from(y));
            let b = Number::Exact(&scale * num_bigint::BigInt::from(x));
            let Number::Inexact(actual) = a.arctangent2(&b).unwrap() else {
                panic!()
            };
            assert!((actual - (y as f64).atan2(x as f64)).abs() < 1e-15);
        }
    }
    assert!(Number::integer(0).arctangent2(&Number::integer(0)).is_err());
    assert!(Number::integer(0)
        .arctangent2(&Number::Inexact(0.0))
        .unwrap()
        .equals(&Number::integer(0)));
    for y in [
        -0.0,
        0.0,
        1.0,
        -1.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        for x in [
            -0.0,
            0.0,
            1.0,
            -1.0,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            let Number::Inexact(actual) =
                Number::Inexact(y).arctangent2(&Number::Inexact(x)).unwrap()
            else {
                panic!()
            };
            let expected = y.atan2(x);
            if expected.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
    }
}

#[test]
fn inverse_trigonometry_checks_source_contracts_and_callback_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["asin", "acos", "atan"] {
        let namespace = rt.get(env, "math", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        let sorted = rt.method(Value::list(vec![]), "sort", vec![function.clone()], SITE);
        assert_eq!(sorted.is_ok(), name == "atan");
        for args in [
            vec![],
            vec![n("0"), n("1"), n("2")],
            vec![Value::string("0")],
        ] {
            assert!(rt
                .call(function.clone(), args, SITE)
                .err()
                .unwrap()
                .to_string()
                .starts_with("unit.rhm:3:7:"));
        }
    }
    assert!(rt
        .call(
            Value::Builtin("math.atan"),
            vec![n("0"), Value::string("1")],
            SITE
        )
        .is_err());
}

#[test]
fn exponential_preserves_exact_zero_and_float_special_values() {
    use number::Number;
    assert!(Number::integer(0).exponential().equals(&Number::integer(1)));
    for value in [
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.0,
        -1.0,
        709.0,
        710.0,
        -745.0,
        -746.0,
        f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        let Number::Inexact(actual) = Number::Inexact(value).exponential() else {
            panic!()
        };
        let expected = value.exp();
        if expected.is_nan() {
            assert!(actual.is_nan());
        } else {
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
    }
    let huge = num_bigint::BigInt::from(10u8).pow(400);
    for (value, expected) in [
        (
            num_rational::BigRational::from_integer(huge.clone()),
            f64::INFINITY,
        ),
        (num_rational::BigRational::from_integer(-huge.clone()), 0.0),
        (
            num_rational::BigRational::new(num_bigint::BigInt::from(1), huge),
            1.0,
        ),
    ] {
        let Number::Inexact(actual) = Number::Exact(value).exponential() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
}

#[test]
fn native_math_exports_pi_as_a_number_and_exp_as_a_checked_unary_function() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "math", SITE).unwrap();
    let pi = rt.member(namespace.clone(), "pi", SITE).unwrap();
    let Value::Number(number::Number::Inexact(value)) = &pi else {
        panic!("pi must be an inexact number")
    };
    assert_eq!(value.to_bits(), std::f64::consts::PI.to_bits());
    assert!(pi.equals(&rt.member(namespace.clone(), "pi", SITE).unwrap()));
    assert!(rt.call(pi.clone(), vec![], SITE).is_err());
    assert!(rt
        .method(Value::list(vec![]), "map", vec![pi], SITE)
        .is_err());
    let function = rt.member(namespace, "exp", SITE).unwrap();
    assert!(rt
        .call(function.clone(), vec![n("0")], SITE)
        .unwrap()
        .equals(&n("1")));
    rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
        .unwrap();
    assert!(rt
        .method(Value::list(vec![]), "sort", vec![function.clone()], SITE)
        .is_err());
    for args in [
        vec![],
        vec![n("0"), n("1")],
        vec![Value::string("0")],
        vec![Value::Bool(false)],
    ] {
        let error = rt.call(function.clone(), args, SITE).err().unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
}

#[test]
fn real_logarithms_preserve_exact_identities_float_behavior_and_domain_errors() {
    use number::Number;
    assert!(Number::integer(1)
        .logarithm(None)
        .unwrap()
        .equals(&Number::integer(0)));
    for value in [
        0.0,
        -0.0,
        0.5,
        1.0,
        2.0,
        f64::from_bits(1),
        f64::MAX,
        f64::INFINITY,
        f64::NAN,
    ] {
        let input = Number::Inexact(value);
        let Number::Inexact(actual) = input.logarithm(None).unwrap() else {
            panic!()
        };
        let expected = value.ln();
        if expected.is_nan() {
            assert!(actual.is_nan());
        } else {
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
        for base in [0.0, -0.0, 0.5, 1.0, 2.0, f64::INFINITY, f64::NAN] {
            let Number::Inexact(actual) = input.logarithm(Some(&Number::Inexact(base))).unwrap()
            else {
                panic!()
            };
            let expected = value.ln() / base.ln();
            if expected.is_nan() {
                assert!(actual.is_nan());
            } else {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
    }
    for input in ["0", "-1", "-1/2", "#neginf"] {
        assert!(Number::parse(input).unwrap().logarithm(None).is_err());
    }
    for base in ["0", "1", "-1", "#neginf"] {
        assert!(Number::integer(2)
            .logarithm(Some(&Number::parse(base).unwrap()))
            .is_err());
    }
    assert!(Number::integer(1)
        .logarithm(Some(&Number::Inexact(f64::NAN)))
        .unwrap()
        .equals(&Number::integer(0)));
    assert!(binary("/", n("1.0"), n("0.0"), SITE)
        .unwrap()
        .equals(&n("#inf")));
    assert!(binary("/", n("1"), n("0"), SITE).is_err());
}

#[test]
fn exact_logarithms_scale_overflowing_and_underflowing_inputs_before_host_math() {
    use number::Number;
    let ten = num_bigint::BigInt::from(10u8).pow(400);
    for (input, expected) in [
        (
            num_rational::BigRational::from_integer(ten.clone()),
            400.0 * 10.0f64.ln(),
        ),
        (
            num_rational::BigRational::new(num_bigint::BigInt::from(1), ten),
            -400.0 * 10.0f64.ln(),
        ),
    ] {
        let Number::Inexact(actual) = Number::Exact(input).logarithm(None).unwrap() else {
            panic!()
        };
        assert!((actual - expected).abs() < 1e-12);
    }
    let two = num_bigint::BigInt::from(1) << 4096usize;
    let large = Number::Exact(num_rational::BigRational::from_integer(two.clone()));
    let small = Number::Exact(num_rational::BigRational::new(
        num_bigint::BigInt::from(1),
        two,
    ));
    for (input, expected) in [
        (large, 4096.0 * std::f64::consts::LN_2),
        (small, -4096.0 * std::f64::consts::LN_2),
    ] {
        let Number::Inexact(actual) = input.logarithm(None).unwrap() else {
            panic!()
        };
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    // Ordinary finite exact conversion retains its documented binary64 rounding.
    let denominator = num_bigint::BigInt::from(1) << 100usize;
    let near = Number::Exact(num_rational::BigRational::new(
        &denominator + num_bigint::BigInt::from(1),
        denominator,
    ));
    assert!(near.logarithm(None).unwrap().equals(&Number::Inexact(0.0)));
}

#[test]
fn logarithm_callbacks_and_errors_preserve_optional_arity_and_source_sites() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "math", SITE).unwrap();
    let log = rt.member(namespace, "log", SITE).unwrap();
    assert!(rt
        .call(log.clone(), vec![n("1")], SITE)
        .unwrap()
        .equals(&n("0")));
    rt.method(Value::list(vec![]), "map", vec![log.clone()], SITE)
        .unwrap();
    rt.method(Value::list(vec![]), "sort", vec![log.clone()], SITE)
        .unwrap();
    for args in [
        vec![],
        vec![n("1"), n("2"), n("3")],
        vec![Value::string("1")],
        vec![n("1"), Value::string("2")],
        vec![n("0")],
        vec![n("-1")],
        vec![n("2"), n("1")],
    ] {
        assert!(rt
            .call(log.clone(), args, SITE)
            .err()
            .unwrap()
            .to_string()
            .starts_with("unit.rhm:3:7:"));
    }
}

#[test]
fn finite_range_constructor_values_match_operators_and_keep_arbitrary_precision() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for (name, op) in [("from_to", ".."), ("from_to_inclusive", "..=")] {
        let namespace = rt.get(env, "Range", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        for (start, end) in [("1", "3"), ("-5", "-1"), ("0", "0"), ("4/2", "6/2")] {
            let a = n(start);
            let b = n(end);
            assert!(rt
                .call(function.clone(), vec![a.clone(), b.clone()], SITE)
                .unwrap()
                .equals(&binary(op, a, b, SITE).unwrap()));
        }
        let huge = n(&format!("1{}", "0".repeat(400)));
        let end = binary("+", huge.clone(), n("2"), SITE).unwrap();
        let range = rt
            .call(function, vec![huge.clone(), end.clone()], SITE)
            .unwrap();
        assert!(range.equals(&binary(op, huge, end, SITE).unwrap()));
        let values = rt.method(range, "to_list", vec![], SITE).unwrap();
        assert!(rt
            .method(values, "length", vec![], SITE)
            .unwrap()
            .equals(&n(if op == ".." { "2" } else { "3" })));
    }
}

#[test]
fn finite_range_constructor_contracts_validate_bounds_and_two_argument_callbacks() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["from_to", "from_to_inclusive"] {
        let namespace = rt.get(env, "Range", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        for args in [
            vec![],
            vec![n("1")],
            vec![n("1"), n("2"), n("3")],
            vec![n("3"), n("1")],
            vec![n("1.0"), n("3")],
            vec![n("1"), n("3/2")],
            vec![n("1"), Value::string("3")],
            vec![n("#inf"), n("3")],
        ] {
            assert!(rt
                .call(function.clone(), args, SITE)
                .err()
                .unwrap()
                .to_string()
                .starts_with("unit.rhm:3:7:"));
        }
        assert!(rt
            .method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .is_err());
        rt.call(
            Value::Builtin("Function.map"),
            vec![function, Value::list(vec![]), Value::list(vec![])],
            SITE,
        )
        .unwrap();
    }
}

#[test]
fn character_iso_control_classifies_every_unicode_scalar_in_both_call_forms() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for scalar in 0..=0x10ffff {
        let Some(c) = char::from_u32(scalar) else {
            continue;
        };
        let expected = Value::Bool(scalar < 32 || (127..160).contains(&scalar));
        let receiver = rt
            .method(Value::Char(c), "is_iso_control", vec![], SITE)
            .unwrap();
        let function = rt
            .call(
                Value::Builtin("Char.is_iso_control"),
                vec![Value::Char(c)],
                SITE,
            )
            .unwrap();
        assert!(receiver.equals(&expected), "U+{scalar:04X}");
        assert!(function.equals(&expected), "U+{scalar:04X}");
    }
}

#[test]
fn character_iso_control_rejects_wrong_types_and_arity_with_source_sites() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for args in [
        vec![],
        vec![Value::Char('a'), Value::Char('b')],
        vec![n("0")],
        vec![Value::string("a")],
    ] {
        let error = rt
            .call(Value::Builtin("Char.is_iso_control"), args, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
    }
    assert!(rt.method(n("0"), "is_iso_control", vec![], SITE).is_err());
    assert!(rt
        .method(Value::Char('a'), "is_iso_control", vec![n("0")], SITE)
        .is_err());
}

#[test]
fn real_components_preserve_exact_numbers_and_classify_huge_and_tiny_angles() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for text in [
        "0".to_owned(),
        "1".to_owned(),
        "-1".to_owned(),
        "2/3".to_owned(),
        "-2/3".to_owned(),
        format!("1{}", "0".repeat(400)),
        format!("-1{}", "0".repeat(400)),
        format!("1/1{}", "0".repeat(400)),
        format!("-1/1{}", "0".repeat(400)),
    ] {
        let input = n(&text);
        let real = rt
            .call(Value::Builtin("math.real_part"), vec![input.clone()], SITE)
            .unwrap();
        assert!(real.equals(&input), "{text}");
        let imaginary = rt
            .call(Value::Builtin("math.imag_part"), vec![input.clone()], SITE)
            .unwrap();
        assert!(imaginary.equals(&n("0")));
        let magnitude = rt
            .call(Value::Builtin("math.magnitude"), vec![input.clone()], SITE)
            .unwrap();
        assert!(magnitude.equals(&n(text.trim_start_matches('-'))));
        let angle = rt.call(Value::Builtin("math.angle"), vec![input], SITE);
        if text == "0" {
            assert_eq!(
                angle.err().unwrap().to_string(),
                "unit.rhm:3:7: math.angle is undefined for exact zero"
            );
        } else {
            assert!(angle.unwrap().equals(&if text.starts_with('-') {
                Value::Number(number::Number::Inexact(std::f64::consts::PI))
            } else {
                n("0")
            }));
        }
    }
}

#[test]
fn real_components_preserve_float_bits_and_signed_zero_phase() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for x in [
        0.0_f64,
        -0.0,
        1.0,
        -1.0,
        f64::from_bits(1),
        -f64::from_bits(1),
        f64::MIN_POSITIVE,
        -f64::MAX,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::from_bits(0x7ff8000000000123),
        f64::from_bits(0xfff8000000000456),
    ] {
        let input = Value::Number(number::Number::Inexact(x));
        let real = rt
            .call(Value::Builtin("math.real_part"), vec![input.clone()], SITE)
            .unwrap();
        let Value::Number(number::Number::Inexact(real)) = real else {
            panic!("real part must stay inexact")
        };
        assert_eq!(real.to_bits(), x.to_bits());
        assert!(rt
            .call(Value::Builtin("math.imag_part"), vec![input.clone()], SITE)
            .unwrap()
            .equals(&n("0")));
        let magnitude = rt
            .call(Value::Builtin("math.magnitude"), vec![input.clone()], SITE)
            .unwrap();
        let Value::Number(number::Number::Inexact(magnitude)) = magnitude else {
            panic!("magnitude must stay inexact")
        };
        assert_eq!(magnitude.to_bits(), x.abs().to_bits());
        let angle = rt
            .call(Value::Builtin("math.angle"), vec![input], SITE)
            .unwrap();
        if x.is_nan() {
            assert!(matches!(angle, Value::Number(number::Number::Inexact(a)) if a.is_nan()));
        } else if x.is_sign_negative() {
            assert!(angle.equals(&Value::Number(number::Number::Inexact(
                std::f64::consts::PI
            ))));
        } else {
            assert!(angle.equals(&n("0")));
        }
    }
}

#[test]
fn real_components_validate_unary_arity_and_number_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for name in [
        "math.real_part",
        "math.imag_part",
        "math.magnitude",
        "math.angle",
    ] {
        for args in [
            vec![],
            vec![n("1"), n("2")],
            vec![Value::Bool(false)],
            vec![Value::string("1")],
            vec![Value::list(vec![])],
        ] {
            let error = rt
                .call(Value::Builtin(name), args, SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
        }
    }
}

#[test]
fn inline_type_check_helper_uses_primitive_predicates_and_returns_unit() {
    for (value, annotation) in [
        (Value::Void, "Any"),
        (Value::Void, "True"),
        (Value::Bool(false), "False"),
        (n("1/2"), "Rational"),
        (n("-0.0"), "Flonum"),
        (n("#nan"), "Number"),
        (Value::list(vec![n("1")]), "NonemptyList"),
    ] {
        check_type(value, annotation, SITE).unwrap();
    }
}

#[test]
fn inline_type_check_helper_reports_annotation_value_and_check_location() {
    for (value, annotation, expected) in [
        (n("1.0"), "Int", "check failed: expected Int; given 1.0"),
        (
            Value::string("wrong"),
            "Number",
            "check failed: expected Number; given \"wrong\"",
        ),
        (
            Value::list(vec![]),
            "NonemptyList",
            "check failed: expected NonemptyList; given []",
        ),
        (
            Value::Void,
            "Never",
            "check failed: expected Never; given #void",
        ),
        (
            n("0"),
            "Missing",
            "unsupported primitive annotation Missing",
        ),
    ] {
        let error = check_type(value, annotation, SITE).unwrap_err();
        assert_eq!(error.to_string(), format!("unit.rhm:3:7: {expected}"));
    }
}

#[test]
fn signed_numeric_annotations_match_exact_float_and_nonnumeric_boundaries() {
    let names = [
        "PosInt",
        "NegInt",
        "NonnegInt",
        "PosReal",
        "NegReal",
        "NonnegReal",
    ];
    for (value, expected) in [
        (n("0"), [false, false, true, false, false, true]),
        (n("1"), [true, false, true, true, false, true]),
        (n("-1"), [false, true, false, false, true, false]),
        (n("1/2"), [false, false, false, true, false, true]),
        (n("-1/2"), [false, false, false, false, true, false]),
        (n("1.0"), [false, false, false, true, false, true]),
        (n("-1.0"), [false, false, false, false, true, false]),
        (n("0.0"), [false, false, false, false, false, true]),
        (n("-0.0"), [false, false, false, false, false, true]),
        (n("#inf"), [false, false, false, true, false, true]),
        (n("#neginf"), [false, false, false, false, true, false]),
        (n("#nan"), [false; 6]),
        (Value::Bool(true), [false; 6]),
        (Value::string("1"), [false; 6]),
        (Value::Char('1'), [false; 6]),
        (Value::list(vec![]), [false; 6]),
        (Value::Void, [false; 6]),
    ] {
        for (name, expected) in names.into_iter().zip(expected) {
            assert_eq!(
                annotation_matches(&value, name).unwrap(),
                expected,
                "{name}: {value}"
            );
        }
        assert_eq!(
            annotation_matches(&value, "NonnegInt").unwrap(),
            annotation_matches(&value, "Nat").unwrap()
        );
    }
}

#[test]
fn signed_numeric_annotations_do_not_round_exact_extremes_or_float_subnormals() {
    for (text, positive, integer) in [
        (format!("1{}", "0".repeat(400)), true, true),
        (format!("-1{}", "0".repeat(400)), false, true),
        (format!("1/1{}", "0".repeat(400)), true, false),
        (format!("-1/1{}", "0".repeat(400)), false, false),
    ] {
        let value = n(&text);
        assert_eq!(annotation_matches(&value, "PosReal").unwrap(), positive);
        assert_eq!(annotation_matches(&value, "NegReal").unwrap(), !positive);
        assert_eq!(
            annotation_matches(&value, "PosInt").unwrap(),
            positive && integer
        );
        assert_eq!(
            annotation_matches(&value, "NegInt").unwrap(),
            !positive && integer
        );
        assert_eq!(annotation_matches(&value, "NonnegReal").unwrap(), positive);
    }
    for bits in [
        1_u64,
        0x8000000000000001,
        0x7fefffffffffffff,
        0xffefffffffffffff,
    ] {
        let x = f64::from_bits(bits);
        let value = Value::Number(number::Number::Inexact(x));
        let name = if x.is_sign_positive() {
            "PosReal"
        } else {
            "NegReal"
        };
        let checked = check_annotation(value, name, SITE).unwrap();
        let Value::Number(number::Number::Inexact(x)) = checked else {
            panic!()
        };
        assert_eq!(x.to_bits(), bits);
    }
    let checked = check_annotation(n("-0.0"), "NonnegReal", SITE).unwrap();
    assert!(checked.equals(&n("-0.0")));
}

#[test]
fn checked_tail_transfers_run_on_a_small_rust_stack() {
    fn countdown(rt: &mut Runtime<'_>, env: EnvId, args: Vec<Value>) -> Result<Step> {
        let step = if args[0].equals(&n("0")) {
            Step::Return(n("1"))
        } else {
            Step::TailCall {
                function: rt.get(env, "countdown", SITE)?,
                args: vec![binary("-", args[0].clone(), n("1"), SITE)?],
                site: SITE,
            }
        };
        check_result_step(step, "PosInt", SITE)
    }
    std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| {
            let mut output = Vec::new();
            let mut rt = Runtime::new(&mut output);
            let env = rt.scope(None);
            let function = Value::function(1, env, countdown);
            rt.bind(env, "countdown", function.clone());
            assert!(rt
                .call(function, vec![n("20000")], SITE)
                .unwrap()
                .equals(&n("1")));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn checked_tail_results_include_builtins_compositions_and_inner_first_failure_sites() {
    const INNER: Site = Site {
        file: "inner.rhm",
        line: 2,
        column: 4,
    };
    const OUTER: Site = Site {
        file: "outer.rhm",
        line: 3,
        column: 5,
    };
    fn inner_failure(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        let step = Step::TailCall {
            function: Value::Builtin("List"),
            args: vec![],
            site: SITE,
        };
        check_result_step(check_result_step(step, "String", INNER)?, "Int", OUTER)
    }
    fn outer_failure(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        let step = Step::TailCall {
            function: Value::Builtin("List"),
            args: vec![],
            site: SITE,
        };
        check_result_step(check_result_step(step, "List", INNER)?, "Int", OUTER)
    }
    fn composed(rt: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        let function = rt.compose(Value::Builtin("List"), Value::Builtin("List"), SITE)?;
        check_result_step(
            Step::TailCall {
                function,
                args: vec![],
                site: SITE,
            },
            "Int",
            OUTER,
        )
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for (code, expected) in [
        (
            inner_failure as Code,
            "inner.rhm:2:4: function result annotation failed: expected String; given []",
        ),
        (
            outer_failure as Code,
            "outer.rhm:3:5: function result annotation failed: expected Int; given []",
        ),
        (
            composed as Code,
            "outer.rhm:3:5: function result annotation failed: expected Int; given [[]]",
        ),
    ] {
        let function = Value::function(0, env, code);
        for _ in 0..300 {
            assert_eq!(
                rt.call(function.clone(), vec![], SITE)
                    .err()
                    .unwrap()
                    .to_string(),
                expected
            );
            assert!(rt
                .call(Value::Builtin("List"), vec![], SITE)
                .unwrap()
                .equals(&Value::list(vec![])));
        }
    }
}

#[test]
fn checked_immediate_steps_preserve_values_and_report_direct_contract_failures() {
    for value in [n("-0.0"), n("#nan"), Value::list(vec![n("1")])] {
        let step = check_result_step(Step::Return(value.clone()), "Any", SITE).unwrap();
        let Step::Return(checked) = step else {
            panic!()
        };
        assert!(checked.equals(&value));
    }
    let error = check_result_step(Step::Return(n("1.0")), "Int", SITE)
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unit.rhm:3:7: function result annotation failed: expected Int; given 1.0"
    );
}

#[test]
fn list_sequence_wrappers_share_storage_keep_identity_and_fresh_fused_cursors() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let list = Value::list(vec![Value::string("λ"), n("2"), Value::list(vec![n("3")])]);
    let Value::List(storage) = &list else {
        panic!()
    };
    assert_eq!(Rc::strong_count(storage), 1);
    let sequence = rt
        .method(list.clone(), "to_sequence", vec![], SITE)
        .unwrap();
    assert_eq!(Rc::strong_count(storage), 2);
    assert!(sequence.equals(&sequence.clone()));
    assert!(!sequence.equals(
        &rt.method(list.clone(), "to_sequence", vec![], SITE)
            .unwrap()
    ));
    assert!(!sequence.equals(&list));
    assert!(!annotation_matches(&sequence, "List").unwrap());
    assert!(!annotation_matches(&sequence, "NonemptyList").unwrap());
    let mut left = iteration_sequence(sequence.clone(), SITE).unwrap();
    let mut right = iteration_sequence(sequence.clone(), SITE).unwrap();
    assert_eq!(Rc::strong_count(storage), 4);
    assert!(left.next().unwrap().equals(&storage[0]));
    assert!(left.next().unwrap().equals(&storage[1]));
    assert!(right.next().unwrap().equals(&storage[0]));
    assert!(left.next().unwrap().equals(&storage[2]));
    assert!(left.next().is_none());
    assert!(left.next().is_none());
    assert_eq!(right.count(), 2);
    drop(left);
    assert_eq!(Rc::strong_count(storage), 2);
    assert_eq!(
        iteration_sequence(sequence.clone(), SITE).unwrap().count(),
        3
    );
    assert_eq!(sequence.to_string(), "Sequence.make(...)");
}

#[test]
fn list_sequence_empty_cursors_and_contracts_preserve_other_sequence_dispatch() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let empty = rt
        .method(Value::list(vec![]), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(iteration_sequence(empty, SITE).unwrap().next().is_none());
    let string = rt
        .method(Value::string("λ😀"), "to_sequence", vec![], SITE)
        .unwrap();
    assert_eq!(iteration_sequence(string, SITE).unwrap().count(), 2);
    let range = binary("..", n("1"), n("4"), SITE).unwrap();
    let range = rt.method(range, "to_sequence", vec![], SITE).unwrap();
    assert_eq!(iteration_sequence(range, SITE).unwrap().count(), 3);
    let error = rt
        .method(n("1"), "to_sequence", vec![], SITE)
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unit.rhm:3:7: to_sequence expects a list, string or range"
    );
    assert!(rt
        .method(Value::list(vec![]), "to_sequence", vec![n("1")], SITE)
        .is_err());
}

#[test]
fn sequence_annotations_match_iterable_values_without_instantiating_or_copying_them() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for source in [
        Value::list(vec![]),
        Value::list(vec![Value::Bool(false), Value::Void]),
        Value::string(""),
        Value::string("λ😀"),
        binary("..", n("2"), n("2"), SITE).unwrap(),
        binary("..", n("1"), n("4"), SITE).unwrap(),
        rt.call(Value::Builtin("Range.from"), vec![n("0")], SITE)
            .unwrap(),
    ] {
        let wrapper = rt
            .method(source.clone(), "to_sequence", vec![], SITE)
            .unwrap();
        for original in [source, wrapper] {
            assert!(annotation_matches(&original, "Sequence").unwrap());
            for checked in [
                check_annotation(original.clone(), "Sequence", SITE).unwrap(),
                check_parameter_annotation(original.clone(), "Sequence", SITE).unwrap(),
                check_result_annotation(original.clone(), "Sequence", SITE).unwrap(),
            ] {
                assert!(checked.equals(&original));
                let shared = match (&original, &checked) {
                    (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b),
                    (Value::String(a), Value::String(b)) => Rc::ptr_eq(a, b),
                    (Value::Range(a), Value::Range(b)) => Rc::ptr_eq(a, b),
                    (Value::ListSequence(a), Value::ListSequence(b)) => Rc::ptr_eq(a, b),
                    (Value::StringSequence(a), Value::StringSequence(b)) => Rc::ptr_eq(a, b),
                    (Value::RangeSequence(a), Value::RangeSequence(b)) => Rc::ptr_eq(a, b),
                    _ => false,
                };
                assert!(shared);
                assert!(iteration_sequence(checked, SITE).is_ok());
            }
            check_type(original.clone(), "Sequence", SITE).unwrap();
            let mut cursor = iteration_sequence(original.clone(), SITE).unwrap();
            let first = cursor.next();
            check_annotation(original.clone(), "Sequence", SITE).unwrap();
            let again = iteration_sequence(original, SITE).unwrap().next();
            assert!(match (first, again) {
                (None, None) => true,
                (Some(a), Some(b)) => a.equals(&b),
                _ => false,
            });
        }
    }
    assert!(output.is_empty());
}

#[test]
fn sequence_annotations_reject_noniterables_with_the_original_contract_context() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let function = Value::function(1, env, |_, _, _| Ok(Step::Return(Value::Void)));
    let composed = rt
        .compose(function.clone(), function.clone(), SITE)
        .unwrap();
    for value in [
        n("0"),
        n("1.0"),
        Value::Bool(false),
        Value::Bool(true),
        Value::Void,
        Value::Char('λ'),
        Value::Symbol("s".into()),
        Value::Keyword("k".into()),
        Value::Builtin("List"),
        function,
        composed,
        rt.get(env, "math", SITE).unwrap(),
    ] {
        assert!(!annotation_matches(&value, "Sequence").unwrap());
        assert!(iteration_sequence(value.clone(), SITE).is_err());
        for (result, context) in [
            (
                check_annotation(value.clone(), "Sequence", SITE),
                "annotation check failed",
            ),
            (
                check_parameter_annotation(value.clone(), "Sequence", SITE),
                "function parameter annotation failed",
            ),
            (
                check_result_annotation(value.clone(), "Sequence", SITE),
                "function result annotation failed",
            ),
        ] {
            let error = result.err().unwrap().to_string();
            assert!(error.starts_with("unit.rhm:3:7: "), "{error}");
            assert!(
                error.contains(&format!("{context}: expected Sequence; given")),
                "{error}"
            );
        }
        assert!(check_type(value, "Sequence", SITE)
            .unwrap_err()
            .to_string()
            .contains("check failed: expected Sequence"));
    }
    assert!(annotation_matches(&Value::list(vec![]), "Sequenceable").is_err());
}

#[test]
fn integer_string_formatter_preserves_exact_precision_sign_and_unary_callback_metadata() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    let formatter = rt.member(namespace, "from_int", SITE).unwrap();
    for (source, expected) in [
        ("0", "0"),
        ("-0", "0"),
        ("-42", "-42"),
        ("+42", "42"),
        ("0xff", "255"),
        ("-0x100", "-256"),
        ("6/3", "2"),
        ("9007199254740993", "9007199254740993"),
        ("-18446744073709551616", "-18446744073709551616"),
    ] {
        let value = rt.call(formatter.clone(), vec![n(source)], SITE).unwrap();
        assert!(matches!(value, Value::String(_)));
        assert_eq!(value.to_string(), expected);
    }
    for expected in [
        format!("1{}7", "0".repeat(400)),
        format!("-9{}1", "0".repeat(400)),
    ] {
        assert_eq!(
            rt.call(formatter.clone(), vec![n(&expected)], SITE)
                .unwrap()
                .to_string(),
            expected
        );
    }
    let mapped = rt
        .call(
            Value::Builtin("Function.map"),
            vec![formatter.clone(), Value::list(vec![n("1"), n("-2")])],
            SITE,
        )
        .unwrap();
    assert!(mapped.equals(&Value::list(vec![Value::string("1"), Value::string("-2")])));
    // Callback arity validation occurs even when there are no elements.
    for args in [
        vec![formatter.clone(), Value::list(vec![]), Value::list(vec![])],
        vec![formatter],
    ] {
        assert!(rt.call(Value::Builtin("Function.map"), args, SITE).is_err());
    }
    assert!(output.is_empty());
}

#[test]
fn integer_string_formatter_rejects_inexact_numbers_nonintegers_and_wrong_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for value in [
        n("1.0"),
        n("-0.0"),
        n("1/2"),
        n("#inf"),
        n("#nan"),
        Value::string("1"),
        Value::Char('1'),
        Value::Bool(false),
        Value::Void,
        Value::list(vec![]),
        Value::Builtin("List"),
    ] {
        let error = rt
            .call(Value::Builtin("String.from_int"), vec![value], SITE)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "unit.rhm:3:7: String.from_int expected an exact integer"
        );
    }
    for args in [vec![], vec![n("1"), n("2")]] {
        let error = rt
            .call(Value::Builtin("String.from_int"), args, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.starts_with("unit.rhm:3:7: expected 1 arguments; got"),
            "{error}"
        );
    }
}

#[test]
fn mutable_boxes_share_identity_and_preserve_arbitrary_values_and_short_borrows() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let box_value = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let alias = box_value.clone();
    assert!(box_value.equals(&alias));
    assert!(!box_value.equals(&rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap()));
    for annotation in ["Box", "MutableBox"] {
        assert!(check_annotation(box_value.clone(), annotation, SITE)
            .unwrap()
            .equals(&alias));
    }
    for annotation in ["List", "Sequence", "Function", "Number"] {
        assert!(!annotation_matches(&box_value, annotation).unwrap());
    }
    let contents = Value::list(vec![Value::string("λ"), Value::Bool(false)]);
    rt.assign_box(alias.clone(), contents.clone(), SITE)
        .unwrap();
    let retrieved = rt.member(box_value.clone(), "value", SITE).unwrap();
    let (Value::List(a), Value::List(b)) = (&contents, &retrieved) else {
        panic!()
    };
    assert!(Rc::ptr_eq(a, b));
    // A property is a stored value, not a bound method; call dispatch returns
    // the original callback and releases the borrow before it can mutate the box.
    let callback = Value::Builtin("Box");
    rt.assign_box(alias.clone(), callback.clone(), SITE)
        .unwrap();
    let target = rt.call_member(&box_value, "value", SITE).unwrap().unwrap();
    assert!(target.equals(&callback));
    let nested = rt.call(target, vec![alias.clone()], SITE).unwrap();
    assert!(rt.member(nested, "value", SITE).unwrap().equals(&alias));
    // Self-reference is valid, with identity comparison and an opaque printer.
    rt.assign_box(alias.clone(), box_value.clone(), SITE)
        .unwrap();
    assert!(rt
        .member(alias.clone(), "value", SITE)
        .unwrap()
        .equals(&box_value));
    assert_eq!(alias.to_string(), "Box(...)");
    assert_eq!(Value::list(vec![alias.clone()]).to_string(), "[Box(...)]");
    // Break the cycle explicitly; this runtime has no cycle collector yet.
    rt.assign_box(alias, Value::Void, SITE).unwrap();
    assert!(output.is_empty());
}

#[test]
fn mutable_box_arity_wrong_receivers_and_annotations_report_source_errors() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for args in [vec![], vec![n("1"), n("2")]] {
        assert!(rt
            .call(Value::Builtin("Box"), args, SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("expected 1 arguments"));
    }
    for value in [
        n("1"),
        Value::Void,
        Value::list(vec![]),
        Value::Builtin("Box"),
    ] {
        assert_eq!(
            rt.member(value.clone(), "value", SITE)
                .err()
                .unwrap()
                .to_string(),
            "unit.rhm:3:7: box property expected a box"
        );
        assert_eq!(
            rt.assign_box(value.clone(), n("2"), SITE)
                .unwrap_err()
                .to_string(),
            "unit.rhm:3:7: box property assignment expected a mutable box"
        );
        for annotation in ["Box", "MutableBox"] {
            assert!(!annotation_matches(&value, annotation).unwrap());
            assert!(check_parameter_annotation(value.clone(), annotation, SITE).is_err());
            assert!(check_result_annotation(value.clone(), annotation, SITE).is_err());
        }
    }
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![
                Value::Builtin("Box"),
                Value::list(vec![]),
                Value::list(vec![])
            ],
            SITE
        )
        .is_err());
    let env = rt.scope(None);
    let module = Value::module(env, vec!["value".to_owned()]);
    rt.bind(env, "value", n("42"));
    assert!(rt.member(module, "value", SITE).unwrap().equals(&n("42")));
}

#[test]
fn box_snapshots_reuse_immutable_identity_and_copies_are_fresh_mutable_shallow_cells() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let contents = Value::list(vec![Value::string("λ"), n("2")]);
    let source = rt
        .call(Value::Builtin("Box"), vec![contents.clone()], SITE)
        .unwrap();
    let frozen = rt.method(source.clone(), "snapshot", vec![], SITE).unwrap();
    let again = rt.method(frozen.clone(), "snapshot", vec![], SITE).unwrap();
    let copied = rt.method(frozen.clone(), "copy", vec![], SITE).unwrap();
    let second_copy = rt.method(source.clone(), "copy", vec![], SITE).unwrap();
    let (Value::Box(a), Value::Box(b), Value::Box(c), Value::Box(d)) =
        (&source, &frozen, &again, &copied)
    else {
        panic!()
    };
    assert!(!Rc::ptr_eq(a, b));
    assert!(Rc::ptr_eq(b, c));
    assert!(!Rc::ptr_eq(b, d));
    assert!(!copied.equals(&source));
    assert!(!copied.equals(&second_copy));
    for cell in [source.clone(), frozen.clone(), copied.clone()] {
        let value = rt.member(cell, "value", SITE).unwrap();
        let (Value::List(a), Value::List(b)) = (&contents, &value) else {
            panic!()
        };
        assert!(Rc::ptr_eq(a, b));
    }
    for (value, mutable) in [
        (source.clone(), true),
        (frozen.clone(), false),
        (copied.clone(), true),
    ] {
        assert!(annotation_matches(&value, "Box").unwrap());
        assert_eq!(annotation_matches(&value, "MutableBox").unwrap(), mutable);
        assert_eq!(
            annotation_matches(&value, "ImmutableBox").unwrap(),
            !mutable
        );
        let annotation = if mutable {
            "MutableBox"
        } else {
            "ImmutableBox"
        };
        assert!(check_result_annotation(value.clone(), annotation, SITE)
            .unwrap()
            .equals(&value));
    }
    rt.assign_box(source.clone(), n("3"), SITE).unwrap();
    rt.assign_box(copied.clone(), n("4"), SITE).unwrap();
    assert!(rt
        .member(frozen.clone(), "value", SITE)
        .unwrap()
        .equals(&contents));
    assert!(rt.member(copied, "value", SITE).unwrap().equals(&n("4")));
    assert_eq!(
        rt.assign_box(frozen.clone(), n("9"), SITE)
            .unwrap_err()
            .to_string(),
        "unit.rhm:3:7: cannot assign to an immutable box"
    );
    assert!(rt
        .member(frozen.clone(), "value", SITE)
        .unwrap()
        .equals(&contents));
    assert_eq!(frozen.to_string(), "Box(...)");
    assert!(output.is_empty());
}

#[test]
fn immutable_box_equality_checks_contents_and_stops_at_mutable_identity_boundaries() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    fn freeze(rt: &mut Runtime<'_>, value: Value) -> Value {
        let cell = rt.call(Value::Builtin("Box"), vec![value], SITE).unwrap();
        rt.method(cell, "snapshot", vec![], SITE).unwrap()
    }
    let a = freeze(&mut rt, Value::list(vec![n("1"), Value::string("a")]));
    let b = freeze(&mut rt, Value::list(vec![n("1"), Value::string("a")]));
    assert!(a.equals(&b));
    assert!(freeze(&mut rt, a).equals(&freeze(&mut rt, b)));
    assert!(!freeze(&mut rt, n("1")).equals(&freeze(&mut rt, n("1.0"))));
    let child = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let other = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    assert!(!freeze(&mut rt, child.clone()).equals(&freeze(&mut rt, other)));
    // Snapshots preserve a mutable child by identity, even when the child
    // points back to the containing immutable snapshot.
    let left = freeze(&mut rt, child.clone());
    rt.assign_box(child.clone(), left.clone(), SITE).unwrap();
    let right = freeze(&mut rt, child.clone());
    assert!(left.equals(&right));
    assert!(rt.member(left, "value", SITE).unwrap().equals(&child));
    rt.assign_box(child, Value::Void, SITE).unwrap();
    for name in ["copy", "snapshot"] {
        assert!(rt
            .method(n("1"), name, vec![], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("box copy/snapshot expected a box"));
        assert!(rt
            .method(right.clone(), name, vec![n("1")], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("expected 0 arguments; got 1"));
    }
    assert!(!annotation_matches(&Value::Void, "ImmutableBox").unwrap());
}

#[test]
fn box_namespace_prefix_lookup_keeps_constructor_aliases_and_lexical_shadows_distinct() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let constructor = rt.get(env, "Box", SITE).unwrap();
    assert!(constructor.equals(&Value::Builtin("Box")));
    assert!(rt.member(constructor, "value", SITE).is_err());
    let prefix = rt.get_member_prefix(env, "Box", SITE).unwrap();
    let get = rt.member(prefix.clone(), "value", SITE).unwrap();
    let copy = rt.member(prefix.clone(), "copy", SITE).unwrap();
    let freeze = rt.member(prefix, "snapshot", SITE).unwrap();
    let cell = rt
        .call(Value::Builtin("Box"), vec![Value::list(vec![n("1")])], SITE)
        .unwrap();
    assert!(rt
        .call(get.clone(), vec![cell.clone()], SITE)
        .unwrap()
        .equals(&Value::list(vec![n("1")])));
    assert!(matches!(
        rt.call(get.clone(), vec![cell.clone(), n("2")], SITE)
            .unwrap(),
        Value::Void
    ));
    assert!(rt
        .member(cell.clone(), "value", SITE)
        .unwrap()
        .equals(&n("2")));
    let frozen = rt.call(freeze, vec![cell.clone()], SITE).unwrap();
    assert!(annotation_matches(&frozen, "ImmutableBox").unwrap());
    let copied = rt.call(copy, vec![frozen.clone()], SITE).unwrap();
    assert!(annotation_matches(&copied, "MutableBox").unwrap());
    assert!(!copied.equals(&cell));
    assert!(rt
        .call(get, vec![frozen, n("3")], SITE)
        .err()
        .unwrap()
        .to_string()
        .contains("immutable box"));
    let shadow = rt.scope(Some(env));
    rt.declare(shadow, "Box", false);
    assert!(rt.get_member_prefix(shadow, "Box", SITE).is_err());
    rt.initialize(shadow, "Box", cell.clone());
    assert!(rt
        .get_member_prefix(shadow, "Box", SITE)
        .unwrap()
        .equals(&cell));
    let child = rt.scope(Some(shadow));
    assert!(rt
        .get_member_prefix(child, "Box", SITE)
        .unwrap()
        .equals(&cell));
    assert!(rt
        .get(env, "Box", SITE)
        .unwrap()
        .equals(&Value::Builtin("Box")));
}

#[test]
fn box_namespace_callback_arities_and_box_only_contracts_validate_empty_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let module = Value::module(env, vec!["value".to_owned()]);
    rt.bind(env, "value", n("42"));
    for name in ["Box.value", "Box.copy", "Box.snapshot"] {
        assert!(rt
            .call(Value::Builtin(name), vec![module.clone()], SITE)
            .is_err());
        assert!(rt.call(Value::Builtin(name), vec![], SITE).is_err());
        assert!(rt
            .call(Value::Builtin(name), vec![Value::Bool(false)], SITE)
            .is_err());
    }
    for (name, count, valid) in [
        ("Box.value", 1, true),
        ("Box.value", 2, true),
        ("Box.value", 3, false),
        ("Box.copy", 1, true),
        ("Box.copy", 2, false),
        ("Box.snapshot", 1, true),
        ("Box.snapshot", 2, false),
    ] {
        let mut args = vec![Value::Builtin(name)];
        args.extend((0..count).map(|_| Value::list(vec![])));
        assert_eq!(
            rt.call(Value::Builtin("Function.map"), args, SITE).is_ok(),
            valid,
            "{name}/{count}"
        );
    }
}

#[test]
fn list_accessors_preserve_elements_enforce_nonempty_lists_and_keep_constructor_scope() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let constructor = rt.get(env, "List", SITE).unwrap();
    assert!(constructor.equals(&Value::Builtin("List")));
    assert!(rt.member(constructor, "first", SITE).is_err());
    let prefix = rt.get_member_prefix(env, "List", SITE).unwrap();
    let cell = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    for name in ["first", "last", "rest"] {
        let f = rt.member(prefix.clone(), name, SITE).unwrap();
        let result = rt
            .call(f.clone(), vec![Value::list(vec![cell.clone()])], SITE)
            .unwrap();
        if name == "rest" {
            assert!(result.equals(&Value::list(vec![])));
        } else {
            assert!(result.equals(&cell));
        }
        for value in [Value::list(vec![]), n("1"), prefix.clone()] {
            assert!(rt
                .call(f.clone(), vec![value], SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("nonempty list"));
        }
        assert!(rt.call(f.clone(), vec![], SITE).is_err());
        assert!(rt
            .call(
                Value::Builtin("Function.map"),
                vec![f, Value::list(vec![]), Value::list(vec![])],
                SITE
            )
            .is_err());
    }
    let shadow = rt.scope(Some(env));
    rt.declare(shadow, "List", false);
    assert!(rt.get_member_prefix(shadow, "List", SITE).is_err());
    rt.initialize(shadow, "List", cell.clone());
    let child = rt.scope(Some(shadow));
    assert!(rt
        .get_member_prefix(child, "List", SITE)
        .unwrap()
        .equals(&cell));
}

#[test]
fn list_namespace_operations_reuse_list_semantics_and_reject_nonlist_receivers() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get_member_prefix(env, "List", SITE).unwrap();
    let xs = Value::list(vec![n("1"), n("2"), n("3")]);
    for (name, args, expected) in [
        ("length", vec![], "3"),
        ("get", vec![n("1")], "2"),
        ("set", vec![n("1"), n("9")], "[1, 9, 3]"),
        ("add", vec![n("9")], "[1, 2, 3, 9]"),
        ("insert", vec![n("3"), n("9")], "[1, 2, 3, 9]"),
        ("delete", vec![n("1")], "[1, 3]"),
        ("reverse", vec![], "[3, 2, 1]"),
        ("take", vec![n("2")], "[1, 2]"),
        ("take_last", vec![n("2")], "[2, 3]"),
        ("drop", vec![n("2")], "[3]"),
        ("drop_last", vec![n("2")], "[1]"),
        ("sublist", vec![n("1"), n("3")], "[2, 3]"),
        ("slice", vec![n("-2")], "[2, 3]"),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        let mut supplied = vec![xs.clone()];
        supplied.extend(args.clone());
        assert_eq!(
            rt.call(f.clone(), supplied, SITE).unwrap().to_string(),
            expected
        );
        // Namespace receiver contracts precede generic string/module dispatch.
        for invalid in [Value::string("abc"), n("1"), namespace.clone()] {
            let mut supplied = vec![invalid];
            supplied.extend(args.clone());
            assert!(rt
                .call(f.clone(), supplied, SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("expected a list"));
        }
    }
    assert_eq!(xs.to_string(), "[1, 2, 3]");
    let append = rt.member(namespace.clone(), "append", SITE).unwrap();
    assert_eq!(
        rt.call(append.clone(), vec![], SITE).unwrap().to_string(),
        "[]"
    );
    assert_eq!(
        rt.call(append.clone(), vec![xs.clone(), xs.clone()], SITE)
            .unwrap()
            .to_string(),
        "[1, 2, 3, 1, 2, 3]"
    );
    assert!(rt
        .call(append, vec![xs, Value::string("bad")], SITE)
        .is_err());
    let to_sequence = rt.member(namespace.clone(), "to_sequence", SITE).unwrap();
    assert!(matches!(
        rt.call(to_sequence.clone(), vec![Value::list(vec![])], SITE)
            .unwrap(),
        Value::ListSequence(_)
    ));
    for invalid in [Value::string("abc"), namespace] {
        assert!(rt.call(to_sequence.clone(), vec![invalid], SITE).is_err());
    }
}

#[test]
fn list_namespace_callback_arities_cover_empty_inputs_without_invoking_the_function() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get_member_prefix(env, "List", SITE).unwrap();
    for (name, min, max) in [
        ("length", 1, 1),
        ("reverse", 1, 1),
        ("to_sequence", 1, 1),
        ("get", 2, 2),
        ("add", 2, 2),
        ("delete", 2, 2),
        ("take", 2, 2),
        ("take_last", 2, 2),
        ("drop", 2, 2),
        ("drop_last", 2, 2),
        ("set", 3, 3),
        ("insert", 3, 3),
        ("sublist", 2, 3),
        ("slice", 2, 3),
        ("append", 0, usize::MAX),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        for count in 1..=4 {
            let mut args = vec![f.clone()];
            args.extend((0..count).map(|_| Value::list(vec![])));
            let result = rt.call(Value::Builtin("Function.map"), args, SITE);
            assert_eq!(
                result.is_ok(),
                count >= min && count <= max,
                "{name}, {count}"
            );
        }
        if min > 0 {
            assert!(rt.call(f.clone(), vec![], SITE).is_err());
        }
        if max != usize::MAX {
            assert!(rt
                .call(f, vec![Value::Void; max + 1], SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("arguments"));
        }
    }
}

#[test]
fn list_namespace_callbacks_validate_empty_inputs_and_keep_receiver_types_strict() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get_member_prefix(env, "List", SITE).unwrap();
    for (name, args, expected) in [
        ("map", vec![Value::Builtin("math.abs")], "[]"),
        ("for_each", vec![Value::Builtin("math.abs")], "#void"),
        ("find", vec![Value::Builtin("math.abs")], "#false"),
        ("find_index", vec![Value::Builtin("math.abs")], "#false"),
        ("sort", vec![Value::Builtin("math.less")], "[]"),
        (
            "contains",
            vec![n("1"), Value::Builtin("math.equal")],
            "#false",
        ),
        (
            "index",
            vec![n("1"), Value::Builtin("math.equal")],
            "#false",
        ),
        ("remove", vec![n("1")], "[]"),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        let mut supplied = vec![Value::list(vec![])];
        supplied.extend(args.clone());
        assert_eq!(
            rt.call(f.clone(), supplied, SITE).unwrap().to_string(),
            expected
        );
        for invalid in [
            Value::string("abc"),
            namespace.clone(),
            Value::Builtin("List"),
        ] {
            let mut supplied = vec![invalid];
            supplied.extend(args.clone());
            assert!(rt
                .call(f.clone(), supplied, SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("expected a list"));
        }
        if name != "remove" {
            let mut invalid = vec![Value::list(vec![])];
            if matches!(name, "contains" | "index") {
                invalid.push(n("1"));
            }
            invalid.push(n("1"));
            assert!(rt
                .call(f, invalid, SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("expected a function"));
        }
    }
    for (name, args, expected) in [
        ("contains", vec![n("2")], "#true"),
        ("contains", vec![n("2.0")], "#false"),
        ("index", vec![n("2.0"), Value::Builtin("math.equal")], "1"),
        ("remove", vec![n("2")], "[1, 3, 2]"),
        ("sort", vec![], "[1, 2, 2, 3]"),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        let mut supplied = vec![Value::list(vec![n("1"), n("2"), n("3"), n("2")])];
        supplied.extend(args);
        assert_eq!(rt.call(f, supplied, SITE).unwrap().to_string(), expected);
    }
}

#[test]
fn list_namespace_search_callback_arities_are_checked_even_without_elements() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get_member_prefix(env, "List", SITE).unwrap();
    for (name, min, max) in [
        ("map", 2, 2),
        ("for_each", 2, 2),
        ("find", 2, 2),
        ("find_index", 2, 2),
        ("remove", 2, 2),
        ("contains", 2, 3),
        ("index", 2, 3),
        ("sort", 1, 2),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        for count in 1..=4 {
            let mut args = vec![f.clone()];
            args.extend((0..count).map(|_| Value::list(vec![])));
            assert_eq!(
                rt.call(Value::Builtin("Function.map"), args, SITE).is_ok(),
                count >= min && count <= max,
                "{name}: {count}"
            );
        }
    }
    for (name, mut args) in [
        ("map", vec![]),
        ("for_each", vec![]),
        ("find", vec![]),
        ("find_index", vec![]),
        ("sort", vec![]),
        ("contains", vec![n("1")]),
        ("index", vec![n("1")]),
    ] {
        let f = rt.member(namespace.clone(), name, SITE).unwrap();
        let wrong_arity = if matches!(name, "map" | "for_each" | "find" | "find_index") {
            "math.expt"
        } else {
            "math.abs"
        };
        args.insert(0, Value::list(vec![]));
        args.push(Value::Builtin(wrong_arity));
        assert!(rt
            .call(f, args, SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("function accepting"));
    }
}

#[test]
fn list_builders_preserve_element_handles_and_to_list_preserves_the_original_storage() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get_member_prefix(env, "List", SITE).unwrap();
    let cons = rt.member(prefix.clone(), "cons", SITE).unwrap();
    let same = rt.member(prefix.clone(), "to_list", SITE).unwrap();
    let cell = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let source = Value::list(vec![cell.clone(), n("2")]);
    let result = rt
        .call(cons.clone(), vec![cell.clone(), source.clone()], SITE)
        .unwrap();
    let Value::List(items) = result else { panic!() };
    assert_eq!(items.len(), 3);
    assert!(items[0].equals(&cell));
    assert!(items[1].equals(&cell));
    assert!(items[2].equals(&n("2")));
    for result in [
        rt.call(same.clone(), vec![source.clone()], SITE).unwrap(),
        rt.method(source.clone(), "to_list", vec![], SITE).unwrap(),
    ] {
        let (Value::List(original), Value::List(result)) = (&source, result) else {
            panic!()
        };
        assert_eq!(original.len(), 2);
        assert!(Rc::ptr_eq(original, &result));
    }
    // Exported methods must not turn a module into a valid List receiver.
    rt.declare(env, "insert", false);
    rt.initialize(env, "insert", Value::Builtin("Function.pass"));
    let module = Value::module(env, vec!["insert".to_owned()]);
    for invalid in [Value::string("abc"), n("1"), module, prefix] {
        assert!(rt
            .call(cons.clone(), vec![cell.clone(), invalid.clone()], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("expected a list"));
        assert!(rt.call(same.clone(), vec![invalid], SITE).is_err());
    }
    assert!(rt.call(cons.clone(), vec![], SITE).is_err());
    assert!(rt.call(same.clone(), vec![], SITE).is_err());
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![cons, Value::list(vec![])],
            SITE
        )
        .is_err());
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![same, Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
}

#[test]
fn list_iota_checks_exact_naturals_and_the_eager_budget_before_enumerating() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (count, expected) in [("0", "[]"), ("1", "[0]"), ("6/2", "[0, 1, 2]")] {
        assert_eq!(
            rt.call(Value::Builtin("List.iota"), vec![n(count)], SITE)
                .unwrap()
                .to_string(),
            expected
        );
    }
    let result = rt
        .call(Value::Builtin("List.iota"), vec![n("1024")], SITE)
        .unwrap();
    let Value::List(items) = result else { panic!() };
    assert_eq!(items.len(), 1024);
    for (i, item) in items.iter().enumerate() {
        assert!(item.equals(&Value::Number(number::Number::integer(i))));
    }
    for invalid in [
        n("-1"),
        n("3.0"),
        n("1/2"),
        n("#inf"),
        n("#nan"),
        Value::Bool(false),
        Value::string("3"),
    ] {
        assert!(rt
            .call(Value::Builtin("List.iota"), vec![invalid], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("nonnegative exact integer"));
    }
    for count in [n("1000001"), n(&"9".repeat(4096))] {
        assert!(rt
            .call(Value::Builtin("List.iota"), vec![count], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("1000000 elements"));
    }
    assert!(rt.call(Value::Builtin("List.iota"), vec![], SITE).is_err());
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![
                Value::Builtin("List.iota"),
                Value::list(vec![]),
                Value::list(vec![])
            ],
            SITE
        )
        .is_err());
}

#[test]
fn list_empty_namespace_constant_is_an_immutable_list_value_and_respects_shadows() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let prefix = rt.get_member_prefix(env, "List", SITE).unwrap();
    let empty = rt.member(prefix.clone(), "empty", SITE).unwrap();
    assert!(empty.equals(&Value::list(vec![])));
    assert!(annotation_matches(&empty, "List").unwrap());
    assert!(!annotation_matches(&empty, "NonemptyList").unwrap());
    let again = rt.member(prefix, "empty", SITE).unwrap();
    let (Value::List(a), Value::List(b)) = (&empty, again) else {
        panic!()
    };
    assert!(Rc::ptr_eq(a, &b));
    assert!(rt.call(empty.clone(), vec![], SITE).is_err());
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![empty, Value::list(vec![])],
            SITE
        )
        .is_err());
    let shadow = rt.scope(Some(env));
    rt.declare(shadow, "List", false);
    rt.initialize(shadow, "List", Value::list(vec![n("9")]));
    assert!(rt
        .member(
            rt.get_member_prefix(shadow, "List", SITE).unwrap(),
            "empty",
            SITE
        )
        .is_err());
}

#[test]
fn box_destructuring_snapshots_both_cell_kinds_without_holding_a_borrow() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let child = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let cell = rt
        .call(Value::Builtin("Box"), vec![child.clone()], SITE)
        .unwrap();
    let frozen = rt.method(cell.clone(), "snapshot", vec![], SITE).unwrap();
    for candidate in [cell.clone(), frozen.clone()] {
        assert!(try_destructure_box(&candidate).unwrap().equals(&child));
        assert!(destructure_box(candidate, SITE).unwrap().equals(&child));
    }
    let extracted = try_destructure_box(&cell).unwrap();
    rt.assign_box(cell.clone(), n("2"), SITE).unwrap();
    assert!(extracted.equals(&child));
    assert!(try_destructure_box(&cell).unwrap().equals(&n("2")));
    assert!(try_destructure_box(&frozen).unwrap().equals(&child));
    rt.assign_box(child.clone(), n("9"), SITE).unwrap();
    assert!(try_destructure_box(&extracted).unwrap().equals(&n("9")));
    // A finite nested pattern can follow a cyclic cell without retained borrows.
    rt.assign_box(cell.clone(), cell.clone(), SITE).unwrap();
    let inner = try_destructure_box(&cell).unwrap();
    assert!(try_destructure_box(&inner).unwrap().equals(&cell));
    rt.assign_box(cell, Value::Void, SITE).unwrap();
}

#[test]
fn box_destructuring_rejects_other_values_and_preserves_field_storage_and_error_sites() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let module = Value::module(env, vec!["value".to_owned()]);
    rt.declare(env, "value", false);
    rt.initialize(env, "value", n("1"));
    for invalid in [Value::Void, n("1"), Value::list(vec![]), module] {
        assert!(try_destructure_box(&invalid).is_none());
        assert_eq!(
            destructure_box(invalid, SITE).err().unwrap().to_string(),
            "unit.rhm:3:7: binding pattern expected a box"
        );
    }
    let list = Value::list(vec![n("1")]);
    let cell = rt
        .call(Value::Builtin("Box"), vec![list.clone()], SITE)
        .unwrap();
    let extracted = try_destructure_box(&cell).unwrap();
    let (Value::List(a), Value::List(b)) = (&list, extracted) else {
        panic!()
    };
    assert!(Rc::ptr_eq(a, &b));
    let empty_field = rt
        .call(Value::Builtin("Box"), vec![Value::Void], SITE)
        .unwrap();
    assert!(matches!(
        try_destructure_box(&empty_field),
        Some(Value::Void)
    ));
}

#[test]
fn range_pattern_fields_preserve_exact_bounds_shapes_and_empty_positions_without_iteration() {
    use range::{destructure_range, try_destructure_range, RangePatternKind::*};
    let huge = n(&format!("1{}", "0".repeat(400)));
    let end = binary("+", huge.clone(), n("2"), SITE).unwrap();
    for (operator, kind, other) in [
        ("..", FromTo, FromToInclusive),
        ("..=", FromToInclusive, FromTo),
    ] {
        for (a, b) in [
            (huge.clone(), end.clone()),
            (n("0"), huge.clone()),
            (n("9"), n("9")),
        ] {
            let value = binary(operator, a.clone(), b.clone(), SITE).unwrap();
            let fields = try_destructure_range(&value, kind).unwrap();
            assert_eq!(fields.len(), 2);
            assert!(fields[0].equals(&a) && fields[1].equals(&b));
            assert!(try_destructure_range(&value, other).is_none());
            assert!(try_destructure_range(&value, From).is_none());
            assert_eq!(destructure_range(value, kind, SITE).unwrap().len(), 2);
        }
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let value = rt
        .call(Value::Builtin("Range.from"), vec![huge.clone()], SITE)
        .unwrap();
    let fields = try_destructure_range(&value, From).unwrap();
    assert_eq!(fields.len(), 1);
    assert!(fields[0].equals(&huge));
    assert!(try_destructure_range(&value, FromTo).is_none());
    assert!(try_destructure_range(&value, FromToInclusive).is_none());
}

#[test]
fn range_pattern_mismatches_reject_nonranges_sequences_and_namespace_impostors_with_sites() {
    use range::{destructure_range, try_destructure_range, RangePatternKind::*};
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Range", SITE).unwrap();
    let range = binary("..", n("1"), n("3"), SITE).unwrap();
    let sequence = rt.method(range, "to_sequence", vec![], SITE).unwrap();
    for value in [
        Value::Void,
        n("1"),
        Value::list(vec![n("1"), n("3")]),
        namespace,
        sequence,
    ] {
        for kind in [FromTo, FromToInclusive, From] {
            assert!(try_destructure_range(&value, kind).is_none());
            assert_eq!(
                destructure_range(value.clone(), kind, SITE)
                    .err()
                    .unwrap()
                    .to_string(),
                "unit.rhm:3:7: binding pattern expected the matching range constructor shape"
            );
        }
    }
}

#[test]
fn immutable_string_snapshot_and_conversion_retain_storage_without_construction_limits() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for original in [
        Value::string(""),
        Value::string("λ🙂e\u{301}\0"),
        Value::String("x".repeat(16 * 1024 * 1024 + 1).into()),
    ] {
        let Value::String(storage) = &original else {
            panic!()
        };
        for (function, method) in [
            ("String.snapshot", "snapshot"),
            ("String.to_string", "to_string"),
        ] {
            let namespace_result = rt
                .call(Value::Builtin(function), vec![original.clone()], SITE)
                .unwrap();
            let method_result = rt.method(original.clone(), method, vec![], SITE).unwrap();
            for result in [namespace_result, method_result] {
                let Value::String(result) = result else {
                    panic!()
                };
                assert!(Rc::ptr_eq(storage, &result));
            }
        }
    }
    let cell = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let frozen = rt.method(cell.clone(), "snapshot", vec![], SITE).unwrap();
    assert!(annotation_matches(&frozen, "ImmutableBox").unwrap());
    rt.assign_box(cell, n("2"), SITE).unwrap();
    assert!(try_destructure_box(&frozen).unwrap().equals(&n("1")));
    let again = rt.method(frozen.clone(), "snapshot", vec![], SITE).unwrap();
    let (Value::Box(a), Value::Box(b)) = (frozen, again) else {
        panic!()
    };
    assert!(Rc::ptr_eq(&a, &b));
}

#[test]
fn immutable_string_snapshot_and_conversion_enforce_contracts_and_unary_callback_metadata() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let module = Value::module(env, vec!["snapshot".into(), "to_string".into()]);
    for name in ["snapshot", "to_string"] {
        rt.declare(env, name, false);
        rt.initialize(env, name, Value::Builtin("Function.pass"));
    }
    for function in ["String.snapshot", "String.to_string"] {
        for invalid in [
            n("1"),
            Value::Bool(false),
            Value::Char('a'),
            Value::Void,
            Value::list(vec![]),
            module.clone(),
        ] {
            assert!(rt
                .call(Value::Builtin(function), vec![invalid], SITE)
                .err()
                .unwrap()
                .to_string()
                .contains("unit.rhm:3:7: expected a string"));
        }
        for args in [vec![], vec![Value::string("a"), Value::string("b")]] {
            assert!(rt.call(Value::Builtin(function), args, SITE).is_err());
        }
        assert!(rt
            .method(
                Value::Builtin(function),
                "map",
                vec![Value::list(vec![]), Value::list(vec![])],
                SITE
            )
            .is_err());
        let empty = rt
            .method(
                Value::Builtin(function),
                "map",
                vec![Value::list(vec![])],
                SITE,
            )
            .unwrap();
        assert!(empty.equals(&Value::list(vec![])));
    }
    for method in ["snapshot", "to_string"] {
        assert!(rt
            .method(Value::string("a"), method, vec![n("1")], SITE)
            .is_err());
        assert!(matches!(
            rt.method(module.clone(), method, vec![], SITE).unwrap(),
            Value::Void
        ));
    }
    assert!(rt
        .call(
            Value::Builtin("Box.snapshot"),
            vec![Value::string("a")],
            SITE
        )
        .is_err());
    let box_value = rt
        .call(Value::Builtin("Box"), vec![Value::string("a")], SITE)
        .unwrap();
    assert!(rt
        .call(Value::Builtin("String.snapshot"), vec![box_value], SITE)
        .is_err());
    assert!(rt
        .call(Value::Builtin("to_string"), vec![n("7")], SITE)
        .unwrap()
        .equals(&Value::string("7")));
}

#[test]
fn readable_and_no_null_text_contracts_distinguish_native_strings_and_preserve_checked_storage() {
    use std::rc::Rc;
    for text in ["", "abc", "λ🙂e\u{301}", "␀", "line\nend"] {
        let value = Value::string(text);
        let Value::String(original) = &value else {
            panic!()
        };
        for annotation in ["ReadableString", "StringNoNull"] {
            assert!(annotation_matches(&value, annotation).unwrap());
            for checked in [
                check_annotation(value.clone(), annotation, SITE).unwrap(),
                check_parameter_annotation(value.clone(), annotation, SITE).unwrap(),
                check_result_annotation(value.clone(), annotation, SITE).unwrap(),
            ] {
                let Value::String(storage) = checked else {
                    panic!()
                };
                assert!(Rc::ptr_eq(original, &storage));
            }
        }
    }
    for text in ["\0", "a\0b", "λ\0", "\0🙂"] {
        let value = Value::string(text);
        assert!(annotation_matches(&value, "ReadableString").unwrap());
        assert!(!annotation_matches(&value, "StringNoNull").unwrap());
        assert!(check_annotation(value.clone(), "StringNoNull", SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("unit.rhm:3:7: annotation check failed: expected StringNoNull"));
        assert!(check_type(value.clone(), "StringNoNull", SITE).is_err());
        assert!(check_parameter_annotation(value.clone(), "ReadableString", SITE).is_ok());
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let boxed = rt
        .call(Value::Builtin("Box"), vec![Value::string("a")], SITE)
        .unwrap();
    for value in [
        n("0"),
        Value::Bool(false),
        Value::Void,
        Value::Char('a'),
        Value::symbol("a"),
        Value::keyword("a"),
        Value::list(vec![Value::Char('a')]),
        boxed,
    ] {
        for annotation in ["ReadableString", "StringNoNull"] {
            assert!(!annotation_matches(&value, annotation).unwrap());
        }
    }
}

#[test]
fn readable_string_namespace_conversion_is_unary_strict_and_preserves_identity_and_shadows() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "ReadableString", SITE).unwrap();
    let convert = rt.member(namespace.clone(), "to_string", SITE).unwrap();
    assert!(rt.member(namespace, "snapshot", SITE).is_err());
    for text in ["", "λ🙂", "a\0b"] {
        let value = Value::string(text);
        let result = rt.call(convert.clone(), vec![value.clone()], SITE).unwrap();
        let (Value::String(a), Value::String(b)) = (value, result) else {
            panic!()
        };
        assert!(Rc::ptr_eq(&a, &b));
    }
    for invalid in [
        n("1"),
        Value::Bool(false),
        Value::Char('a'),
        Value::list(vec![]),
    ] {
        assert!(rt.call(convert.clone(), vec![invalid], SITE).is_err());
    }
    assert!(rt.call(convert.clone(), vec![], SITE).is_err());
    assert!(rt
        .method(
            convert.clone(),
            "map",
            vec![Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
    let result = rt
        .method(convert, "map", vec![Value::list(vec![])], SITE)
        .unwrap();
    assert!(result.equals(&Value::list(vec![])));
    rt.declare(env, "ReadableString", false);
    assert!(rt.get(env, "ReadableString", SITE).is_err());
    rt.initialize(env, "ReadableString", n("9"));
    assert!(rt.get(env, "ReadableString", SITE).unwrap().equals(&n("9")));
}

#[test]
fn character_categories_cover_every_representable_general_category_and_graphic_boundaries() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    // Independent examples of all 29 scalar categories. Cs cannot be a Rust
    // char or native Char; Unicode surrogates remain rejected by from_int.
    for (c, category) in [
        ('A', "lu"),
        ('a', "ll"),
        ('ǅ', "lt"),
        ('ʰ', "lm"),
        ('中', "lo"),
        ('\u{301}', "mn"),
        ('\u{903}', "mc"),
        ('\u{20dd}', "me"),
        ('0', "nd"),
        ('Ⅷ', "nl"),
        ('²', "no"),
        ('(', "ps"),
        (')', "pe"),
        ('‘', "pi"),
        ('’', "pf"),
        ('—', "pd"),
        ('_', "pc"),
        ('!', "po"),
        ('€', "sc"),
        ('+', "sm"),
        ('^', "sk"),
        ('🙂', "so"),
        (' ', "zs"),
        ('\u{2029}', "zp"),
        ('\u{2028}', "zl"),
        ('\0', "cc"),
        ('\u{200d}', "cf"),
        ('\u{e000}', "co"),
        ('\u{10ffff}', "cn"),
    ] {
        for (name, expected) in [
            ("general_category", Value::symbol(category)),
            ("is_titlecase", Value::Bool(category == "lt")),
            (
                "is_symbolic",
                Value::Bool(["sc", "sm", "sk", "so"].contains(&category)),
            ),
            (
                "is_punctuation",
                Value::Bool(["ps", "pe", "pi", "pf", "pd", "pc", "po"].contains(&category)),
            ),
            (
                "is_graphic",
                Value::Bool(!["zs", "zp", "zl", "cc", "cf", "co", "cn"].contains(&category)),
            ),
        ] {
            let function = rt
                .member(rt.get(env, "Char", SITE).unwrap(), name, SITE)
                .unwrap();
            let actual = rt.call(function, vec![Value::Char(c)], SITE).unwrap();
            assert!(actual.equals(&expected), "{c:?} {name}");
            let actual = rt.method(Value::Char(c), name, vec![], SITE).unwrap();
            assert!(actual.equals(&expected), "{c:?} .{name}");
        }
    }
    // Assigned in Unicode 16. The category source is pinned independently of
    // the Unicode release used by the host Rust toolchain's std::char tables.
    assert!(rt
        .method(Value::Char('\u{1c89}'), "general_category", vec![], SITE)
        .unwrap()
        .equals(&Value::symbol("lu")));
    assert!(rt
        .method(Value::Char('\u{1c8a}'), "general_category", vec![], SITE)
        .unwrap()
        .equals(&Value::symbol("ll")));
}

#[test]
fn character_category_functions_enforce_unary_callbacks_types_and_source_sites() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in [
        "general_category",
        "is_titlecase",
        "is_symbolic",
        "is_punctuation",
        "is_graphic",
    ] {
        let namespace = rt.get(env, "Char", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        assert!(rt
            .call(
                Value::Builtin("Function.map"),
                vec![function.clone(), Value::list(vec![]), Value::list(vec![])],
                SITE
            )
            .is_err());
        for bad in [
            n("0"),
            Value::string("a"),
            Value::symbol("a"),
            Value::Bool(false),
            Value::list(vec![]),
            Value::Void,
        ] {
            let error = rt
                .call(function.clone(), vec![bad.clone()], SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
            assert!(error.contains("expected a character"), "{error}");
            assert!(rt.method(bad, name, vec![], SITE).is_err());
        }
        for args in [vec![], vec![Value::Char('a'), Value::Char('b')]] {
            assert!(rt.call(function.clone(), args, SITE).is_err());
        }
        assert!(rt
            .method(Value::Char('a'), name, vec![Value::Void], SITE)
            .is_err());
    }
}

#[test]
fn symbol_kinds_preserve_alias_identity_and_separate_name_equality_domains() {
    for name in ["", "ready", "λ🙂", "e\u{301}", "é", "a\0b", "~name", "a b"] {
        let interned = Value::symbol(name);
        let unique = Value::uninterned_symbol(name);
        let hidden = Value::unreadable_symbol(name);
        assert!(interned.equals(&Value::symbol(name)));
        assert!(hidden.equals(&Value::unreadable_symbol(name)));
        assert!(!unique.equals(&Value::uninterned_symbol(name)));
        for (index, value) in [&interned, &unique, &hidden].into_iter().enumerate() {
            assert!(value.equals(&value.clone()));
            assert!(annotation_matches(value, "Symbol").unwrap());
            assert!(!annotation_matches(value, "Keyword").unwrap());
            assert_eq!(value.to_string(), name);
            assert!(!value.equals(&Value::keyword(name)));
            for (other_index, other) in [&interned, &unique, &hidden].into_iter().enumerate() {
                assert_eq!(value.equals(other), index == other_index);
            }
            let alias = check_annotation(value.clone(), "Symbol", SITE).unwrap();
            let alias = check_result_annotation(alias, "Symbol", SITE).unwrap();
            assert!(value.equals(&alias));
            assert!(Value::list(vec![value.clone()]).equals(&Value::list(vec![alias])));
        }
        let distinct = Value::uninterned_symbol(name);
        assert!(!Value::list(vec![unique.clone()]).equals(&Value::list(vec![distinct])));
        assert!(!Value::unreadable_symbol("é").equals(&Value::unreadable_symbol("e\u{301}")));
    }
}

#[test]
fn symbol_kinds_compare_names_without_collapsing_identity_or_mixing_value_domains() {
    for left in [
        Value::symbol("λ"),
        Value::uninterned_symbol("λ"),
        Value::unreadable_symbol("λ"),
    ] {
        for right in [
            Value::symbol("λ"),
            Value::uninterned_symbol("λ"),
            Value::unreadable_symbol("λ"),
        ] {
            for (operator, expected) in [
                ("<", false),
                (">", false),
                ("<=", left.equals(&right)),
                (">=", left.equals(&right)),
            ] {
                assert!(binary(operator, left.clone(), right.clone(), SITE)
                    .unwrap()
                    .equals(&Value::Bool(expected)));
            }
        }
        for right in [
            Value::symbol("🙂"),
            Value::uninterned_symbol("🙂"),
            Value::unreadable_symbol("🙂"),
        ] {
            assert!(binary("<", left.clone(), right.clone(), SITE)
                .unwrap()
                .equals(&Value::Bool(true)));
            assert!(binary(">", right, left.clone(), SITE)
                .unwrap()
                .equals(&Value::Bool(true)));
        }
        for other in [
            Value::keyword("λ"),
            Value::string("λ"),
            Value::Char('λ'),
            n("1"),
        ] {
            for (a, b) in [(left.clone(), other.clone()), (other, left.clone())] {
                assert!(binary("<", a, b, SITE).is_err());
            }
        }
        assert!(binary(".=", left.clone(), left, SITE).is_err());
    }
}

#[test]
fn symbol_kind_constructors_are_strict_unary_callbacks_and_keywords_erase_symbol_kind() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for (name, unique) in [
        ("uninterned_from_string", true),
        ("unreadable_from_string", false),
    ] {
        let namespace = rt.get(env, "Symbol", SITE).unwrap();
        let constructor = rt.member(namespace, name, SITE).unwrap();
        let a = rt
            .call(constructor.clone(), vec![Value::string("ready")], SITE)
            .unwrap();
        let b = rt
            .call(constructor.clone(), vec![Value::string("ready")], SITE)
            .unwrap();
        assert_eq!(a.equals(&b), !unique);
        let key = rt
            .call(Value::Builtin("Keyword.from_symbol"), vec![a.clone()], SITE)
            .unwrap();
        assert!(key.equals(&Value::keyword("ready")));
        let opaque = rt
            .call(Value::Builtin("Function.black_box"), vec![a.clone()], SITE)
            .unwrap();
        assert!(a.equals(&opaque));
        rt.method(Value::list(vec![]), "map", vec![constructor.clone()], SITE)
            .unwrap();
        assert!(rt
            .call(
                Value::Builtin("Function.map"),
                vec![
                    constructor.clone(),
                    Value::list(vec![]),
                    Value::list(vec![])
                ],
                SITE
            )
            .is_err());
        for args in [
            vec![],
            vec![Value::string("a"), Value::string("b")],
            vec![Value::symbol("a")],
            vec![Value::keyword("a")],
            vec![Value::Char('a')],
            vec![n("1")],
        ] {
            let error = rt
                .call(constructor.clone(), args, SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
        }
        assert!(rt.method(Value::string("a"), name, vec![], SITE).is_err());
    }
}

#[test]
fn generated_symbols_accept_optional_string_or_any_symbol_and_preserve_fresh_identity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Symbol", SITE).unwrap();
    let make = rt.member(namespace, "gen", SITE).unwrap();
    let mut labels = std::collections::HashSet::new();
    for input in [
        None,
        Some(Value::string("")),
        Some(Value::string("λ🙂\0")),
        Some(Value::symbol("ordinary")),
        Some(Value::uninterned_symbol("unique")),
        Some(Value::unreadable_symbol("hidden")),
    ] {
        let expected_stem = input.as_ref().map_or("g".to_owned(), ToString::to_string);
        let a = rt
            .call(make.clone(), input.clone().into_iter().collect(), SITE)
            .unwrap();
        let b = rt
            .call(make.clone(), input.into_iter().collect(), SITE)
            .unwrap();
        assert!(matches!(a, Value::UninternedSymbol(_)));
        assert!(a.to_string().starts_with(&expected_stem));
        assert!(!a.equals(&b));
        assert!(a.equals(&a.clone()));
        assert!(annotation_matches(&a, "Symbol").unwrap());
        assert!(a.equals(&check_result_annotation(a.clone(), "Symbol", SITE).unwrap()));
        assert!(!a.equals(&Value::symbol(&a.to_string())));
        assert!(!a.equals(&Value::unreadable_symbol(&a.to_string())));
        let key = rt
            .call(Value::Builtin("Keyword.from_symbol"), vec![a.clone()], SITE)
            .unwrap();
        assert!(key.equals(&Value::keyword(&a.to_string())));
        assert!(labels.insert(a.to_string()));
        assert!(labels.insert(b.to_string()));
    }
    for _ in 0..1000 {
        let value = rt.call(make.clone(), vec![], SITE).unwrap();
        assert!(labels.insert(value.to_string()));
    }
    // Distinct Runtime instances may reuse debug labels, but never identities.
    let mut first_output = Vec::new();
    let mut first = Runtime::new(&mut first_output);
    let a = first
        .call(make.clone(), vec![Value::string("shared")], SITE)
        .unwrap();
    let mut other_output = Vec::new();
    let mut other = Runtime::new(&mut other_output);
    let b = other
        .call(make, vec![Value::string("shared")], SITE)
        .unwrap();
    assert_eq!(a.to_string(), b.to_string());
    assert!(!a.equals(&b));
}

#[test]
fn generated_symbols_enforce_zero_or_one_argument_callback_metadata_and_recover_after_errors() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let make = Value::Builtin("Symbol.gen");
    for bad in [
        Value::keyword("name"),
        Value::Char('a'),
        n("1"),
        Value::Bool(false),
        Value::Void,
        Value::list(vec![]),
    ] {
        let error = rt
            .call(make.clone(), vec![bad], SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("unit.rhm:3:7: Symbol.gen expected a string or symbol"),
            "{error}"
        );
    }
    let error = rt
        .call(
            make.clone(),
            vec![Value::string("a"), Value::string("b")],
            SITE,
        )
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("expected 0 to 1 arguments; got 2"),
        "{error}"
    );
    rt.method(Value::list(vec![]), "map", vec![make.clone()], SITE)
        .unwrap();
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![make.clone(), Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
    let result = rt.call(make, vec![], SITE).unwrap();
    assert!(matches!(result, Value::UninternedSymbol(_)));
}

#[test]
fn character_simple_foldcase_maps_scripts_without_expanding_scalars_or_applying_turkic_rules() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (original, folded) in [
        ('A', 'a'),
        ('Z', 'z'),
        ('Σ', 'σ'),
        ('ς', 'σ'),
        ('K', 'k'),
        ('ſ', 's'),
        ('µ', 'μ'),
        ('ẞ', 'ß'),
        ('ß', 'ß'),
        ('I', 'i'),
        ('İ', 'İ'),
        ('ı', 'ı'),
        ('ﬃ', 'ﬃ'),
        ('ǅ', 'ǆ'),
        ('Ꭰ', 'Ꭰ'),
        ('ꭰ', 'Ꭰ'),
        ('\0', '\0'),
        ('\u{301}', '\u{301}'),
        ('🙂', '🙂'),
        ('\u{10ffff}', '\u{10ffff}'),
        ('\u{1c89}', '\u{1c8a}'),
    ] {
        let actual = rt
            .call(
                Value::Builtin("Char.foldcase"),
                vec![Value::Char(original)],
                SITE,
            )
            .unwrap();
        assert!(actual.equals(&Value::Char(folded)), "{original:?}");
        let actual = rt
            .method(Value::Char(original), "foldcase", vec![], SITE)
            .unwrap();
        assert!(actual.equals(&Value::Char(folded)), "{original:?} receiver");
    }
}

#[test]
fn character_simple_foldcase_is_scalar_preserving_and_idempotent_for_every_unicode_scalar() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for scalar in 0..=0x10ffff {
        let Some(c) = char::from_u32(scalar) else {
            continue;
        };
        let folded = rt
            .call(Value::Builtin("Char.foldcase"), vec![Value::Char(c)], SITE)
            .unwrap();
        assert!(matches!(folded, Value::Char(_)), "U+{scalar:04X}");
        let again = rt.method(folded.clone(), "foldcase", vec![], SITE).unwrap();
        assert!(folded.equals(&again), "U+{scalar:04X}");
    }
}

#[test]
fn character_foldcase_enforces_strict_character_contracts_unary_callback_metadata_and_sites() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get(env, "Char", SITE).unwrap();
    let function = rt.member(namespace, "foldcase", SITE).unwrap();
    rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
        .unwrap();
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![function.clone(), Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
    for bad in [
        Value::string("A"),
        Value::symbol("A"),
        Value::keyword("A"),
        Value::Bool(false),
        n("65"),
        Value::list(vec![Value::Char('A')]),
        Value::Void,
    ] {
        let error = rt
            .call(function.clone(), vec![bad.clone()], SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(
            error.contains("unit.rhm:3:7: foldcase expected a character"),
            "{error}"
        );
        if matches!(bad, Value::String(_)) {
            assert!(rt
                .method(bad, "foldcase", vec![], SITE)
                .unwrap()
                .equals(&Value::string("a")));
        } else {
            assert!(rt.method(bad, "foldcase", vec![], SITE).is_err());
        }
    }
    for args in [vec![], vec![Value::Char('A'), Value::Char('B')]] {
        assert!(rt.call(function.clone(), args, SITE).is_err());
    }
    assert!(rt
        .method(Value::Char('A'), "foldcase", vec![Value::Void], SITE)
        .is_err());
}

#[test]
fn character_simple_cases_recover_greek_simple_mappings_and_do_not_expand_characters() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (c, upper, lower, title) in [
        ('a', 'A', 'a', 'A'),
        ('ß', 'ß', 'ß', 'ß'),
        ('ẞ', 'ẞ', 'ß', 'ẞ'),
        ('İ', 'İ', 'i', 'İ'),
        ('ı', 'I', 'ı', 'I'),
        ('Σ', 'Σ', 'σ', 'Σ'),
        ('ς', 'Σ', 'ς', 'Σ'),
        ('ǆ', 'Ǆ', 'ǆ', 'ǅ'),
        ('\u{1f80}', '\u{1f88}', '\u{1f80}', '\u{1f88}'),
        ('\u{1f88}', '\u{1f88}', '\u{1f80}', '\u{1f88}'),
        ('\u{1fb3}', '\u{1fbc}', '\u{1fb3}', '\u{1fbc}'),
        ('ﬃ', 'ﬃ', 'ﬃ', 'ﬃ'),
        ('µ', 'Μ', 'µ', 'Μ'),
        ('K', 'K', 'k', 'K'),
        ('ꭰ', 'Ꭰ', 'ꭰ', 'Ꭰ'),
        ('\0', '\0', '\0', '\0'),
        ('🙂', '🙂', '🙂', '🙂'),
        ('\u{1c8a}', '\u{1c89}', '\u{1c8a}', '\u{1c89}'),
    ] {
        for (name, expected) in [("upcase", upper), ("downcase", lower), ("titlecase", title)] {
            let env = rt.scope(None);
            let ns = rt.get(env, "Char", SITE).unwrap();
            let function = rt.member(ns, name, SITE).unwrap();
            assert!(
                rt.call(function, vec![Value::Char(c)], SITE)
                    .unwrap()
                    .equals(&Value::Char(expected)),
                "{c:?} {name}"
            );
            assert!(
                rt.method(Value::Char(c), name, vec![], SITE)
                    .unwrap()
                    .equals(&Value::Char(expected)),
                "{c:?} .{name}"
            );
        }
    }
    assert!(rt
        .method(Value::string("ß"), "upcase", vec![], SITE)
        .unwrap()
        .equals(&Value::string("SS")));
    assert!(rt
        .method(Value::string("İ"), "downcase", vec![], SITE)
        .unwrap()
        .equals(&Value::string("i\u{307}")));
}

#[test]
fn character_simple_case_conversions_are_scalar_preserving_and_idempotent_for_every_scalar() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for scalar in 0..=0x10ffff {
        let Some(c) = char::from_u32(scalar) else {
            continue;
        };
        for name in ["upcase", "downcase", "titlecase"] {
            let mapped = rt.method(Value::Char(c), name, vec![], SITE).unwrap();
            assert!(matches!(mapped, Value::Char(_)));
            let again = rt.method(mapped.clone(), name, vec![], SITE).unwrap();
            assert!(mapped.equals(&again), "U+{scalar:04X} {name}");
        }
    }
}

#[test]
fn character_case_namespace_functions_reject_noncharacters_and_validate_callback_arity() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for name in ["upcase", "downcase", "titlecase"] {
        let env = rt.scope(None);
        let ns = rt.get(env, "Char", SITE).unwrap();
        let function = rt.member(ns, name, SITE).unwrap();
        rt.method(Value::list(vec![]), "map", vec![function.clone()], SITE)
            .unwrap();
        assert!(rt
            .call(
                Value::Builtin("Function.map"),
                vec![function.clone(), Value::list(vec![]), Value::list(vec![])],
                SITE
            )
            .is_err());
        for bad in [
            Value::string("a"),
            n("65"),
            Value::symbol("a"),
            Value::Bool(false),
            Value::Void,
        ] {
            let error = rt
                .call(function.clone(), vec![bad], SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
            assert!(error.contains("expected a character"), "{error}");
        }
        for args in [vec![], vec![Value::Char('a'), Value::Char('b')]] {
            assert!(rt.call(function.clone(), args, SITE).is_err());
        }
        assert!(rt
            .method(Value::Char('a'), name, vec![Value::Void], SITE)
            .is_err());
    }
}

#[test]
fn string_full_foldcase_expands_unicode_without_normalizing_or_changing_character_folding() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let scope = rt.scope(None);
    let namespace = rt.get(scope, "String", SITE).unwrap();
    let fold = rt.member(namespace, "foldcase", SITE).unwrap();
    for (source, expected) in [
        ("", ""),
        ("Straße ẞ ﬃ", "strasse ss ffi"),
        ("İIıi", "i\u{307}iıi"),
        ("ΟΣ Σςσ", "οσ σσσ"),
        ("Kſµ", "ksμ"),
        ("ΐ", "ι\u{308}\u{301}"),
        ("Å", "å"),
        ("A\u{30a}", "a\u{30a}"),
        ("ꭰᎠ", "ᎠᎠ"),
        ("\u{1c89}", "\u{1c8a}"),
        ("\u{10400}", "\u{10428}"),
        ("世界🙂\0", "世界🙂\0"),
    ] {
        let actual = rt
            .call(fold.clone(), vec![Value::string(source)], SITE)
            .unwrap();
        assert!(
            actual.equals(&Value::string(expected)),
            "{source:?}: {actual}"
        );
        assert!(rt
            .method(Value::string(source), "foldcase", vec![], SITE)
            .unwrap()
            .equals(&actual));
        assert!(rt
            .call(fold.clone(), vec![actual.clone()], SITE)
            .unwrap()
            .equals(&actual));
    }
    assert!(rt
        .method(Value::Char('ß'), "foldcase", vec![], SITE)
        .unwrap()
        .equals(&Value::Char('ß')));
    assert!(rt
        .call(
            Value::Builtin("Char.foldcase"),
            vec![Value::string("ß")],
            SITE
        )
        .is_err());
    assert!(rt
        .method(Value::string("ΟΣ"), "downcase", vec![], SITE)
        .unwrap()
        .equals(&Value::string("ος")));
    rt.method(Value::list(vec![]), "map", vec![fold.clone()], SITE)
        .unwrap();
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![fold, Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
}

#[test]
fn string_full_foldcase_checks_strict_string_arguments_arity_and_sites() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for args in [
        vec![],
        vec![Value::string("a"), Value::string("b")],
        vec![Value::Char('a')],
        vec![n("1")],
        vec![Value::symbol("a")],
    ] {
        let error = rt
            .call(Value::Builtin("String.foldcase"), args, SITE)
            .err()
            .unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
    assert!(rt
        .method(Value::string("a"), "foldcase", vec![Value::Void], SITE)
        .is_err());
    assert!(rt.method(n("1"), "foldcase", vec![], SITE).is_err());
}

#[test]
fn string_full_foldcase_preflights_exact_utf8_output_limits_and_allows_shrinking_inputs() {
    const LIMIT: usize = 16 * 1024 * 1024;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    // Each two-byte Greek scalar folds to six UTF-8 bytes. Fill the exact
    // remaining bytes with ASCII, then cross the boundary by one byte.
    let mut source = "ΐ".repeat(LIMIT / 6);
    source.push_str(&"A".repeat(LIMIT % 6));
    let result = rt
        .call(
            Value::Builtin("String.foldcase"),
            vec![Value::string(&source)],
            SITE,
        )
        .unwrap();
    let Value::String(text) = result else {
        panic!("expected String");
    };
    assert_eq!(text.len(), LIMIT);
    assert!(text.ends_with(&"a".repeat(LIMIT % 6)));
    drop(text);
    source.push('A');
    let error = rt
        .call(
            Value::Builtin("String.foldcase"),
            vec![Value::string(&source)],
            SITE,
        )
        .err()
        .unwrap();
    assert_eq!(
        error.to_string(),
        "unit.rhm:3:7: string construction exceeds the current limit (16777216 UTF-8 bytes)"
    );
    drop(source);
    let source = "K".repeat(LIMIT / 3 + 1);
    assert!(source.len() > LIMIT);
    let Value::String(text) = rt
        .call(
            Value::Builtin("String.foldcase"),
            vec![Value::string(&source)],
            SITE,
        )
        .unwrap()
    else {
        panic!("expected String");
    };
    assert_eq!(text.len(), LIMIT / 3 + 1);
    assert!(text.bytes().all(|b| b == b'k'));
}

#[test]
fn keyword_radix_covers_every_documented_base_and_rejects_bad_contracts() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (radix, expected) in [
        (2, "100011"),
        (3, "1022"),
        (4, "203"),
        (5, "120"),
        (6, "55"),
        (7, "50"),
        (8, "43"),
        (9, "38"),
        (10, "35"),
        (11, "32"),
        (12, "2b"),
        (13, "29"),
        (14, "27"),
        (15, "25"),
        (16, "23"),
    ] {
        let value = rt
            .call_keywords(
                Value::Builtin("String.from_int"),
                vec![n("35")],
                vec![("radix", n(&radix.to_string()))],
                SITE,
            )
            .unwrap();
        assert_eq!(value.to_string(), expected);
    }
    for radix in [
        "-1",
        "0",
        "1",
        "17",
        "2.0",
        "3/2",
        "99999999999999999999999999999",
    ] {
        let error = rt
            .call_keywords(
                Value::Builtin("String.from_int"),
                vec![n("35")],
                vec![("radix", n(radix))],
                SITE,
            )
            .err()
            .unwrap();
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
        assert!(
            error.message.contains("~radix expected"),
            "{radix}: {error}"
        );
    }
    for radix in [
        Value::string("16"),
        Value::Bool(true),
        Value::Char('2'),
        Value::list(vec![n("2")]),
    ] {
        let error = rt
            .call_keywords(
                Value::Builtin("String.from_int"),
                vec![n("35")],
                vec![("radix", radix)],
                SITE,
            )
            .err()
            .unwrap();
        assert!(error.message.contains("~radix expected"));
    }
    let error = rt
        .call_keywords(
            Value::Builtin("String.from_int"),
            vec![n("35")],
            vec![("radix", n("2")), ("radix", n("16"))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("duplicate keyword argument ~radix"));
}

#[test]
fn keyword_tail_result_checks_keep_inner_precedence_and_restore_call_depth() {
    fn transfer(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        let step = Step::KeywordTailCall {
            function: Value::Builtin("String.from_int"),
            args: vec![n("15")],
            keywords: vec![("radix", n("16"))],
            site: SITE,
        };
        let step = check_result_step(step, "Int", SITE)?;
        check_result_step(
            step,
            "Bool",
            Site {
                file: "outer.rhm",
                line: 1,
                column: 1,
            },
        )
    }
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let env = rt.scope(None);
    let function = Value::Function(std::rc::Rc::new(Function {
        code: transfer,
        captured: env,
        required: 0,
        arity: Some(0),
    }));
    for _ in 0..300 {
        let error = rt.call(function.clone(), vec![], SITE).err().unwrap();
        assert!(error.message.contains("function result annotation failed"));
        assert!(error.message.contains("Int"));
        assert_eq!(error.site.unwrap().file, "unit.rhm");
    }
    assert_eq!(
        rt.call(Value::Builtin("String.from_int"), vec![n("15")], SITE)
            .unwrap()
            .to_string(),
        "15"
    );
}

#[test]
fn string_join_keyword_uses_only_the_final_separator_and_checks_unused_contracts() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (parts, separator, before_last, expected) in [
        (vec![], ", ", " and ", ""),
        (vec!["one"], ", ", " and ", "one"),
        (vec!["one", "two"], ", ", " and ", "one and two"),
        (
            vec!["one", "two", "three"],
            ", ",
            ", and ",
            "one, two, and three",
        ),
        (vec!["", "", ""], "-", "", "-"),
        (vec!["λ", "😀", "\0"], "\u{301}", "終", "λ\u{301}😀終\0"),
    ] {
        let result = rt
            .call_keywords(
                Value::Builtin("String.join"),
                vec![
                    Value::list(parts.into_iter().map(Value::string).collect()),
                    Value::string(separator),
                ],
                vec![("before_last", Value::string(before_last))],
                SITE,
            )
            .unwrap();
        assert_eq!(result.to_string(), expected);
    }
    let env = rt.scope(None);
    let namespace = rt.get(env, "String", SITE).unwrap();
    for receiver in [namespace, Value::list(vec![Value::Builtin("String.join")])] {
        let member = if matches!(receiver, Value::List(_)) {
            "first"
        } else {
            "join"
        };
        let value = rt
            .method_keywords(
                receiver,
                member,
                vec![Value::list(vec![Value::string("a"), Value::string("b")])],
                vec![("before_last", Value::string("/"))],
                SITE,
            )
            .unwrap();
        assert_eq!(value.to_string(), "a/b");
    }
    for parts in [Value::list(vec![]), Value::list(vec![Value::string("one")])] {
        let error = rt
            .call_keywords(
                Value::Builtin("String.join"),
                vec![parts],
                vec![("before_last", n("1"))],
                SITE,
            )
            .err()
            .unwrap();
        assert!(error.message.contains("expected a string"));
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
    assert!(rt
        .call_keywords(
            Value::Builtin("String.join"),
            vec![Value::list(vec![Value::string("a"), n("1")])],
            vec![("before_last", Value::string(""))],
            SITE
        )
        .is_err());
}

#[test]
fn string_replace_keyword_is_truthy_non_overlapping_literal_and_scalar_safe() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (text, from, to, expected) in [
        ("aaaaa", "aa", "x", "xxa"),
        ("aaa", "a", "aa", "aaaaaa"),
        ("aaa", "a", "", ""),
        ("λ😀", "", "x", "xλx😀x"),
        ("a\u{301}", "", "x", "xax\u{301}x"),
        ("", "", "😀", "😀"),
        ("a\u{301}a", "a", "$1\\1", "$1\\1\u{301}$1\\1"),
        ("λ\0λ", "λ", "😀", "😀\0😀"),
        ("text", "missing", "x", "text"),
    ] {
        for all in [
            Value::Bool(true),
            n("0"),
            Value::string(""),
            Value::list(vec![]),
        ] {
            let args = vec![Value::string(from), Value::string(to)];
            let keywords = vec![("all", all)];
            let actual = rt
                .method_keywords(
                    Value::string(text),
                    "replace",
                    args.clone(),
                    keywords.clone(),
                    SITE,
                )
                .unwrap();
            assert_eq!(actual.to_string(), expected);
            let mut positional = vec![Value::string(text)];
            positional.extend(args);
            assert_eq!(
                rt.call_keywords(Value::Builtin("String.replace"), positional, keywords, SITE)
                    .unwrap()
                    .to_string(),
                expected
            );
        }
    }
    assert_eq!(
        rt.method_keywords(
            Value::string("aaa"),
            "replace",
            vec![Value::string("a"), Value::string("x")],
            vec![("all", Value::Bool(false))],
            SITE
        )
        .unwrap()
        .to_string(),
        "xaa"
    );
    let error = rt
        .method_keywords(
            Value::string("aaa"),
            "replace",
            vec![Value::string("a"), Value::string("x")],
            vec![("all", Value::Bool(true)), ("all", Value::Bool(false))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("duplicate keyword argument ~all"));
    assert!(rt
        .method_keywords(
            Value::string("aaa"),
            "replace",
            vec![Value::string("a"), Value::string("x")],
            vec![("before_last", Value::string(""))],
            SITE
        )
        .is_err());
}

#[test]
fn string_keyword_results_enforce_final_byte_budgets_without_limiting_unused_inputs() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let limit = 16 * 1024 * 1024;
    let boundary = Value::string(&"😀".repeat(limit / 4));
    let parts = Value::list(vec![Value::string(""), Value::string("")]);
    assert!(rt
        .call_keywords(
            Value::Builtin("String.join"),
            vec![parts.clone(), Value::string(&"x".repeat(limit + 1))],
            vec![("before_last", boundary.clone())],
            SITE
        )
        .unwrap()
        .equals(&boundary));
    assert!(rt
        .call_keywords(
            Value::Builtin("String.join"),
            vec![parts],
            vec![("before_last", Value::string(&"x".repeat(limit + 1)))],
            SITE
        )
        .is_err());
    let exact = rt
        .method_keywords(
            Value::string(&"a".repeat(limit / 2)),
            "replace",
            vec![Value::string("a"), Value::string("aa")],
            vec![("all", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(matches!(exact, Value::String(ref text) if text.len() == limit));
    let error = rt
        .method_keywords(
            Value::string(&"a".repeat(limit / 2 + 1)),
            "replace",
            vec![Value::string("a"), Value::string("aa")],
            vec![("all", Value::Bool(true))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("16777216 UTF-8 bytes"));
    let empty = rt
        .method_keywords(
            Value::string(&"a".repeat(limit + 1)),
            "replace",
            vec![Value::string("a"), Value::string("")],
            vec![("all", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(empty.equals(&Value::string("")));
    // Empty-pattern insertion counts scalar boundaries, not UTF-8 bytes.
    let error = rt
        .method_keywords(
            boundary,
            "replace",
            vec![Value::string(""), Value::string("x")],
            vec![("all", Value::Bool(true))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("16777216 UTF-8 bytes"));
}

#[test]
fn string_trim_options_cover_both_ends_repetition_overlap_empty_and_unicode() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (text, separator, start, end, repeat, expected) in [
        ("aaXaa", "a", false, false, false, "aaXaa"),
        ("aaXaa", "a", true, false, false, "aXaa"),
        ("aaXaa", "a", false, true, false, "aaXa"),
        ("aaXaa", "a", true, true, false, "aXa"),
        ("aaXaa", "a", false, false, true, "aaXaa"),
        ("aaXaa", "a", true, false, true, "Xaa"),
        ("aaXaa", "a", false, true, true, "aaX"),
        ("aaXaa", "a", true, true, true, "X"),
        ("ababa", "aba", true, true, true, ""),
        ("ababa", "aba", true, false, true, "ba"),
        ("ababa", "aba", false, true, true, "ab"),
        ("aaaaa", "aa", true, true, true, ""),
        ("aaaaa", "aa", false, true, true, "a"),
        ("λ😀λ😀a\u{301}λ😀", "λ😀", true, true, true, "a\u{301}"),
        ("\0\0X\0\0", "\0", true, true, true, "X"),
        ("abc", "", true, true, false, "abc"),
        ("", "", true, true, false, ""),
        ("abc", "longer", true, true, true, "abc"),
        (".*.*X.*.*", ".*", true, true, true, "X"),
    ] {
        let args = vec![Value::string(separator)];
        let keywords = vec![
            ("start", Value::Bool(start)),
            ("end", Value::Bool(end)),
            ("repeat", Value::Bool(repeat)),
        ];
        let value = rt
            .method_keywords(
                Value::string(text),
                "trim",
                args.clone(),
                keywords.clone(),
                SITE,
            )
            .unwrap();
        assert_eq!(
            value.to_string(),
            expected,
            "{text:?}, {separator:?}, {start}, {end}, {repeat}"
        );
        let value = rt
            .call_keywords(
                Value::Builtin("String.trim"),
                vec![Value::string(text), args[0].clone()],
                keywords,
                SITE,
            )
            .unwrap();
        assert_eq!(value.to_string(), expected);
    }
    for (start, end, expected) in [
        (false, false, " \x0bX\x0c "),
        (true, false, "X\x0c "),
        (false, true, " \x0bX"),
        (true, true, "X"),
    ] {
        let result = rt
            .method_keywords(
                Value::string(" \x0bX\x0c "),
                "trim",
                vec![],
                vec![
                    ("start", Value::Bool(start)),
                    ("end", Value::Bool(end)),
                    ("repeat", Value::Bool(false)),
                ],
                SITE,
            )
            .unwrap();
        assert_eq!(result.to_string(), expected);
    }
    for truthy in [n("0"), Value::list(vec![]), Value::string("")] {
        let result = rt
            .method_keywords(
                Value::string("aaXaa"),
                "trim",
                vec![Value::string("a")],
                vec![("repeat", truthy)],
                SITE,
            )
            .unwrap();
        assert_eq!(result.to_string(), "X");
    }
}

#[test]
fn string_trim_option_contracts_and_final_size_limits_apply_even_to_disabled_ends() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (receiver, args, keywords, expected) in [
        (
            n("1"),
            vec![],
            vec![("repeat", Value::Bool(true))],
            "expected a string",
        ),
        (
            Value::string(""),
            vec![n("1")],
            vec![("start", Value::Bool(false)), ("end", Value::Bool(false))],
            "expected a string",
        ),
        (
            Value::string(""),
            vec![],
            vec![("all", Value::Bool(true))],
            "does not accept keyword ~all",
        ),
        (
            Value::string(""),
            vec![],
            vec![
                ("repeat", Value::Bool(true)),
                ("repeat", Value::Bool(false)),
            ],
            "duplicate keyword argument ~repeat",
        ),
    ] {
        let error = rt
            .method_keywords(receiver, "trim", args, keywords, SITE)
            .err()
            .unwrap();
        assert!(error.message.contains(expected), "{error}");
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
    let error = rt
        .method_keywords(
            Value::string("abc"),
            "trim",
            vec![Value::string("")],
            vec![
                ("repeat", Value::Bool(true)),
                ("start", Value::Bool(false)),
                ("end", Value::Bool(false)),
            ],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("cannot repeat an empty separator"));
    let limit = 16 * 1024 * 1024;
    let input = Value::string(&format!(" {} ", "x".repeat(limit)));
    let result = rt
        .method_keywords(
            input.clone(),
            "trim",
            vec![],
            vec![("repeat", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(matches!(result,Value::String(ref text) if text.len()==limit));
    for keywords in [
        vec![("start", Value::Bool(false))],
        vec![("end", Value::Bool(false))],
        vec![("start", Value::Bool(false)), ("end", Value::Bool(false))],
    ] {
        let error = rt
            .method_keywords(input.clone(), "trim", vec![], keywords, SITE)
            .err()
            .unwrap();
        assert!(error.message.contains("16777216 UTF-8 bytes"));
    }
    let empty = rt
        .method_keywords(
            Value::string(&"a".repeat(limit + 1)),
            "trim",
            vec![Value::string("a")],
            vec![("repeat", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(empty.equals(&Value::string("")));
}

#[test]
fn string_split_options_cover_boundary_fields_runs_overlap_and_scalar_empty_patterns() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (text, separator, trim, repeat, expected) in [
        ("aaXaa", Some("a"), false, false, vec!["", "", "X", "", ""]),
        ("aaXaa", Some("a"), true, false, vec!["", "X", ""]),
        ("aaXaa", Some("a"), false, true, vec!["", "X", ""]),
        ("aaXaa", Some("a"), true, true, vec!["X"]),
        ("aaa", Some("a"), false, true, vec!["", ""]),
        ("aaa", Some("a"), true, true, vec![]),
        ("ababa", Some("aba"), false, true, vec!["", "ba"]),
        ("ababa", Some("aba"), true, true, vec![]),
        ("aaaaa", Some("aa"), false, true, vec!["", "a"]),
        (
            "λ😀λ😀a\u{301}λ😀\0λ😀",
            Some("λ😀"),
            true,
            true,
            vec!["a\u{301}", "\0"],
        ),
        (".*.*a.*b.*", Some(".*"), true, true, vec!["a", "b"]),
        (
            "a\u{301}😀",
            Some(""),
            false,
            false,
            vec!["", "a", "\u{301}", "😀", ""],
        ),
        ("", Some(""), true, false, vec!["", ""]),
        ("", Some("a"), false, false, vec![]),
        ("abc", Some("longer"), true, true, vec!["abc"]),
        ("", None, false, false, vec![]),
        (" ", None, false, false, vec!["", ""]),
        ("  a  b  ", None, false, false, vec!["", "a", "b", ""]),
        ("  a  b  ", None, true, false, vec!["a", "b"]),
        ("  a  b  ", None, true, true, vec!["a", "b"]),
        (" \x0ba\x0b ", None, false, false, vec!["", "\x0ba\x0b", ""]),
        ("\u{a0}a\u{a0}", None, false, true, vec!["\u{a0}a\u{a0}"]),
    ] {
        let args = separator.map(Value::string).into_iter().collect::<Vec<_>>();
        let keywords = vec![("trim", Value::Bool(trim)), ("repeat", Value::Bool(repeat))];
        let expected = Value::list(expected.into_iter().map(Value::string).collect());
        let result = rt
            .method_keywords(
                Value::string(text),
                "split",
                args.clone(),
                keywords.clone(),
                SITE,
            )
            .unwrap();
        assert!(
            result.equals(&expected),
            "{text:?} {separator:?} {trim} {repeat}: {result}"
        );
        let mut positional = vec![Value::string(text)];
        positional.extend(args);
        assert!(rt
            .call_keywords(Value::Builtin("String.split"), positional, keywords, SITE)
            .unwrap()
            .equals(&expected));
    }
    for truthy in [n("0"), Value::string(""), Value::list(vec![])] {
        let result = rt
            .method_keywords(
                Value::string("aaXaa"),
                "split",
                vec![Value::string("a")],
                vec![("repeat", truthy)],
                SITE,
            )
            .unwrap();
        assert!(result.equals(&Value::list(vec![Value::string("X")])));
    }
}

#[test]
fn string_split_keyword_contracts_and_empty_repetition_are_source_located() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    for (receiver, args, keywords, expected) in [
        (
            n("1"),
            vec![],
            vec![("trim", Value::Bool(false))],
            "expected a string",
        ),
        (
            Value::string(""),
            vec![n("1")],
            vec![("trim", Value::Bool(false))],
            "expected a string",
        ),
        (
            Value::string("abc"),
            vec![Value::string("")],
            vec![("repeat", Value::Bool(true)), ("trim", Value::Bool(false))],
            "cannot repeat an empty separator",
        ),
        (
            Value::string("abc"),
            vec![],
            vec![("start", Value::Bool(false))],
            "does not accept keyword ~start",
        ),
        (
            Value::string("abc"),
            vec![],
            vec![("trim", Value::Bool(false)), ("trim", Value::Bool(true))],
            "duplicate keyword argument ~trim",
        ),
    ] {
        let error = rt
            .method_keywords(receiver, "split", args, keywords, SITE)
            .err()
            .unwrap();
        assert!(error.message.contains(expected), "{error}");
        assert!(error.to_string().starts_with("unit.rhm:3:7:"));
    }
}

#[test]
fn string_split_options_preflight_final_field_count_and_byte_budgets() {
    let mut out = Vec::new();
    let mut rt = Runtime::new(&mut out);
    let fields = rt
        .method_keywords(
            Value::string(&",".repeat(999_999)),
            "split",
            vec![Value::string(",")],
            vec![("trim", Value::Bool(false))],
            SITE,
        )
        .unwrap();
    assert!(matches!(&fields,Value::List(parts) if parts.len()==1_000_000));
    drop(fields);
    let text = Value::string(&",".repeat(1_000_000));
    let error = rt
        .method_keywords(
            text.clone(),
            "split",
            vec![Value::string(",")],
            vec![("trim", Value::Bool(false))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("1000000 fields"));
    let grouped = rt
        .method_keywords(
            text,
            "split",
            vec![Value::string(",")],
            vec![("trim", Value::Bool(false)), ("repeat", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(grouped.equals(&Value::list(vec![Value::string(""), Value::string("")])));
    let limit = 16 * 1024 * 1024;
    let exact = rt
        .method_keywords(
            Value::string(&"x".repeat(limit)),
            "split",
            vec![],
            vec![("trim", Value::Bool(false))],
            SITE,
        )
        .unwrap();
    assert!(
        matches!(exact,Value::List(ref parts) if matches!(&parts[0],Value::String(s) if s.len()==limit))
    );
    let error = rt
        .method_keywords(
            Value::string(&"x".repeat(limit + 1)),
            "split",
            vec![],
            vec![("trim", Value::Bool(false))],
            SITE,
        )
        .err()
        .unwrap();
    assert!(error.message.contains("16777216 UTF-8 bytes"));
    let grouped = rt
        .method_keywords(
            Value::string(&",".repeat(limit + 1)),
            "split",
            vec![Value::string(",")],
            vec![("trim", Value::Bool(false)), ("repeat", Value::Bool(true))],
            SITE,
        )
        .unwrap();
    assert!(grouped.equals(&Value::list(vec![Value::string(""), Value::string("")])));
}

#[test]
fn list_filter_validates_keywords_and_predicates_on_empty_input() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let namespace = rt.get_member_prefix(env, "List", SITE).unwrap();
    let filter = rt.member(namespace, "filter", SITE).unwrap();
    assert_eq!(
        rt.call(filter.clone(), vec![Value::list(vec![])], SITE)
            .unwrap()
            .to_string(),
        "[]"
    );
    for keywords in [
        vec![("keep", Value::Bool(false))],
        vec![("skip", Value::Builtin("List.cons"))],
        vec![("unknown", Value::Builtin("math.abs"))],
        vec![
            ("keep", Value::Builtin("math.abs")),
            ("keep", Value::Builtin("math.abs")),
        ],
    ] {
        let error = rt
            .call_keywords(
                filter.clone(),
                vec![Value::list(vec![])],
                keywords.clone(),
                SITE,
            )
            .err()
            .unwrap();
        assert!(error.to_string().contains("unit.rhm:3:7"), "{error}");
        assert!(rt
            .method_keywords(Value::list(vec![]), "filter", vec![], keywords, SITE)
            .is_err());
    }
    assert!(rt.call(filter.clone(), vec![], SITE).is_err());
    assert!(rt
        .call(filter.clone(), vec![Value::Bool(false)], SITE)
        .is_err());
    assert_eq!(
        rt.call(
            Value::Builtin("Function.map"),
            vec![filter, Value::list(vec![])],
            SITE
        )
        .unwrap()
        .to_string(),
        "[]"
    );
}

#[test]
fn list_filter_preserves_truthiness_order_and_shared_elements() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let input = Value::list(vec![n("0"), n("-2"), n("3")]);
    assert_eq!(
        rt.call_keywords(
            Value::Builtin("List.filter"),
            vec![input.clone()],
            vec![("keep", Value::Builtin("math.abs"))],
            SITE
        )
        .unwrap()
        .to_string(),
        "[0, -2, 3]"
    );
    assert_eq!(
        rt.method_keywords(
            input.clone(),
            "filter",
            vec![],
            vec![("skip", Value::Builtin("math.abs"))],
            SITE
        )
        .unwrap()
        .to_string(),
        "[]"
    );
    assert_eq!(input.to_string(), "[0, -2, 3]");
    let cell = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    let result = rt
        .call(
            Value::Builtin("List.filter"),
            vec![Value::list(vec![cell.clone()])],
            SITE,
        )
        .unwrap();
    if let (Value::List(items), Value::Box(original)) = (result, cell) {
        if let Value::Box(retained) = &items[0] {
            assert!(std::rc::Rc::ptr_eq(&original, retained));
        } else {
            panic!("expected retained Box");
        }
    } else {
        panic!("expected list and Box");
    }
}

#[test]
fn string_from_number_formats_exact_values_specials_and_native_finite_round_trips() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let ns = rt.get_member_prefix(env, "String", SITE).unwrap();
    let show = rt.member(ns, "from_number", SITE).unwrap();
    for (input, expected) in [
        (
            "1000000000000000000000000000000000001",
            "1000000000000000000000000000000000001",
        ),
        ("-2/6", "-1/3"),
        ("4/2", "2"),
        ("-0.0", "-0.0"),
        ("#inf", "+inf.0"),
        ("#neginf", "-inf.0"),
        ("#nan", "+nan.0"),
        ("1e20", "1e+20"),
        // Documented native fixed/scientific notation difference.
        ("1e14", "100000000000000.0"),
    ] {
        assert_eq!(
            rt.call(show.clone(), vec![n(input)], SITE)
                .unwrap()
                .to_string(),
            expected
        );
    }
    // Deterministic binary64 samples cover subnormals, both signs and extremes;
    // parse with Rust only to verify exact round trips, not Rhombus source syntax.
    let mut state = 0x1234_5678_9abc_def0u64;
    for bits in [
        0,
        1,
        (1u64 << 63),
        f64::MAX.to_bits(),
        f64::MIN_POSITIVE.to_bits(),
    ]
    .into_iter()
    .chain((0..10000).map(|_| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state
    })) {
        let number = f64::from_bits(bits);
        if !number.is_finite() {
            continue;
        }
        let result = rt
            .call(
                show.clone(),
                vec![Value::Number(
                    rhombus_rust_runtime::number::Number::Inexact(number),
                )],
                SITE,
            )
            .unwrap();
        let text = result.to_string();
        assert_eq!(text.parse::<f64>().unwrap().to_bits(), bits, "{text}");
    }
}

#[test]
fn string_from_number_checks_contracts_positional_arity_and_keywords() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let show = Value::Builtin("String.from_number");
    for args in [
        vec![],
        vec![n("1"), n("2")],
        vec![Value::Bool(false)],
        vec![Value::string("1")],
        vec![Value::list(vec![])],
    ] {
        let error = rt.call(show.clone(), args, SITE).err().unwrap();
        assert!(error.to_string().contains("unit.rhm:3:7"), "{error}");
    }
    assert!(rt
        .call_keywords(show.clone(), vec![n("1")], vec![("radix", n("16"))], SITE)
        .is_err());
    assert_eq!(
        rt.call(
            Value::Builtin("Function.map"),
            vec![show.clone(), Value::list(vec![])],
            SITE
        )
        .unwrap()
        .to_string(),
        "[]"
    );
    assert!(rt
        .call(
            Value::Builtin("Function.map"),
            vec![show, Value::list(vec![]), Value::list(vec![])],
            SITE
        )
        .is_err());
}

#[test]
fn function_arity_predicates_use_all_counts_defaults_rest_and_keyword_metadata_without_calls() {
    fn never_call(_: &mut Runtime<'_>, _: EnvId, _: Vec<Value>) -> Result<Step> {
        panic!("arity predicates must not invoke code");
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    let unary = Value::function(1, env, never_call);
    let optional = Value::function_with_defaults(1, 3, env, never_call);
    let rest = Value::function_with_rest(1, env, never_call);
    for (value, annotation, expected) in [
        (unary.clone(), "Function.of_arity(1)", true),
        (unary.clone(), "Function.of_arity(0,1)", false),
        (unary.clone(), "Function.of_arity(~radix)", false),
        (optional, "Function.of_arity(1,2,3)", true),
        (
            rest,
            "Function.of_arity(999999999999999999999999999999999999)",
            true,
        ),
        (
            unary.clone(),
            "Function.of_arity(999999999999999999999999999999999999)",
            false,
        ),
        (
            Value::Builtin("String.from_int"),
            "Function.of_arity(1,~radix)",
            true,
        ),
        (
            Value::Builtin("String.from_int"),
            "Function.of_arity(1,~all)",
            false,
        ),
        (
            Value::Builtin("List.filter"),
            "Function.of_arity(~skip,1,~keep)",
            true,
        ),
        (
            Value::Builtin("String.split"),
            "Function.of_arity(1,2,~trim,~repeat)",
            true,
        ),
        (
            Value::Builtin("String.join"),
            "Function.of_arity(1,2,~before_last)",
            true,
        ),
        (
            Value::Builtin("String.trim"),
            "Function.of_arity(1,2,~start,~end,~repeat)",
            true,
        ),
        (
            Value::Builtin("String.replace"),
            "Function.of_arity(3,~all)",
            true,
        ),
        (n("1"), "Function.of_arity(1)", false),
    ] {
        assert_eq!(
            annotation_matches(&value, annotation).unwrap(),
            expected,
            "{annotation}"
        );
    }
    let pre = rt
        .compose(unary.clone(), Value::Builtin("String.from_int"), SITE)
        .unwrap();
    let composed = rt.compose(unary, pre, SITE).unwrap();
    drop(rt);
    assert!(annotation_matches(&composed, "Function.of_arity(1,~radix)").unwrap());
    assert!(!annotation_matches(&composed, "Function.of_arity(1,~all)").unwrap());
}

#[test]
fn malformed_function_arity_descriptors_are_errors_even_for_nonfunctions() {
    for name in [
        "Function.of_arity()",
        "Function.of_arity(-1)",
        "Function.of_arity(1.0)",
        "Function.of_arity(1,)",
        "Function.of_arity(~)",
        "Function.of_arity(~radix,~radix)",
        "Function.of_arity(~1bad)",
        "Function.of_arity(n)",
    ] {
        assert!(annotation_matches(&n("1"), name).is_err(), "{name}");
    }
    let value = Value::Builtin("math.abs");
    assert!(
        check_annotation(value.clone(), "Function.of_arity(1)", SITE)
            .unwrap()
            .equals(&value)
    );
    assert!(check_parameter_annotation(value.clone(), "Function.of_arity(2)", SITE).is_err());
    assert!(check_result_annotation(value, "Function.of_arity(2)", SITE).is_err());
}

#[test]
fn list_element_annotation_predicates_validate_all_elements_and_retain_identity() {
    let empty = Value::list(vec![]);
    let exact = Value::list(vec![n("1"), n("2")]);
    for (value, annotation, expected) in [
        (empty.clone(), "List.of(Never)", true),
        (empty, "NonemptyList.of(Any)", false),
        (exact.clone(), "List.of(Int)", true),
        (exact.clone(), "NonemptyList.of(Int)", true),
        (Value::list(vec![n("1"), n("2.0")]), "List.of(Int)", false),
        (
            Value::list(vec![Value::list(vec![]), Value::list(vec![n("1")])]),
            "List.of(List.of(Int))",
            true,
        ),
        (
            Value::list(vec![Value::list(vec![])]),
            "List.of(NonemptyList.of(Int))",
            false,
        ),
        (
            Value::list(vec![Value::Builtin("String.from_int")]),
            "List.of(Function.of_arity(1,~radix))",
            true,
        ),
        (
            Value::list(vec![Value::Builtin("math.abs")]),
            "List.of(Function.of_arity(2))",
            false,
        ),
        (Value::string("abc"), "List.of(Char)", false),
    ] {
        assert_eq!(
            annotation_matches(&value, annotation).unwrap(),
            expected,
            "{annotation}"
        );
    }
    let checked = check_annotation(exact.clone(), "NonemptyList.of(Int)", SITE).unwrap();
    let (Value::List(original), Value::List(result)) = (exact, checked) else {
        panic!("expected lists");
    };
    assert!(std::rc::Rc::ptr_eq(&original, &result));
}

#[test]
fn list_element_descriptors_validate_empty_and_mismatched_inputs_and_bound_nesting() {
    for value in [Value::list(vec![]), Value::Bool(false)] {
        for annotation in [
            "List.of(Unknown)",
            "List.of()",
            "List.of(Int,String)",
            "List.of(List.of(Unknown))",
            "NonemptyList.of(Function.of_arity())",
            "List.of(Int))",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut value = n("1");
    let mut annotation = "Int".to_owned();
    for _ in 0..128 {
        value = Value::list(vec![value]);
        annotation = format!("List.of({annotation})");
    }
    assert!(annotation_matches(&value, &annotation).unwrap());
    annotation = format!("List.of({annotation})");
    assert!(annotation_matches(&Value::list(vec![]), &annotation)
        .err()
        .unwrap()
        .to_string()
        .contains("limit"));
}

#[test]
fn tuple_predicates_match_fixed_and_repeated_positions_without_reconstruction() {
    for (value, annotation, expected) in [
        (Value::list(vec![]), "List.tuple_of[]", true),
        (Value::list(vec![n("1")]), "List.tuple_of[]", false),
        (Value::list(vec![]), "List.tuple_of[Never,...]", true),
        (Value::list(vec![]), "List.tuple_of[Int,String,...]", false),
        (
            Value::list(vec![n("1")]),
            "List.tuple_of[Int,String,...]",
            true,
        ),
        (
            Value::list(vec![n("1"), Value::string("a"), Value::string("b")]),
            "List.tuple_of[Int,String,...]",
            true,
        ),
        (
            Value::list(vec![n("1"), n("2")]),
            "List.tuple_of[Int,String,...]",
            false,
        ),
        (Value::list(vec![n("1.0")]), "List.tuple_of[Int]", false),
        (Value::Bool(false), "List.tuple_of[]", false),
        (
            Value::list(vec![Value::list(vec![
                n("1"),
                Value::Builtin("String.from_int"),
            ])]),
            "List.of(List.tuple_of[Int,Function.of_arity(1,~radix)])",
            true,
        ),
        (
            Value::list(vec![Value::list(vec![])]),
            "List.tuple_of[NonemptyList.of(Int)]",
            false,
        ),
    ] {
        assert_eq!(
            annotation_matches(&value, annotation).unwrap(),
            expected,
            "{annotation}"
        );
    }
    let original = Value::list(vec![Value::list(vec![n("1")])]);
    let checked = check_annotation(original.clone(), "List.tuple_of[List.of(Int)]", SITE).unwrap();
    let (Value::List(a), Value::List(b)) = (original, checked) else {
        panic!("lists");
    };
    assert!(std::rc::Rc::ptr_eq(&a, &b));
}

#[test]
fn tuple_descriptors_validate_all_branches_before_shape_checks_and_bound_mixed_nesting() {
    for value in [Value::list(vec![]), Value::Bool(false)] {
        for annotation in [
            "List.tuple_of[Unknown]",
            "List.tuple_of[Int,Unknown]",
            "List.tuple_of[...]",
            "List.tuple_of[Int,...,String]",
            "List.tuple_of[Int,,String]",
            "List.tuple_of[Int,]",
            "List.tuple_of[Function.of_arity()]",
            "List.tuple_of[List.of(Unknown)]",
            "List.tuple_of[List.of(Int]",
            "List.tuple_of[Int]]",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut value = n("1");
    let mut annotation = "Int".to_owned();
    for i in 0..128 {
        value = Value::list(vec![value]);
        annotation = if i % 2 == 0 {
            format!("List.tuple_of[{annotation}]")
        } else {
            format!("List.of({annotation})")
        };
    }
    assert!(annotation_matches(&value, &annotation).unwrap());
    assert!(annotation_matches(
        &Value::list(vec![]),
        &format!("List.tuple_of[{annotation}]")
    )
    .is_err());
}

#[test]
fn bracket_descriptors_share_tuple_predicates_validation_limits_and_storage() {
    let rows = [
        Value::list(vec![]),
        Value::list(vec![n("1")]),
        Value::list(vec![n("1"), Value::string("a")]),
        Value::Bool(false),
    ];
    for fields in [
        "",
        "Int",
        "Int,String",
        "Int,String,...",
        "Never,...",
        "[Int],List.of(String)",
        "Function.of_arity(1,~radix)",
    ] {
        for value in &rows {
            assert_eq!(
                annotation_matches(value, &format!("[{fields}]")).unwrap(),
                annotation_matches(value, &format!("List.tuple_of[{fields}]")).unwrap()
            );
        }
    }
    for invalid in [
        "[Unknown]",
        "[Int,Unknown]",
        "[...]",
        "[Int,...,String]",
        "[Int,]",
        "[[Int]",
        "[Function.of_arity()]",
        "List.of([Unknown])",
    ] {
        for value in &rows {
            assert!(annotation_matches(value, invalid).is_err(), "{invalid}");
        }
    }
    let original = Value::list(vec![n("1")]);
    let checked = check_annotation(original.clone(), "[Int]", SITE).unwrap();
    let (Value::List(a), Value::List(b)) = (original, checked) else {
        panic!("lists");
    };
    assert!(std::rc::Rc::ptr_eq(&a, &b));
    let too_deep = format!("{}Int{}", "[".repeat(129), "]".repeat(129));
    assert!(annotation_matches(&Value::list(vec![]), &too_deep).is_err());
}

#[test]
fn negated_predicates_complement_closed_annotations_without_converting_values() {
    for value in [
        n("1"),
        n("1.0"),
        Value::Bool(false),
        Value::Void,
        Value::string("a"),
        Value::list(vec![]),
        Value::list(vec![n("1")]),
        Value::Builtin("String.from_int"),
    ] {
        for annotation in [
            "Any",
            "Never",
            "True",
            "Int",
            "List.of(Int)",
            "[Int]",
            "List.tuple_of[Int,String,...]",
            "Function.of_arity(1,~radix)",
        ] {
            let positive = annotation_matches(&value, annotation).unwrap();
            assert_eq!(
                annotation_matches(&value, &format!("!({annotation})")).unwrap(),
                !positive,
                "{annotation}"
            );
            assert_eq!(
                annotation_matches(&value, &format!("!(!({annotation}))")).unwrap(),
                positive
            );
        }
    }
    let original = Value::list(vec![n("1")]);
    let checked = check_annotation(original.clone(), "!([String])", SITE).unwrap();
    let (Value::List(a), Value::List(b)) = (original, checked) else {
        panic!("lists");
    };
    assert!(std::rc::Rc::ptr_eq(&a, &b));
    assert!(annotation_matches(&Value::list(vec![]), "List.of(!(String))").unwrap());
}

#[test]
fn negated_descriptors_validate_before_matching_and_bound_mixed_nesting() {
    for value in [Value::list(vec![]), Value::Bool(false)] {
        for annotation in [
            "!()",
            "!(Unknown)",
            "!([Unknown])",
            "List.of(!(Unknown))",
            "!(Int))",
            "!([Int)",
            "!(Function.of_arity())",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut annotation = "Any".to_owned();
    for _ in 0..128 {
        annotation = format!("!({annotation})");
    }
    assert!(annotation_matches(&Value::Void, &annotation).unwrap());
    assert!(annotation_matches(&Value::Void, &format!("!({annotation})")).is_err());
    let nested = format!("{}Unknown{}", "List.of(!(".repeat(65), "))".repeat(65));
    assert!(annotation_matches(&Value::list(vec![]), &nested).is_err());
}

#[test]
fn binary_predicates_match_truth_tables_nested_containers_and_retain_storage() {
    for value in [
        n("1"),
        n("1.0"),
        Value::Bool(false),
        Value::Void,
        Value::string("a"),
        Value::list(vec![]),
        Value::Builtin("String.from_int"),
    ] {
        for left in ["Any", "Never", "Int", "!(String)", "List.of(Int)"] {
            for right in ["Any", "Never", "String", "Function.of_arity(1,~radix)"] {
                let a = annotation_matches(&value, left).unwrap();
                let b = annotation_matches(&value, right).unwrap();
                assert_eq!(
                    annotation_matches(&value, &format!("({left}&&{right})")).unwrap(),
                    a && b
                );
                assert_eq!(
                    annotation_matches(&value, &format!("({left}||{right})")).unwrap(),
                    a || b
                );
            }
        }
    }
    let original = Value::list(vec![n("1"), Value::string("a")]);
    let checked = check_annotation(
        original.clone(),
        "(List.of((Int||String))&&!(NonemptyList.of(Boolean)))",
        SITE,
    )
    .unwrap();
    let (Value::List(a), Value::List(b)) = (original, checked) else {
        panic!("lists");
    };
    assert!(std::rc::Rc::ptr_eq(&a, &b));
}

#[test]
fn binary_descriptors_validate_unvisited_branches_and_bound_combined_nesting() {
    for value in [Value::list(vec![]), Value::Bool(false)] {
        for annotation in [
            "(Any||Unknown)",
            "(Never&&Unknown)",
            "List.of((Int||Unknown))",
            "(Int||)",
            "(||Int)",
            "(Int|||String)",
            "(Any||[Int)",
            "(Any&&Function.of_arity())",
            "(Any||Int))",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut annotation = "Int".to_owned();
    for _ in 0..128 {
        annotation = format!("(Never||{annotation})");
    }
    assert!(annotation_matches(&n("1"), &annotation).unwrap());
    assert!(annotation_matches(&n("1"), &format!("(Any||{annotation})")).is_err());
}

#[test]
fn box_current_predicates_preserve_identity_observe_mutation_and_do_not_constrain_writes() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let original = rt.call(Value::Builtin("Box"), vec![n("1")], SITE).unwrap();
    assert!(annotation_matches(&original, "Box.now_of(Int)").unwrap());
    assert!(!annotation_matches(&original, "Box.now_of(String)").unwrap());
    let checked = check_annotation(original.clone(), "Box.now_of((Int||String))", SITE).unwrap();
    let (Value::Box(a), Value::Box(b)) = (&original, &checked) else {
        panic!("boxes");
    };
    assert!(std::rc::Rc::ptr_eq(a, b));
    let frozen = rt
        .call(Value::Builtin("Box.snapshot"), vec![original.clone()], SITE)
        .unwrap();
    rt.assign_box(checked, Value::string("a"), SITE).unwrap();
    assert!(!annotation_matches(&original, "Box.now_of(Int)").unwrap());
    assert!(annotation_matches(&original, "Box.now_of(String)").unwrap());
    assert!(annotation_matches(&frozen, "(ImmutableBox&&Box.now_of(Int))").unwrap());
    assert!(!annotation_matches(&Value::list(vec![n("1")]), "Box.now_of(Int)").unwrap());
    rt.assign_box(original.clone(), original.clone(), SITE)
        .unwrap();
    assert!(annotation_matches(&original, "Box.now_of(Box.now_of(Box))").unwrap());
    rt.assign_box(original, n("0"), SITE).unwrap();
}

#[test]
fn box_current_descriptors_validate_before_shape_checks_and_bound_mixed_nesting() {
    for value in [Value::Void, Value::list(vec![])] {
        for annotation in [
            "Box.now_of()",
            "Box.now_of(Unknown)",
            "Box.now_of(Int,String)",
            "Box.now_of(Int))",
            "List.of(Box.now_of(Unknown))",
            "(Any||Box.now_of(Unknown))",
            "Box.now_of(Function.of_arity())",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let function = rt
        .call(
            Value::Builtin("Box"),
            vec![Value::Builtin("String.from_int")],
            SITE,
        )
        .unwrap();
    assert!(annotation_matches(&function, "Box.now_of(Function.of_arity(1,~radix))").unwrap());
    let mut value = n("1");
    let mut annotation = "Int".to_owned();
    for _ in 0..128 {
        value = rt.call(Value::Builtin("Box"), vec![value], SITE).unwrap();
        annotation = format!("Box.now_of({annotation})");
    }
    assert!(annotation_matches(&value, &annotation).unwrap());
    assert!(annotation_matches(&Value::Void, &format!("Box.now_of({annotation})")).is_err());
}

#[test]
fn real_bound_predicates_compare_exactly_across_numeric_representations() {
    for (value, annotation, expected) in [
        ("1", "Real.at_least(1)", true),
        ("1.0", "Real.above(1)", false),
        ("1/2", "Real.at_most(0.5)", true),
        ("1/10", "Real.below(0.1)", true),
        ("0.1", "Real.above(1/10)", true),
        ("9007199254740993", "Real.above(9007199254740992.0)", true),
        (
            "9007199254740992.0",
            "Real.at_least(9007199254740993)",
            false,
        ),
        ("-0.0", "Real.at_least(0)", true),
        ("-0.0", "Real.above(0.0)", false),
        ("0", "Real.below(-0.0)", false),
        ("#inf", "Real.at_most(#inf)", true),
        ("#neginf", "Real.above(#neginf)", false),
        ("1", "Real.above(#neginf)", true),
        ("#nan", "Real.at_least(0)", false),
        ("#nan", "Real.at_most(#nan)", false),
        ("0", "Real.below(#nan)", false),
        ("255", "Real.at_least(0xff)", true),
        ("1000", "Real.at_most(1_000)", true),
    ] {
        assert_eq!(
            annotation_matches(&n(value), annotation).unwrap(),
            expected,
            "{value}: {annotation}"
        );
    }
    let huge = format!("1{}", "0".repeat(400));
    assert!(annotation_matches(&n(&huge), "Real.below(#inf)").unwrap());
    assert!(annotation_matches(&n("#inf"), &format!("Real.above({huge})")).unwrap());
    let tiny = format!("1/{huge}");
    assert!(annotation_matches(&n(&tiny), "Real.above(0.0)").unwrap());
    for value in [
        Value::Void,
        Value::Bool(false),
        Value::string("1"),
        Value::list(vec![]),
    ] {
        assert!(!annotation_matches(&value, "Real.at_least(0)").unwrap());
    }
    let Value::Number(number::Number::Inexact(zero)) =
        check_annotation(n("-0.0"), "Real.at_most(0)", SITE).unwrap()
    else {
        panic!()
    };
    assert_eq!(zero.to_bits(), (-0.0f64).to_bits());
    assert!(annotation_matches(
        &Value::list(vec![n("1"), n("2")]),
        "List.of((Real.above(0)&&Real.at_most(2)))"
    )
    .unwrap());
}

#[test]
fn real_bound_descriptors_validate_before_short_circuiting_and_shape_checks() {
    for value in [Value::Void, Value::list(vec![])] {
        for annotation in [
            "Real.above()",
            "Real.above(1,2)",
            "Real.above(--1)",
            "Real.above(1 + 2)",
            "Real.above(1/0)",
            "Real.above(#false)",
            "Real.above(0))",
            "Real.unknown(0)",
            "List.of(Real.above(Unknown))",
            "(Any||Real.at_most(Unknown))",
            "(Never&&Real.at_least(Unknown))",
            "!(Real.below(Unknown))",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut annotation = "Real.above(0)".to_owned();
    for _ in 0..128 {
        annotation = format!("List.of({annotation})");
    }
    assert!(annotation_matches(&Value::list(vec![]), &annotation).unwrap());
    assert!(annotation_matches(&Value::list(vec![]), &format!("List.of({annotation})")).is_err());
}

#[test]
fn numeric_intervals_preserve_exact_boundaries_endpoint_flags_and_integer_restrictions() {
    for (value, annotation, expected) in [
        ("0", "Int.in(0,2)", true),
        ("2", "Int.in(0,2)", true),
        ("0", "Int.in(0~exclusive,2)", false),
        ("2", "Int.in(0,2~exclusive)", false),
        ("1", "Int.in(0~exclusive,2~exclusive)", true),
        ("1.0", "Int.in(0,2)", false),
        ("1/2", "Int.in(0,2)", false),
        ("1", "Int.in(0,2/1)", true),
        ("1", "Int.in(2,0)", false),
        ("0", "Real.in(0,0)", true),
        ("0", "Real.in(0~exclusive,0)", false),
        ("1", "Real.in(2,0)", false),
        ("1.0", "Real.in(0,2)", true),
        ("1/2", "Real.in(0.5~inclusive,1)", true),
        ("1/10", "Real.in(0,0.1~exclusive)", true),
        ("0.1", "Real.in(0,1/10)", false),
        (
            "9007199254740993",
            "Int.in(9007199254740993,9007199254740993)",
            true,
        ),
        (
            "9007199254740992.0",
            "Real.in(9007199254740993,#inf)",
            false,
        ),
        ("-0.0", "Real.in(0,0)", true),
        ("0.0", "Real.in(-0.0~exclusive,1)", false),
        ("#inf", "Real.in(0,#inf)", true),
        ("#inf", "Real.in(0,#inf~exclusive)", false),
        ("#neginf", "Real.in(#neginf,0)", true),
        ("#nan", "Real.in(#neginf,#inf)", false),
        ("1", "Real.in(#nan,2)", false),
        ("1", "Real.in(0,#nan)", false),
    ] {
        assert_eq!(
            annotation_matches(&n(value), annotation).unwrap(),
            expected,
            "{value}: {annotation}"
        );
    }
    let huge = format!("1{}", "0".repeat(400));
    let tiny = format!("1/{huge}");
    assert!(annotation_matches(&n(&huge), &format!("Int.in(0,{huge})")).unwrap());
    assert!(annotation_matches(&n(&tiny), "Real.in(0~exclusive,1)").unwrap());
    for value in [
        Value::Void,
        Value::Bool(false),
        Value::string("1"),
        Value::list(vec![]),
    ] {
        assert!(!annotation_matches(&value, "Real.in(0,2)").unwrap());
    }
    let Value::Number(number::Number::Inexact(zero)) =
        check_annotation(n("-0.0"), "Real.in(0,0)", SITE).unwrap()
    else {
        panic!()
    };
    assert_eq!(zero.to_bits(), (-0.0f64).to_bits());
    assert!(annotation_matches(
        &Value::list(vec![n("1"), n("2")]),
        "List.of((Int.in(0,2)&&Real.above(0)))"
    )
    .unwrap());
}

#[test]
fn numeric_interval_descriptors_validate_both_bounds_before_short_circuit_or_shape_checks() {
    for value in [Value::Void, Value::list(vec![])] {
        for annotation in [
            "Int.in(0.0,2)",
            "Int.in(0,2.0)",
            "Int.in(1/2,2)",
            "Int.in(0,#inf)",
            "Int.in(0,#nan)",
            "Real.in(0)",
            "Real.in(0,1,2)",
            "Real.in(,1)",
            "Real.in(0,)",
            "Real.in(0~wrong,1)",
            "Real.in(0,1~exclusive~inclusive)",
            "Real.in(0,1/0)",
            "Real.in(0,--1)",
            "Real.in(0,1 + 2)",
            "Real.in(0,1))",
            "List.of(Int.in(0,2.0))",
            "(Any||Int.in(0.0,2))",
            "(Never&&Real.in(0,Unknown))",
            "!(Int.in(0,#inf))",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut annotation = "Real.in(0,1)".to_owned();
    for _ in 0..128 {
        annotation = format!("List.of({annotation})");
    }
    assert!(annotation_matches(&Value::list(vec![]), &annotation).unwrap());
    assert!(annotation_matches(&Value::list(vec![]), &format!("List.of({annotation})")).is_err());
}

#[test]
fn integer_range_predicates_cover_all_endpoint_shapes_without_narrowing() {
    for (value, annotation, expected) in [
        ("0", "Int.in(0..2)", true),
        ("2", "Int.in(0..2)", false),
        ("2", "Int.in(0..=2)", true),
        ("0", "Int.in(0<..2)", false),
        ("1", "Int.in(0<..2)", true),
        ("2", "Int.in(0<..=2)", true),
        ("0", "Int.in(0<..=2)", false),
        ("1", "Int.in(..2)", true),
        ("2", "Int.in(..2)", false),
        ("2", "Int.in(..=2)", true),
        ("2", "Int.in(2..)", true),
        ("2", "Int.in(2<..)", false),
        ("3", "Int.in(2<..)", true),
        ("-1", "Int.in(..)", true),
        ("0", "Int.in(0..=0)", true),
        ("0", "Int.in(0..0)", false),
        ("0", "Int.in(0<..=0)", false),
        ("1", "Int.in(0..2/1)", true),
        ("1.0", "Int.in(..)", false),
        ("1/2", "Int.in(..)", false),
        ("#nan", "Int.in(..)", false),
        ("#inf", "Int.in(..)", false),
        ("-0.0", "Int.in(..)", false),
    ] {
        assert_eq!(
            annotation_matches(&n(value), annotation).unwrap(),
            expected,
            "{value}: {annotation}"
        );
    }
    let huge = format!("1{}", "0".repeat(400));
    assert!(annotation_matches(&n(&huge), &format!("Int.in({huge}..)")).unwrap());
    assert!(!annotation_matches(&n(&huge), &format!("Int.in({huge}<..)")).unwrap());
    assert!(annotation_matches(&n(&format!("-{huge}")), "Int.in(..0)").unwrap());
    for value in [
        Value::Void,
        Value::Bool(false),
        Value::string("1"),
        Value::list(vec![]),
    ] {
        assert!(!annotation_matches(&value, "Int.in(..)").unwrap());
    }
    let original = n(&huge);
    assert_eq!(
        check_annotation(original, "Int.in(0..)", SITE)
            .unwrap()
            .to_string(),
        huge
    );
    assert!(annotation_matches(
        &Value::list(vec![n("1"), n("2")]),
        "List.of((Int.in(0<..=2)&&Real.above(0)))"
    )
    .unwrap());
}

#[test]
fn integer_range_descriptors_validate_all_endpoints_before_traversing_values() {
    for value in [Value::Void, Value::list(vec![])] {
        for annotation in [
            "Int.in(2..0)",
            "(Any||Int.in(2..0))",
            "Int.in(..=)",
            "Int.in(<..2)",
            "Int.in(1<..=)",
            "Int.in()",
            "Int.in(1)",
            "Int.in(0..1..2)",
            "Int.in(0...2)",
            "Int.in(0..2~inclusive)",
            "Int.in(0.0..2)",
            "Int.in(0..2.0)",
            "Int.in(1/2..2)",
            "Int.in(#neginf..)",
            "Int.in(..#nan)",
            "Int.in(..#inf)",
            "Int.in(0..1/0)",
            "Int.in(0..--1)",
            "Int.in(0..1))",
            "List.of(Int.in(0.0..))",
            "(Any||Int.in(..#inf))",
            "!(Int.in(#nan..))",
        ] {
            assert!(
                annotation_matches(&value, annotation).is_err(),
                "{annotation}"
            );
        }
    }
    let mut annotation = "Int.in(..)".to_owned();
    for _ in 0..128 {
        annotation = format!("List.of({annotation})");
    }
    assert!(annotation_matches(&Value::list(vec![]), &annotation).unwrap());
    assert!(annotation_matches(&Value::list(vec![]), &format!("List.of({annotation})")).is_err());
}

#[test]
fn byte_annotation_accepts_exact_integers_zero_through_255_and_preserves_values() {
    for byte in 0u16..=256 {
        let value = n(&byte.to_string());
        assert_eq!(annotation_matches(&value, "Byte").unwrap(), byte <= 255);
        if byte <= 255 {
            assert_eq!(
                check_annotation(value, "Byte", SITE).unwrap().to_string(),
                byte.to_string()
            );
        }
    }
    assert!(annotation_matches(&n("510/2"), "Byte").unwrap());
    for source in [
        "-1",
        "256",
        "1/2",
        "0.0",
        "255.0",
        "-0.0",
        "#inf",
        "#neginf",
        "#nan",
        "100000000000000000000000000000000",
    ] {
        assert!(!annotation_matches(&n(source), "Byte").unwrap(), "{source}");
    }
    for value in [
        Value::Void,
        Value::Bool(false),
        Value::Char('a'),
        Value::string("a"),
        Value::list(vec![]),
    ] {
        assert!(!annotation_matches(&value, "Byte").unwrap());
    }
}

#[test]
fn byte_annotations_compose_with_closed_predicates_and_report_source_failures() {
    assert!(annotation_matches(
        &Value::list(vec![n("0"), n("255")]),
        "List.of((Byte&&Int.in(0..=255)))"
    )
    .unwrap());
    assert!(!annotation_matches(&Value::list(vec![n("256")]), "List.of(Byte)").unwrap());
    assert!(annotation_matches(&n("256"), "!(Byte)").unwrap());
    let error = check_annotation(n("256"), "Byte", SITE).err().unwrap();
    let text = error.to_string();
    assert!(
        text.contains("unit.rhm:3:7") && text.contains("Byte"),
        "{text}"
    );
    assert!(annotation_matches(&Value::list(vec![]), "List.of((Byte||Unknown))").is_err());
}

#[test]
fn immutable_byte_strings_preserve_storage_contents_predicates_and_indexing() {
    let original = Value::bytes(vec![0, 128, 255]);
    assert!(original.equals(&Value::bytes(vec![0, 128, 255])));
    assert!(!original.equals(&Value::list(vec![n("0"), n("128"), n("255")])));
    assert!(!original.equals(&Value::string("\0")));
    for annotation in ["Bytes", "ImmutableBytes", "Sequence"] {
        assert!(annotation_matches(&original, annotation).unwrap());
    }
    assert!(!annotation_matches(&original, "BytesNoNull").unwrap());
    assert!(!annotation_matches(&original, "MutableBytes").unwrap());
    assert!(annotation_matches(&Value::bytes(vec![]), "BytesNoNull").unwrap());
    assert!(!annotation_matches(&Value::string("a"), "Bytes").unwrap());
    let checked = check_annotation(original.clone(), "ImmutableBytes", SITE).unwrap();
    let (Value::Bytes(a), Value::Bytes(b)) = (&original, &checked) else {
        panic!()
    };
    assert!(std::rc::Rc::ptr_eq(a, b));
    assert_eq!(index(checked, n("2"), SITE).unwrap().to_string(), "255");
    for bad in ["-1", "3", "1.0", "100000000000000000000000000000000"] {
        let error = index(original.clone(), n(bad), SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
    }
    assert!(annotation_matches(&Value::list(vec![original]), "List.of(ImmutableBytes)").unwrap());
}

#[test]
fn byte_string_iteration_uses_independent_cursors_and_retains_binary_storage() {
    let bytes = Value::bytes(vec![0, 128, 255]);
    let mut first = iteration_sequence(bytes.clone(), SITE).unwrap();
    let second = iteration_sequence(bytes, SITE).unwrap();
    assert_eq!(first.next().unwrap().to_string(), "0");
    assert_eq!(
        second.map(|x| x.to_string()).collect::<Vec<_>>(),
        ["0", "128", "255"]
    );
    assert_eq!(
        first.map(|x| x.to_string()).collect::<Vec<_>>(),
        ["128", "255"]
    );
    assert!(iteration_sequence(Value::bytes(vec![]), SITE)
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn bytes_namespace_functions_are_first_class_checked_and_consistent_with_methods() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::bytes(vec![97, 255]);
    assert!(annotation_matches(&Value::Builtin("Bytes.length"), "Function.of_arity(1)").unwrap());
    assert!(annotation_matches(&Value::Builtin("Bytes.get"), "Function.of_arity(2)").unwrap());
    assert_eq!(
        rt.call(Value::Builtin("Bytes.length"), vec![bytes.clone()], SITE)
            .unwrap()
            .to_string(),
        "2"
    );
    assert_eq!(
        rt.method(bytes.clone(), "length", vec![], SITE)
            .unwrap()
            .to_string(),
        "2"
    );
    assert_eq!(
        rt.call(
            Value::Builtin("Bytes.get"),
            vec![bytes.clone(), n("1")],
            SITE
        )
        .unwrap()
        .to_string(),
        "255"
    );
    assert_eq!(
        rt.method(bytes, "get", vec![n("0")], SITE)
            .unwrap()
            .to_string(),
        "97"
    );
    for (name, args) in [
        ("Bytes.length", vec![]),
        ("Bytes.length", vec![Value::string("a")]),
        ("Bytes.get", vec![Value::bytes(vec![]), n("0")]),
        ("Bytes.get", vec![Value::list(vec![n("1")]), n("0")]),
    ] {
        assert!(rt.call(Value::Builtin(name), args, SITE).is_err());
    }
}

#[test]
fn byte_strings_print_raw_bytes_convert_utf8_and_compare_contents_lexicographically() {
    let mut output = Vec::new();
    {
        let mut rt = Runtime::new(&mut output);
        rt.call(
            Value::Builtin("println"),
            vec![Value::bytes(vec![0, 255])],
            SITE,
        )
        .unwrap();
        let text = rt
            .call(
                Value::Builtin("to_string"),
                vec![Value::bytes(vec![97, 255])],
                SITE,
            )
            .unwrap();
        assert!(text.equals(&Value::string("a\u{fffd}")));
    }
    assert_eq!(output, b"\0\xff\n");
    assert_eq!(
        Value::list(vec![Value::bytes(vec![97, 255])]).to_string(),
        r##"[#"a\377"]"##
    );
    for (op, a, b, expected) in [
        ("<", vec![0, 255], vec![1], true),
        ("<=", vec![255], vec![255], true),
        (">", vec![128], vec![127], true),
        ("<", vec![97], vec![97, 0], true),
    ] {
        assert!(binary(op, Value::bytes(a), Value::bytes(b), SITE)
            .unwrap()
            .equals(&Value::Bool(expected)));
    }
    assert!(binary("<", Value::bytes(vec![]), Value::string(""), SITE).is_err());
    assert!(binary("++", Value::bytes(vec![]), Value::bytes(vec![]), SITE).is_err());
}

#[test]
fn byte_string_text_replaces_each_invalid_utf8_byte_and_keeps_valid_sequences() {
    for (bytes, expected) in [
        (vec![0xe2, 0x82], "��"),
        (vec![0xed, 0xa0, 0x80], "���"),
        (vec![0xc0, 0xaf], "��"),
        (vec![0xc3, 0xa9], "é"),
        (vec![0xe2, 0x28, 0xa1], "�(�"),
    ] {
        assert_eq!(Value::bytes(bytes).to_string(), expected);
    }
}

#[test]
fn byte_snapshots_share_storage_and_list_conversion_preserves_every_exact_byte() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for original in [Value::bytes(vec![]), Value::bytes((0..=255).collect())] {
        let Value::Bytes(storage) = &original else {
            panic!()
        };
        for result in [
            rt.method(original.clone(), "snapshot", vec![], SITE)
                .unwrap(),
            rt.call(
                Value::Builtin("Bytes.snapshot"),
                vec![original.clone()],
                SITE,
            )
            .unwrap(),
        ] {
            let Value::Bytes(snapshot) = result else {
                panic!()
            };
            assert!(Rc::ptr_eq(storage, &snapshot));
        }
        let expected = Value::list(storage.iter().map(|b| n(&b.to_string())).collect());
        for result in [
            rt.method(original.clone(), "to_list", vec![], SITE)
                .unwrap(),
            rt.call(
                Value::Builtin("Bytes.to_list"),
                vec![original.clone()],
                SITE,
            )
            .unwrap(),
        ] {
            assert!(result.equals(&expected));
            assert!(annotation_matches(&result, "List.of(Byte)").unwrap());
        }
    }
}

#[test]
fn byte_sequence_wrappers_retain_storage_identity_and_independent_fused_cursors() {
    use std::rc::Rc;
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::bytes(vec![0, 128, 255]);
    let Value::Bytes(storage) = &bytes else {
        panic!()
    };
    assert_eq!(Rc::strong_count(storage), 1);
    let sequence = rt
        .method(bytes.clone(), "to_sequence", vec![], SITE)
        .unwrap();
    assert_eq!(Rc::strong_count(storage), 2);
    assert!(sequence.equals(&sequence.clone()));
    assert!(!sequence.equals(
        &rt.call(
            Value::Builtin("Bytes.to_sequence"),
            vec![bytes.clone()],
            SITE
        )
        .unwrap()
    ));
    assert!(!sequence.equals(&bytes));
    assert!(annotation_matches(&sequence, "Sequence").unwrap());
    for annotation in [
        "Bytes",
        "ImmutableBytes",
        "MutableBytes",
        "BytesNoNull",
        "List",
    ] {
        assert!(!annotation_matches(&sequence, annotation).unwrap());
    }
    assert_eq!(sequence.to_string(), "Sequence.make(...)");
    let mut left = iteration_sequence(sequence.clone(), SITE).unwrap();
    let mut right = iteration_sequence(sequence.clone(), SITE).unwrap();
    assert_eq!(Rc::strong_count(storage), 4);
    assert!(left.next().unwrap().equals(&n("0")));
    assert!(left.next().unwrap().equals(&n("128")));
    assert!(right.next().unwrap().equals(&n("0")));
    assert!(left.next().unwrap().equals(&n("255")));
    assert!(left.next().is_none());
    assert!(left.next().is_none());
    assert_eq!(right.count(), 2);
    drop(left);
    assert_eq!(Rc::strong_count(storage), 2);
    assert_eq!(iteration_sequence(sequence, SITE).unwrap().count(), 3);
    let empty = rt
        .method(Value::bytes(vec![]), "to_sequence", vec![], SITE)
        .unwrap();
    assert!(iteration_sequence(empty, SITE).unwrap().next().is_none());
}

#[test]
fn bytes_conversion_namespace_contracts_arity_and_module_shadowing_are_checked() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let env = rt.scope(None);
    for name in ["snapshot", "to_list", "to_sequence"] {
        let namespace = rt.get(env, "Bytes", SITE).unwrap();
        let function = rt.member(namespace, name, SITE).unwrap();
        assert!(annotation_matches(&function, "Function.of_arity(1)").unwrap());
        assert!(!annotation_matches(&function, "Function.of_arity(0)").unwrap());
        for args in [
            vec![],
            vec![Value::bytes(vec![]), n("1")],
            vec![Value::string("a")],
            vec![Value::list(vec![])],
        ] {
            let error = rt
                .call(function.clone(), args, SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
        }
        assert!(rt
            .method(Value::bytes(vec![]), name, vec![n("1")], SITE)
            .is_err());
        let export = rt.scope(None);
        rt.bind(export, name, n("9"));
        let module = Value::module(export, vec![name.into()]);
        assert!(rt.member(module, name, SITE).unwrap().equals(&n("9")));
    }
}

#[test]
fn byte_text_decoders_preserve_unicode_and_replace_each_invalid_utf8_byte() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for (input, expected) in [
        (b"a\0b".to_vec(), "a\0b"),
        ("λ😀e\u{301}".as_bytes().to_vec(), "λ😀e\u{301}"),
        (vec![0xe2, 0x82], "??"),
        (vec![0xed, 0xa0, 0x80], "???"),
        (vec![0xc0, 0xaf], "??"),
        (vec![0xf4, 0x90, 0x80, 0x80], "????"),
        (vec![0xe2, 0x28, 0xa1], "?(?"),
    ] {
        let bytes = Value::bytes(input);
        let result = rt
            .method(bytes.clone(), "utf8_string", vec![Value::Char('?')], SITE)
            .unwrap();
        assert!(result.equals(&Value::string(expected)));
        let result = rt
            .call(
                Value::Builtin("Bytes.utf8_string"),
                vec![bytes, Value::Char('?')],
                SITE,
            )
            .unwrap();
        assert!(result.equals(&Value::string(expected)));
    }
    let bytes = Value::bytes((0..=255).collect());
    let expected: String = (0..=255u8).map(char::from).collect();
    for result in [
        rt.method(bytes.clone(), "latin1_string", vec![], SITE)
            .unwrap(),
        rt.call(Value::Builtin("Bytes.latin1_string"), vec![bytes], SITE)
            .unwrap(),
    ] {
        assert!(result.equals(&Value::string(&expected)));
    }
    assert!(rt
        .method(
            Value::bytes(vec![255]),
            "utf8_string",
            vec![Value::Char('😀')],
            SITE
        )
        .unwrap()
        .equals(&Value::string("😀")));
    assert!(rt
        .method(
            Value::bytes(vec![255]),
            "utf8_string",
            vec![Value::Char('\0')],
            SITE
        )
        .unwrap()
        .equals(&Value::string("\0")));
}

#[test]
fn byte_decoding_checks_byte_bounds_replacements_arity_and_strict_utf8() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::bytes(vec![255, 0xce, 0xbb, 255]);
    assert!(rt
        .method(
            bytes.clone(),
            "utf8_string",
            vec![Value::Bool(false), n("1"), n("3")],
            SITE
        )
        .unwrap()
        .equals(&Value::string("λ")));
    assert!(rt
        .method(
            bytes.clone(),
            "utf8_string",
            vec![Value::Bool(false), n("4")],
            SITE
        )
        .unwrap()
        .equals(&Value::string("")));
    for name in ["utf8_string", "latin1_string"] {
        for args in [
            vec![Value::Bool(true)],
            vec![n("0")],
            vec![Value::string("?")],
            vec![Value::Bool(false), n("-1")],
            vec![Value::Bool(false), n("1.0")],
            vec![Value::Bool(false), n("1/2")],
            vec![Value::Bool(false), n("999999999999999999999999999999")],
            vec![Value::Bool(false), n("3"), n("2")],
            vec![Value::Bool(false), n("0"), n("5")],
            vec![Value::Bool(false), n("0"), n("0"), n("0")],
        ] {
            let error = rt
                .method(bytes.clone(), name, args, SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.starts_with("unit.rhm:3:7:"), "{error}");
        }
    }
    for invalid in [
        vec![255],
        vec![0xe2, 0x82],
        vec![0xed, 0xa0, 0x80],
        vec![0xc0, 0xaf],
    ] {
        assert!(rt
            .method(Value::bytes(invalid), "utf8_string", vec![], SITE)
            .err()
            .unwrap()
            .to_string()
            .contains("not valid UTF-8"));
    }
    for name in ["Bytes.utf8_string", "Bytes.latin1_string"] {
        let function = Value::Builtin(name);
        for count in 1..=4 {
            assert!(annotation_matches(&function, &format!("Function.of_arity({count})")).unwrap());
        }
        for count in [0, 5] {
            assert!(
                !annotation_matches(&function, &format!("Function.of_arity({count})")).unwrap()
            );
        }
        for args in [
            vec![],
            vec![Value::string("a")],
            vec![Value::bytes(vec![]); 5],
        ] {
            assert!(rt.call(function.clone(), args, SITE).is_err());
        }
    }
}

#[test]
fn byte_decoding_preflights_decoded_output_budget_and_ignores_unselected_bytes() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let limit = 16 * 1024 * 1024;
    let bytes = Value::bytes(vec![b'a'; limit + 1]);
    assert!(rt
        .method(bytes.clone(), "utf8_string", vec![], SITE)
        .err()
        .unwrap()
        .to_string()
        .contains("current limit"));
    let result = rt
        .method(
            bytes.clone(),
            "utf8_string",
            vec![Value::Bool(false), n("1")],
            SITE,
        )
        .unwrap();
    assert!(matches!(result, Value::String(ref text) if text.len() == limit));
    let result = rt
        .method(
            bytes,
            "latin1_string",
            vec![Value::Bool(false), n(&limit.to_string())],
            SITE,
        )
        .unwrap();
    assert!(result.equals(&Value::string("a")));
    for (name, count, replacement) in [
        ("latin1_string", limit / 2 + 1, Value::Bool(false)),
        ("utf8_string", limit / 4 + 1, Value::Char('😀')),
    ] {
        let error = rt
            .method(
                Value::bytes(vec![255; count]),
                name,
                vec![replacement],
                SITE,
            )
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("16777216 UTF-8 bytes"), "{error}");
    }
}

#[test]
fn utf8_inspection_distinguishes_prefix_indices_current_characters_and_invalid_suffixes() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::bytes(vec![b'a', 255]);
    for (name, args, expected) in [
        ("utf8_length", vec![], Value::Bool(false)),
        ("utf8_ref", vec![n("0")], Value::Char('a')),
        ("utf8_ref", vec![n("1")], Value::Bool(false)),
        ("utf8_index", vec![n("1")], n("1")),
        ("utf8_index", vec![n("2")], Value::Bool(false)),
        ("utf8_length", vec![Value::Char('😀')], n("2")),
        (
            "utf8_ref",
            vec![n("1"), Value::Char('😀')],
            Value::Char('😀'),
        ),
        (
            "utf8_ref",
            vec![n("2"), Value::Char('?')],
            Value::Bool(false),
        ),
        (
            "utf8_index",
            vec![n("999999999999999999999999999999")],
            Value::Bool(false),
        ),
    ] {
        assert!(rt
            .method(bytes.clone(), name, args, SITE)
            .unwrap()
            .equals(&expected));
    }
    for scalar in [
        '\0',
        '\u{7f}',
        '\u{80}',
        '\u{7ff}',
        '\u{800}',
        '\u{d7ff}',
        '\u{e000}',
        '\u{ffff}',
        '\u{10000}',
        '\u{10ffff}',
    ] {
        let mut input = vec![b'x'];
        input.extend_from_slice(scalar.encode_utf8(&mut [0; 4]).as_bytes());
        input.push(255);
        let input = Value::bytes(input);
        assert!(rt
            .method(input.clone(), "utf8_ref", vec![n("1")], SITE)
            .unwrap()
            .equals(&Value::Char(scalar)));
        assert!(rt
            .method(input, "utf8_index", vec![n("1")], SITE)
            .unwrap()
            .equals(&n("1")));
    }
    for invalid in [
        vec![255],
        vec![0xe2, 0x82],
        vec![0xed, 0xa0, 0x80],
        vec![0xc0, 0xaf],
        vec![0xf4, 0x90, 0x80, 0x80],
    ] {
        let length = invalid.len();
        let bytes = Value::bytes(invalid);
        assert!(rt
            .method(bytes.clone(), "utf8_length", vec![], SITE)
            .unwrap()
            .equals(&Value::Bool(false)));
        assert!(rt
            .method(bytes.clone(), "utf8_length", vec![Value::Char('?')], SITE)
            .unwrap()
            .equals(&n(&length.to_string())));
        assert!(rt
            .method(bytes, "utf8_index", vec![n("0")], SITE)
            .unwrap()
            .equals(&n("0")));
    }
}

#[test]
fn utf8_inspection_checks_contracts_exact_skips_byte_bounds_and_callback_arities() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::bytes(vec![b'x', 0xce, 0xbb, b'y']);
    assert!(rt
        .method(
            bytes.clone(),
            "utf8_index",
            vec![n("1"), Value::Bool(false), n("1"), n("4")],
            SITE
        )
        .unwrap()
        .equals(&n("3")));
    assert!(rt
        .method(
            bytes.clone(),
            "utf8_ref",
            vec![n("0"), Value::Bool(false), n("1"), n("3")],
            SITE
        )
        .unwrap()
        .equals(&Value::Char('λ')));
    for name in ["utf8_ref", "utf8_index"] {
        for skip in [n("-1"), n("0.0"), n("1/2"), Value::Bool(false)] {
            let error = rt
                .method(bytes.clone(), name, vec![skip], SITE)
                .err()
                .unwrap()
                .to_string();
            assert!(error.contains("unit.rhm:3:7: UTF-8 skip"), "{error}");
        }
        for args in [
            vec![],
            vec![n("0"), Value::Bool(true)],
            vec![n("0"), Value::Bool(false), n("2"), n("1")],
            vec![n("99999999999999999999999999"), Value::Bool(false), n("9")],
        ] {
            assert!(rt.method(bytes.clone(), name, args, SITE).is_err());
        }
    }
    for (name, minimum, maximum) in [
        ("Bytes.utf8_length", 1, 4),
        ("Bytes.utf8_ref", 2, 5),
        ("Bytes.utf8_index", 2, 5),
    ] {
        let function = Value::Builtin(name);
        for count in 0..=6 {
            assert_eq!(
                annotation_matches(&function, &format!("Function.of_arity({count})")).unwrap(),
                (minimum..=maximum).contains(&count)
            );
        }
        assert!(rt.call(function.clone(), vec![], SITE).is_err());
        assert!(rt
            .call(
                function.clone(),
                vec![Value::bytes(vec![]); maximum + 1],
                SITE
            )
            .is_err());
        let mut wrong = vec![Value::string("a")];
        if minimum == 2 {
            wrong.push(n("0"));
        }
        assert!(rt.call(function, wrong, SITE).is_err());
    }
}

#[test]
fn utf8_inspection_does_not_allocate_decoded_text_or_apply_its_result_budget() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let count = 16 * 1024 * 1024 + 1;
    let bytes = Value::bytes(vec![b'a'; count]);
    assert!(rt
        .call(
            Value::Builtin("Bytes.utf8_length"),
            vec![bytes.clone()],
            SITE
        )
        .unwrap()
        .equals(&n(&count.to_string())));
    assert!(rt
        .method(bytes.clone(), "utf8_ref", vec![n("0")], SITE)
        .unwrap()
        .equals(&Value::Char('a')));
    assert!(rt
        .method(bytes, "utf8_index", vec![n("0")], SITE)
        .unwrap()
        .equals(&n("0")));
    assert!(rt
        .method(Value::bytes(vec![]), "utf8_length", vec![], SITE)
        .unwrap()
        .equals(&n("0")));
    for name in ["utf8_ref", "utf8_index"] {
        assert!(rt
            .method(
                Value::bytes(vec![]),
                name,
                vec![n("0"), Value::Char('?')],
                SITE
            )
            .unwrap()
            .equals(&Value::Bool(false)));
    }
}

#[test]
fn mutable_bytes_validate_before_writing_preserve_aliases_and_snapshot_storage() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = rt
        .call(
            Value::Builtin("Bytes.from_list"),
            vec![Value::list(vec![n("97"), n("255")])],
            SITE,
        )
        .unwrap();
    let alias = bytes.clone();
    let frozen = rt.method(bytes.clone(), "snapshot", vec![], SITE).unwrap();
    let copy = rt.method(bytes.clone(), "copy", vec![], SITE).unwrap();
    assert!(bytes.equals(&alias));
    assert!(!bytes.equals(&copy));
    assert!(!bytes.equals(&frozen));
    for args in [
        vec![n("2"), n("0")],
        vec![n("0"), n("256")],
        vec![n("-1"), n("0")],
        vec![n("0"), n("1.0")],
        vec![n("0")],
    ] {
        let error = rt
            .method(bytes.clone(), "set", args, SITE)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("unit.rhm:3:7"), "{error}");
        assert_eq!(
            rt.method(bytes.clone(), "to_list", vec![], SITE)
                .unwrap()
                .to_string(),
            "[97, 255]"
        );
    }
    assert!(matches!(
        rt.method(alias, "set", vec![n("0"), n("0")], SITE).unwrap(),
        Value::Void
    ));
    assert_eq!(
        rt.method(bytes.clone(), "to_list", vec![], SITE)
            .unwrap()
            .to_string(),
        "[0, 255]"
    );
    assert_eq!(
        rt.method(frozen.clone(), "to_list", vec![], SITE)
            .unwrap()
            .to_string(),
        "[97, 255]"
    );
    assert_eq!(
        rt.method(copy, "to_list", vec![], SITE)
            .unwrap()
            .to_string(),
        "[97, 255]"
    );
    assert!(annotation_matches(&bytes, "MutableBytes").unwrap());
    assert!(!annotation_matches(&bytes, "BytesNoNull").unwrap());
    assert!(rt
        .method(frozen, "set", vec![n("0"), n("1")], SITE)
        .is_err());
}

#[test]
fn mutable_bytes_cursors_observe_writes_without_retaining_borrows() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    let bytes = Value::mutable_bytes(vec![1, 2, 3]);
    let seq = rt
        .method(bytes.clone(), "to_sequence", vec![], SITE)
        .unwrap();
    let mut a = iteration_sequence(seq.clone(), SITE).unwrap();
    let mut b = iteration_sequence(bytes.clone(), SITE).unwrap();
    assert_eq!(a.next().unwrap().to_string(), "1");
    rt.method(bytes.clone(), "set", vec![n("1"), n("255")], SITE)
        .unwrap();
    assert_eq!(a.next().unwrap().to_string(), "255");
    assert_eq!(b.next().unwrap().to_string(), "1");
    assert_eq!(b.next().unwrap().to_string(), "255");
    drop(bytes);
    assert_eq!(
        iteration_sequence(seq, SITE)
            .unwrap()
            .map(|x| x.to_string())
            .collect::<Vec<_>>(),
        ["1", "255", "3"]
    );
}

#[test]
fn mutable_bytes_constructors_enforce_exact_contracts_budgets_and_arities() {
    let mut output = Vec::new();
    let mut rt = Runtime::new(&mut output);
    for args in [
        vec![],
        vec![n("-1")],
        vec![n("1.0")],
        vec![n("1/2")],
        vec![n("16777217")],
        vec![n("999999999999999999999999999999999")],
        vec![n("0"), n("256")],
        vec![n("0"), n("-1")],
        vec![n("0"), n("1.0")],
        vec![n("1"), n("1"), n("1")],
    ] {
        assert!(rt.call(Value::Builtin("Bytes.make"), args, SITE).is_err());
    }
    for args in [
        vec![],
        vec![Value::string("a")],
        vec![Value::list(vec![n("0"), n("256")])],
        vec![Value::list(vec![n("1.0")])],
        vec![Value::list(vec![]), Value::list(vec![])],
    ] {
        assert!(rt
            .call(Value::Builtin("Bytes.from_list"), args, SITE)
            .is_err());
    }
    for (name, min, max) in [
        ("Bytes.make", 1, 2),
        ("Bytes.from_list", 1, 1),
        ("Bytes.copy", 1, 1),
        ("Bytes.set", 3, 3),
    ] {
        for arity in 0..=4 {
            assert_eq!(
                annotation_matches(
                    &Value::Builtin(name),
                    &format!("Function.of_arity({arity})")
                )
                .unwrap(),
                (min..=max).contains(&arity),
                "{name}/{arity}"
            );
        }
    }
    let limit = Value::mutable_bytes(vec![0; 16 * 1024 * 1024 + 1]);
    for method in ["copy", "snapshot"] {
        assert!(rt
            .method(limit.clone(), method, vec![], SITE)
            .err()
            .unwrap()
            .message
            .contains("16777216 bytes"));
    }
}

#[test]
fn empty_mutable_bytes_share_public_equality_but_not_immutable_equality() {
    let a = Value::mutable_bytes(vec![]);
    let b = Value::mutable_bytes(vec![]);
    let immutable = Value::bytes(vec![]);
    assert!(a.equals(&b));
    assert!(!a.equals(&immutable));
    assert!(!immutable.equals(&a));
    assert!(!Value::mutable_bytes(vec![0]).equals(&Value::mutable_bytes(vec![0])));
}
