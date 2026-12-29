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
