use rhombus_rust_frontend::{
    ast::*,
    check,
    lexer::{lex, Kind},
};

#[test]
fn matches_parses_closed_patterns_without_creating_or_resolving_bindings() {
    let expr = expression("[1, 2] ! matches [(1), & rest]");
    let ExprKind::Matches {
        value,
        pattern,
        inverted,
    } = expr.kind
    else {
        panic!()
    };
    assert!(inverted);
    assert!(matches!(value.kind, ExprKind::List(_)));
    let PatternKind::List { elements, rest } = pattern.kind else {
        panic!()
    };
    assert_eq!(elements.len(), 1);
    assert!(rest.is_some());
    assert_eq!(expr.span.end, 30);
    for source in [
        "1 matches unknown",
        "1 matches mutable x",
        "[1, 2] matches [x, x]",
        "1 matches matches",
        "1 matches ((x))",
        "def x = 9\n1 matches mutable x\nx",
        "def (x) = 1\nx",
        "fun f((x)): x",
    ] {
        check(source).unwrap();
    }
    assert!(check("1 matches x\nx")
        .unwrap_err()
        .message
        .contains("unbound"));
    assert!(check("1 matches [mutable x]\nx := 2").is_err());
    assert!(check("missing matches _")
        .unwrap_err()
        .message
        .contains("unbound"));
}

#[test]
fn matches_precedence_exposes_the_boolean_to_following_operators() {
    for source in [
        "1 + 2 matches 3",
        "!1 matches #false",
        "1 matches x && #false",
        "1 matches x || #false",
        "1 matches x :: Boolean",
        "1 matches x == #true",
        "1 matches x matches #true",
        "1 matches x is_a Boolean",
        "1 is_a Int matches #true",
        "1 matches x + 2",
        "1 matches x compose to_string",
        "1 .. matches _",
        "1 .. 3 matches _",
        "(1 == 2) matches #false",
    ] {
        check(source).unwrap();
    }
    for source in ["1 == 2 matches _", "1 < 2 !matches _", "1 in [] matches _"] {
        assert!(check(source).is_err(), "{source}");
    }
    let ExprKind::Binary { op, left, .. } = expression("1 matches x && #false").kind else {
        panic!()
    };
    assert_eq!(op, "&&");
    assert!(matches!(left.kind, ExprKind::Matches { .. }));
    let ExprKind::Checked { value, .. } = expression("1 matches x :: Boolean").kind else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::Matches { .. }));
    let ExprKind::Matches { value, .. } = expression("1 .. matches _").kind else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::RangeFrom { .. }));
}

#[test]
fn matches_rejects_unsupported_patterns_and_bounds_nested_syntax() {
    for source in [
        "1 matches",
        "1 !matches",
        "1 matches ()",
        "1 matches (x, y)",
        "1 matches x(y)",
        "1 matches x.y",
        "1 matches x[0]",
        "1 matches [x, & y, z]",
        "1 matches [x, & y, & z]",
        "1 matches (x",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    for (open, close) in [("(", ")"), ("[", "]")] {
        let source = format!("1 matches {}x{}", open.repeat(200), close.repeat(200));
        assert!(check(&source).unwrap_err().message.contains("nesting"));
    }
}

#[test]
fn matches_visits_the_operand_imports_but_not_pattern_names() {
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as m\nm.value matches m\nm.test() !matches [unknown]").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["m.value", "m.test"]);
}

fn expression(source: &str) -> Expr {
    let mut p = check(source).unwrap();
    match p.body.remove(0).kind {
        StmtKind::Expr(e) => e,
        _ => panic!("expected expression"),
    }
}

#[test]
fn arithmetic_precedence_and_associativity() {
    let e = expression("1 + 2 * 3 ** 4 ** 5");
    let ExprKind::Binary { op, right, .. } = e.kind else {
        panic!()
    };
    assert_eq!(op, "+");
    let ExprKind::Binary { op, right, .. } = right.kind else {
        panic!()
    };
    assert_eq!(op, "*");
    let ExprKind::Binary { op, right, .. } = right.kind else {
        panic!()
    };
    assert_eq!(op, "**");
    assert!(matches!(right.kind, ExprKind::Binary { ref op, .. } if op == "**"));
    let ExprKind::Binary { op, left, .. } = expression("10 - 3 - 2").kind else {
        panic!()
    };
    assert_eq!(op, "-");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "-"));
    let ExprKind::Binary { op, left, .. } = expression("-1 mod 7").kind else {
        panic!()
    };
    assert_eq!(op, "mod");
    assert!(matches!(left.kind, ExprKind::Number(ref n) if n == "-1"));
}

#[test]
fn signed_and_rational_literals_preserve_shrubbery_boundaries() {
    assert!(matches!(expression("-2").kind, ExprKind::Number(ref n) if n == "-2"));
    assert!(matches!(expression("- 2").kind, ExprKind::Unary { .. }));
    let ExprKind::Binary { left, .. } = expression("-2 ** 2").kind else {
        panic!()
    };
    assert!(matches!(left.kind, ExprKind::Number(ref n) if n == "-2"));
    let ExprKind::Unary { value, .. } = expression("- 2 ** 2").kind else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::Binary { .. }));
    let ExprKind::Binary { right, .. } = expression("2 ** 1/2").kind else {
        panic!()
    };
    assert!(matches!(right.kind, ExprKind::Number(ref n) if n == "1/2"));
    let ExprKind::Binary { op, right, .. } = expression("8 div 2 * 2").kind else {
        panic!()
    };
    assert_eq!(op, "div");
    assert!(matches!(right.kind, ExprKind::Binary { ref op, .. } if op == "*"));
    for s in ["5 -2", "2*-2", "1/0", "1/00"] {
        assert!(check(s).is_err(), "{s}");
    }
}

#[test]
fn functions_closures_mutation_and_if_layout() {
    check("#lang rhombus\nfun fact(n):\n  if n == 0\n  | 1\n  | n * fact(n - 1)\ndef mutable count = 0\ndef make:\n  fun (x):\n    fun (y):\n      count := count + 1\n      x + y\ncheck fact(6) ~is 720\nprintln(make(1)(2))\n").unwrap();
}

#[test]
fn mutual_recursion_and_forward_references_resolve() {
    check("fun even(n): if n == 0 | #true | odd(n-1)\nfun odd(n): if n == 0 | #false | even(n-1)\neven(8)").unwrap();
}

#[test]
fn lex_unicode_crlf_comments_and_delimiter_continuation() {
    let tokens = lex(
        "#lang rhombus\r\ndef 名前 = [\r\n  0xff, // hex\r\n  \"\\u0041\\U0001F600\",\r\n]\r\n",
    )
    .unwrap();
    assert!(tokens.iter().any(|t| t.kind == Kind::Ident("名前".into())));
    assert!(tokens.iter().any(|t| t.kind == Kind::String("A😀".into())));
    assert!(!tokens.iter().any(|t| t.kind == Kind::Indent));
    check("/* outer /* inner */ end */\ndef x = 1 /* note */ + 2\nx").unwrap();
}

#[test]
fn source_locations_use_character_columns_and_byte_offsets() {
    let tokens = lex("def café = \"é\"\n  missing").unwrap();
    let t = tokens
        .iter()
        .find(|t| t.kind == Kind::Ident("missing".into()))
        .unwrap();
    assert_eq!((t.span.line, t.span.column), (2, 3));
    assert_eq!(
        &"def café = \"é\"\n  missing"[t.span.start..t.span.end],
        "missing"
    );
    let error = check("def café = 1\nmissing").unwrap_err();
    assert!(error
        .render("test.rhm", "def café = 1\nmissing")
        .contains("test.rhm:2:1: error: unbound identifier missing"));
}

#[test]
fn rejects_non_associative_comparisons() {
    for s in ["1 < 2 < 3", "1 == 2 != 3"] {
        assert!(check(s).unwrap_err().message.contains("non-associative"));
    }
    check("(1 < 2) && (2 < 3)").unwrap();
}

#[test]
fn rejects_invalid_scope_and_assignment() {
    for (s, expected) in [
        ("def x = 1\nx := 2", "immutable"),
        ("def x = 1\ndef x = 2", "duplicate definition"),
        ("fun f(x, x): x", "duplicate parameter"),
        ("unknown(1)", "unbound identifier"),
        (
            "def x:\n  def hidden = 1\n  hidden\nhidden",
            "unbound identifier",
        ),
    ] {
        assert!(check(s).unwrap_err().message.contains(expected), "{s}");
    }
}

#[test]
fn rejects_incorrect_lexemes_and_unimplemented_forms() {
    for s in [
        "\"unterminated",
        "\"\\uD800\"",
        "0x",
        "1__2",
        "#falsehood",
        "[1)",
        "(1",
        "/* never closed",
        "def x =\n  1\n x",
        "\t1",
        "import rhombus/date",
        "class Posn(x, y)",
        "expr.macro 'x': '1'",
        "#lang racket",
        "1.unknown()",
    ] {
        assert!(check(s).is_err(), "unexpectedly accepted {s:?}");
    }
}

#[test]
fn empty_file_and_trailing_comments_are_valid() {
    assert!(check("").unwrap().body.is_empty());
    check("def x = 1\n// trailing comment with no newline").unwrap();
    check("def x = 1; x + 2;").unwrap();
}

#[test]
fn excessive_expression_nesting_is_a_diagnostic() {
    for source in [
        format!("{}1{}", "(".repeat(200), ")".repeat(200)),
        format!("{}0", "for (n in []): ".repeat(200)),
        format!(
            "{}{}0{}",
            "(".repeat(100),
            "for (n in []): ".repeat(200),
            ")".repeat(100)
        ),
    ] {
        assert!(check(&source).unwrap_err().message.contains("nesting"));
    }
}

#[test]
fn file_imports_exports_and_qualified_members() {
    let program = check("import:\n  \"path/math.rhm\"\n  \"other-file.rhm\" as other\nexport: answer math\ndef answer = math.square(other.value)\n").unwrap();
    let StmtKind::Import(imports) = &program.body[0].kind else {
        panic!()
    };
    assert_eq!(imports[0].alias, "math");
    assert_eq!(imports[1].alias, "other");
    check("import: \"math.rhm\"\nexport:\n  x y\n  math\ndef x = math.pi\ndef y = math.square(2)")
        .unwrap();
    // A local binding shadows a module prefix, including inside closures.
    assert!(check("import \"math.rhm\"\nfun f(math): math.pi")
        .unwrap_err()
        .message
        .contains("field access"));
}

#[test]
fn rejects_invalid_module_forms_and_scopes() {
    for (source, message) in [
        ("import \"other-file.rhm\"", "use as"),
        ("import \"\"", "empty"),
        ("import\n  \"math.rhm\"", "quoted"),
        ("import \"math.rhm\"\ndef math = 1", "duplicate definition"),
        ("export missing", "unbound identifier"),
        ("def x = 1\nexport x\nexport x", "duplicate export"),
        ("fun f():\n  import \"math.rhm\"\n  1", "module body"),
        ("fun f():\n  export f\n  1", "module body"),
        ("import \"math.rhm\" open", "expected a new statement"),
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains(message),
            "{source}: {}",
            error.message
        );
    }
}

#[test]
fn optional_parameters_preserve_default_expressions_and_earlier_scope() {
    let program = check("fun f(x, y = x + 1, z = y): z").unwrap();
    let StmtKind::Define { value, .. } = &program.body[0].kind else {
        panic!()
    };
    let ExprKind::Function { params, .. } = &value.kind else {
        panic!()
    };
    assert!(params[0].default.is_none());
    assert_eq!(params[1].pattern.bindings()[0].0, "y");
    assert!(matches!(
        params[1].default.as_ref().unwrap().kind,
        ExprKind::Binary { .. }
    ));
    check("def x = 9\nfun f(x = x): x").unwrap();
    check("def y = 8\nfun f(x = fun (): y, y = 1): x()").unwrap();
    check("def f = fun (x = 1,): x").unwrap();
}

#[test]
fn invalid_optional_parameter_order_duplicates_and_scope_are_diagnostics() {
    for (source, expected) in [
        (
            "fun f(x = 1, y): x + y",
            "required positional parameters must precede",
        ),
        ("fun f(x = 1, x = 2): x", "duplicate parameter"),
        ("fun f(x = x): x", "unbound identifier x"),
        ("fun f(x = y, y = 1): x", "unbound identifier y"),
        (
            "fun f(x = hidden):\n  def hidden = 1\n  x",
            "unbound identifier hidden",
        ),
        ("fun f(x = 1):\n  def x = 2\n  x", "duplicate definition x"),
        ("fun f(x =): x", "expected an expression"),
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{source}: {}",
            error.message
        );
    }
}

#[test]
fn conditionals_accept_ordered_clauses_guards_and_aligned_body_statements() {
    let program = check("cond\n| #false: 1\n| ~else 2\ndef next = 3\nnext").unwrap();
    assert_eq!(
        program.body.len(),
        3,
        "cond must preserve the following newline"
    );
    let StmtKind::Expr(Expr {
        kind: ExprKind::Cond { clauses, otherwise },
        ..
    }) = &program.body[0].kind
    else {
        panic!()
    };
    assert_eq!(clauses.len(), 1);
    assert!(otherwise.is_some());
    check("when #true\n| def local = 1\n  local + 1\nunless #false | 3").unwrap();
    check("if #true\n| def local = 1\n  local\n| 0").unwrap();
    check("check (cond | #true: 1 | ~else: 2) ~is 1").unwrap();
    let tokens = lex("~else ~elsewhere ~is").unwrap();
    assert!(matches!(&tokens[0].kind, Kind::Keyword(s) if s == "else"));
    assert!(matches!(&tokens[1].kind, Kind::Keyword(s) if s == "elsewhere"));
    assert_eq!(tokens[2].kind, Kind::Op("~is".into()));
}

#[test]
fn malformed_conditional_clauses_and_branch_scope_are_diagnostics() {
    for (source, expected) in [
        ("cond", "expected at least one"),
        ("cond | #true 1", "expected :"),
        ("cond | ~else: 1 | #true: 2", "~else must be the last"),
        ("cond | ~else: 1 | ~else: 2", "~else must be the last"),
        ("cond | ~elsewhere: 1", "expected an expression"),
        ("when #true", "expected |"),
        ("unless #false |", "expected an expression"),
        ("when #true |: 1", "expected an expression"),
        ("if #true |: 1 | 2", "expected an expression"),
        (
            "when #true\n| def hidden = 1\n  hidden\nhidden",
            "unbound identifier hidden",
        ),
        (
            "cond\n| #true:\n    def hidden = 1\n    hidden\n| ~else: hidden",
            "unbound identifier hidden",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{source}: {}",
            error.message
        );
    }
    let source = format!("cond\n{}", "| #false: 0\n".repeat(65));
    assert!(check(&source)
        .unwrap_err()
        .message
        .contains("64 test clauses"));
}

#[test]
fn rest_parameters_and_call_splices_have_explicit_ast_and_scope() {
    let program = check("fun f(x, y = x, & rest): rest\nf(1, & [2, 3])").unwrap();
    let StmtKind::Define { value, .. } = &program.body[0].kind else {
        panic!()
    };
    let ExprKind::Function { params, rest, .. } = &value.kind else {
        panic!()
    };
    assert_eq!(params.len(), 2);
    assert_eq!(rest.as_ref().unwrap().bindings()[0].0, "rest");
    let StmtKind::Expr(Expr {
        kind: ExprKind::Call { args, .. },
        ..
    }) = &program.body[1].kind
    else {
        panic!()
    };
    assert_eq!(
        args.iter().map(|a| a.splice).collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!((args[1].span.line, args[1].span.column), (2, 6));
    check("def f = fun (& xs,): xs\nf(& [],)").unwrap();
    check("def xs = 9\nfun f(x = fun (): xs, & xs): x()").unwrap();
    check("fun f(& xs): xs.length()\nf(& [1, 2])").unwrap();
}

#[test]
fn malformed_rest_syntax_and_out_of_scope_splices_are_rejected() {
    for (source, expected) in [
        ("fun f(& xs, y): y", "rest parameter must be last"),
        ("fun f(& xs, & ys): xs", "rest parameter must be last"),
        ("fun f(& xs = []): xs", "rest parameter must be last"),
        ("fun f(x, & x): x", "duplicate parameter x"),
        (
            "fun f(& xs):\n  def xs = []\n  xs",
            "duplicate definition xs",
        ),
        ("fun f(x = xs, & xs): x", "unbound identifier xs"),
        ("fun f(& xs): xs\nxs", "unbound identifier xs"),
        ("println(& missing)", "unbound identifier missing"),
        ("fun f(&): 1", "expected an identifier"),
        ("println(&)", "expected an expression"),
        ("& []", "expected an expression"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn immutable_list_methods_resolve_arguments_and_receiver_expressions() {
    check(include_str!("../../../examples/lists.rhm")).unwrap();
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
        let error = check(&format!("[].{method}(missing)")).unwrap_err();
        assert!(
            error.message.contains("unbound identifier missing"),
            "{method}: {error:?}"
        );
    }
}

#[test]
fn imported_member_checks_reuse_parameter_default_and_block_shadowing_scopes() {
    use std::cell::RefCell;
    let program = check("import \"dep.rhm\"\nfun local(dep): dep.length()\nfun defaults(dep = dep.items): dep.length()\nfun earlier(dep, x = dep.length()): x\nfun body():\n  def dep = []\n  dep.length()\ndef nested:\n  def dep = []\n  dep.length()\ndep.items.length()\n").unwrap();
    let seen = RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        seen.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    let seen = seen.into_inner();
    assert_eq!(seen.iter().filter(|path| *path == "dep.items").count(), 2);
    assert!(seen.contains(&"dep.items.length".to_owned()));
    assert!(!seen.contains(&"dep.length".to_owned()));
}

#[test]
fn imported_member_checks_visit_dead_code_defaults_and_nested_functions() {
    use rhombus_rust_frontend::diagnostic::Diagnostic;
    for source in [
        "import \"dep.rhm\"\nfun unused(): dep.hidden",
        "import \"dep.rhm\"\nif #false | dep.hidden | 0",
        "import \"dep.rhm\"\nfun f(dep = dep.hidden): dep",
        "import \"dep.rhm\"\nfun f(x = dep.hidden, & dep): x",
        "import \"dep.rhm\"\nfun f(x = dep.hidden):\n  def dep = []\n  x",
        "import \"dep.rhm\"\nfun f(): fun (): dep.hidden()",
    ] {
        let program = check(source).unwrap();
        let error =
            rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, span| {
                if path == ["dep", "hidden"] {
                    Err(Diagnostic::new(span, "not exported"))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
        assert_eq!(error.message, "not exported", "{source}");
        assert!(error.span.line >= 2);
    }
}

#[test]
fn unicode_string_methods_resolve_their_arguments() {
    check(include_str!("../../../examples/strings.rhm")).unwrap();
    for method in [
        "substring",
        "find",
        "contains",
        "starts_with",
        "ends_with",
        "utf8_length",
    ] {
        let error = check(&format!("\"text\".{method}(missing)")).unwrap_err();
        assert!(
            error.message.contains("unbound identifier missing"),
            "{method}: {error:?}"
        );
    }
}

#[test]
fn sequential_let_bindings_have_their_own_ast_and_lexical_prefixes() {
    let program = check("let x = 1\nlet mutable x = x + 1\nx := 3").unwrap();
    for (statement, mutable) in program.body.iter().take(2).zip([false, true]) {
        let StmtKind::Let { pattern, .. } = &statement.kind else {
            panic!("expected let")
        };
        assert!(matches!(pattern.kind, PatternKind::Name { mutable: flag, .. } if flag == mutable));
    }
    check(include_str!("../../../examples/let.rhm")).unwrap();
    check("def x = 1\ndef result:\n  let x = x + 1\n  x").unwrap();
    check("fun f(x):\n  let x = x + 1\n  x").unwrap();
    check("let x:\n  let y = 1\n  y\nx").unwrap();
}

#[test]
fn invalid_let_visibility_mutability_and_definition_collisions_are_diagnostics() {
    for (source, expected) in [
        ("x\nlet x = 1", "unbound identifier x"),
        ("let x = x", "unbound identifier x"),
        (
            "let get = fun (): later\nlet later = 1",
            "unbound identifier later",
        ),
        ("let x = 1\nx := 2", "immutable binding x"),
        ("def x = 1\nlet x = 2", "both def and let"),
        ("let x = 1\ndef x = 2", "both def and let"),
        ("let f = 1\nfun f(): 2", "both def and let"),
        ("fun f():\n  let x = 1", "cannot end with let"),
        ("def x:\n  let y = 1", "cannot end with let"),
        (
            "def x:\n  let hidden = 1\n  hidden\nhidden",
            "unbound identifier hidden",
        ),
        (
            "let mutable x = 1\nlet x = 2\nx := 3",
            "immutable binding x",
        ),
        ("export x\nlet x = 1", "unbound identifier x"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn module_member_link_checks_follow_sequential_shadowing() {
    use std::cell::RefCell;
    let program =
        check("import \"lib.rhm\" as lib\nlet before = lib.items\nlet lib = []\nlib.length()")
            .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["lib.items"]);
}

#[test]
fn list_splices_preserve_element_structure_and_source_spans() {
    let ExprKind::List(elements) = expression("[1, & [2, 3], 4, & [],]").kind else {
        panic!("expected a list construction")
    };
    assert_eq!(
        elements.iter().map(|e| e.splice).collect::<Vec<_>>(),
        [false, true, false, true]
    );
    assert_eq!(elements[1].span.column, 5);
    assert_eq!(elements[1].value.span.column, 7);
    assert_eq!(elements[3].span.column, 18);
    check(include_str!("../../../examples/list-splices.rhm")).unwrap();
    check("def xs = [1]\n[\n  & xs,\n  2,\n  & [],\n]").unwrap();
}

#[test]
fn malformed_list_splices_and_unbound_operands_are_diagnostics() {
    for (source, expected) in [
        ("[& missing]", "unbound identifier missing"),
        ("[&]", "expected an expression"),
        ("[1, &, 2]", "expected an expression"),
        ("[& & []]", "expected an expression"),
        ("[& [] & []]", "expected comma or ]"),
        ("[& [] 1]", "expected comma or ]"),
        ("[1, ...]", "unsupported character"),
        ("[& [], ...]", "unsupported character"),
        ("& []", "expected an expression"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn imported_member_checks_visit_every_list_splice_operand() {
    use std::cell::RefCell;
    let program =
        check("import \"data.rhm\" as data\n[& data.items, data.other, & data.more]").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        ["data.items", "data.other", "data.more"]
    );
}

#[test]
fn definition_patterns_record_nested_shapes_rest_discards_and_mutability() {
    let program = check("def [x, [mutable y, _], & [z]] = [1, [2, 3], 4]").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!("expected def")
    };
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(name, mutable, _)| (*name, *mutable))
            .collect::<Vec<_>>(),
        [("x", false), ("y", true), ("z", false)]
    );
    assert_eq!(pattern.span.column, 5);
    let PatternKind::List { elements, rest } = &pattern.kind else {
        panic!("expected list")
    };
    assert_eq!(elements.len(), 2);
    assert!(matches!(
        rest.as_ref().unwrap().kind,
        PatternKind::List { .. }
    ));
    assert!(matches!(elements[1].kind, PatternKind::List { .. }));
    check(include_str!("../../../examples/binding-patterns.rhm")).unwrap();
    check("def [] = []\ndef _ = 1\ndef _ = 2\nlet _ = 3").unwrap();
    check("fun f(x):\n  let [x] = [x + 1]\n  x").unwrap();
}

#[test]
fn pattern_names_obey_duplicate_scope_initialization_and_mutability_rules() {
    for (source, expected) in [
        ("def [x, x] = [1, 2]", "duplicate definition x"),
        ("def [x, [x]] = [1, [2]]", "duplicate definition x"),
        ("let [x, & x] = [1, 2]", "duplicate binding x"),
        ("let [x] = [x]", "unbound identifier x"),
        ("let [x, y] = [1, x]", "unbound identifier x"),
        ("let [x] = [1]\ndef [x] = [2]", "both def and let"),
        ("def [x, mutable y] = [1, 2]\nx := 3", "immutable binding x"),
        ("fun f(x):\n  def [x] = [1]\n  x", "duplicate definition x"),
        ("def [x] = [1]\nlet [x] = [2]", "both def and let"),
        ("def _ = 1\n_", "unbound identifier _"),
        ("def [_, _] = [1, 2]\nexport _", "unbound identifier _"),
        (
            "let [x] = [1]\nlet [x] = [2]\nx := 3",
            "immutable binding x",
        ),
        (
            "def result:\n  let [hidden] = [1]\n  hidden\nhidden",
            "unbound identifier hidden",
        ),
        ("fun f():\n  let [x] = [1]", "cannot end with let"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn unsupported_or_excessively_nested_binding_patterns_are_diagnostics() {
    for source in [
        "def [x, & tail, y] = []",
        "def [& xs, & ys] = []",
        "def [x, &] = []",
        "def List[x] = [1]",
        "def mutable [x] = [1]",
        "def [x, ...] = [1]",
        "def [x y] = [1, 2]",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("def {}x{} = []", "[".repeat(300), "]".repeat(300));
    let error = check(&source).unwrap_err();
    assert!(
        error.message.contains("binding pattern nesting"),
        "{error:?}"
    );
}

#[test]
fn imported_member_checks_follow_pattern_shadowing_after_initializers() {
    use std::cell::RefCell;
    let program =
        check("import \"data.rhm\" as data\nlet [data] = [data.items]\ndata.length()").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.items"]);
}

#[test]
fn function_parameter_patterns_record_arity_positions_defaults_and_leaf_bindings() {
    let program = check("fun f([a, mutable b], _ = 1, & [c, & tail]): [a, b, c, tail]").unwrap();
    let StmtKind::Define { value, .. } = &program.body[0].kind else {
        panic!("expected function")
    };
    let ExprKind::Function { params, rest, .. } = &value.kind else {
        panic!("expected function")
    };
    assert_eq!(params.len(), 2);
    assert_eq!(
        params[0]
            .pattern
            .bindings()
            .iter()
            .map(|(name, mutable, _)| (*name, *mutable))
            .collect::<Vec<_>>(),
        [("a", false), ("b", true)]
    );
    assert!(params[1].pattern.bindings().is_empty());
    assert!(params[1].default.is_some());
    assert_eq!(
        rest.as_ref()
            .unwrap()
            .bindings()
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        ["c", "tail"]
    );
    check(include_str!("../../../examples/parameter-patterns.rhm")).unwrap();
    check("fun f([x,], & [y,]): [x, y]").unwrap();
    check("fun f(_, _, & _): 1").unwrap();
}

#[test]
fn parameter_pattern_names_obey_duplicate_mutability_and_default_scope_rules() {
    for (source, expected) in [
        ("fun f([x, x]): x", "duplicate parameter x"),
        ("fun f([x], x): x", "duplicate parameter x"),
        ("fun f([x], & [x]): x", "duplicate parameter x"),
        ("fun f(& [x, [x]]): x", "duplicate parameter x"),
        (
            "fun f([x]):\n  def [x] = [1]\n  x",
            "duplicate definition x",
        ),
        ("fun f([x]): x := 1", "immutable binding x"),
        ("fun f(x, y = (fun (): x := 1)()): y", "immutable binding x"),
        ("fun f([x] = [x]): x", "unbound identifier x"),
        (
            "fun f([x] = [later], [later] = [1]): x",
            "unbound identifier later",
        ),
        (
            "fun f(get = fun (): tail, & [& tail]): get()",
            "unbound identifier tail",
        ),
        (
            "fun f([get] = [fun (): hidden]):\n  def hidden = 1\n  get()",
            "unbound identifier hidden",
        ),
        ("fun f(_): _", "unbound identifier _"),
        ("fun f([x] = [1], [y]): y", "required positional parameters"),
        ("fun f(& [x], y): y", "rest parameter must be last"),
        ("fun f([x]): x\nx", "unbound identifier x"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
    for source in [
        "fun f([x, ...]): x",
        "fun f(& [x, & tail, y]): x",
        "fun f([x]: [1]): x",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn parameter_patterns_preserve_mutability_and_outer_prefixes_for_defaults() {
    check("fun f([mutable x], y = (fun (): x := x + 1)()): [x, y]").unwrap();
    check("def x = 9\nfun f([x] = [fun (): x]): x()").unwrap();
    check("def later = 9\nfun f([get] = [fun (): later], [later] = [1]): get()").unwrap();
    check("def tail = 9\nfun f(get = fun (): tail, & [& tail]): get()").unwrap();
    check("fun f([x]):\n  let [x] = [x + 1]\n  x").unwrap();
    check("fun f(mutable x, & mutable tail):\n  x := 2\n  tail := []\n  x").unwrap();
}

#[test]
fn imported_member_checks_use_parameter_pattern_prefixes() {
    use std::cell::RefCell;
    let program = check("import \"data.rhm\" as data\nfun f(get = fun (): data.items, [data] = [data.items], later = data.length()): get()").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.items", "data.items"]);
}

#[test]
fn match_clauses_and_literal_patterns_have_explicit_source_located_ast() {
    let ExprKind::Match {
        target,
        clauses,
        otherwise,
    } = expression("match 1 | 1: 2 | [\"tag\", x]: x | ~else: 3").kind
    else {
        panic!("expected match")
    };
    assert!(matches!(target.kind, ExprKind::Number(_)));
    assert_eq!(clauses.len(), 2);
    assert!(matches!(clauses[0].0.kind, PatternKind::Literal(Literal::Number(ref n)) if n == "1"));
    assert_eq!(clauses[0].0.span.column, 11);
    assert_eq!(
        clauses[1]
            .0
            .bindings()
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        ["x"]
    );
    assert!(otherwise.is_some());
    check(include_str!("../../../examples/match.rhm")).unwrap();
    check("match [1]\n| [x]:\n    def x = 2\n    x").unwrap();
    check("match [1]\n| [x]:\n    let x = x + 1\n    x").unwrap();
}

#[test]
fn malformed_match_forms_and_clause_scope_leaks_are_diagnostics() {
    for (source, expected) in [
        ("match 1", "expected at least one | clause"),
        ("match missing | _: 1", "unbound identifier missing"),
        ("match [1] | [x, x]: x", "duplicate match binding x"),
        ("match [1] | [x]: x\nx", "unbound identifier x"),
        ("match [1] | [x]: x | _: x", "unbound identifier x"),
        ("match [1] | [x]: x := 2", "immutable binding x"),
        (
            "match 1 | 1: 2 | ~else: missing",
            "unbound identifier missing",
        ),
        (
            "match 1 | ~else: 2 | _: 3",
            "~else must be the last match clause",
        ),
        ("match 1:\n| _: 2", "match colon headers"),
        ("match 1 | x when #true: x", "expected :"),
        ("match 1 | 1 2", "expected :"),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn scalar_literal_patterns_work_in_definitions_lets_parameters_and_rest() {
    for source in [
        "def 1 = 1\nlet \"ok\" = \"ok\"",
        "def [-7, 1/2, 1.0, #true, #false, #void, \"文\", x] = []",
        "fun f(7 = 7): 1\nf()",
        "fun f([\"ok\", x], & [#true]): x",
        "def [1, x] = [1, 2]",
        "fun f([1]): 1",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn imported_member_checks_visit_match_targets_and_unselected_scoped_clauses() {
    use std::cell::RefCell;
    let program = check("import \"data.rhm\" as data\nmatch data.items\n| [data]: data.length()\n| []: data.other\n| ~else: data.last").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        ["data.items", "data.other", "data.last"]
    );
}

#[test]
fn match_accepts_64_pattern_clauses_and_an_optional_final_else() {
    use std::fmt::Write;
    let mut clauses = String::new();
    for n in 0..64 {
        writeln!(clauses, "| {n}: {n}").unwrap();
    }
    check(&format!("match 63\n{clauses}| ~else: 0")).unwrap();
    check("match 1 | ~else 2").unwrap();
    let error = check(&format!("match 63\n{clauses}| 64: 64")).unwrap_err();
    assert!(error.message.contains("64 pattern clauses"), "{error:?}");
}

#[test]
fn parallel_for_bindings_have_source_located_patterns_and_distinct_body_scope() {
    let expr = expression(
        "for List ([mutable x, & rest] in [[1,2]], _ in [#void]):\n  let x = x + 1\n  [x, rest]",
    );
    assert_eq!((expr.span.line, expr.span.column), (1, 1));
    let ExprKind::For {
        bindings,
        body,
        reducer,
        ..
    } = expr.kind
    else {
        panic!("expected for")
    };
    assert_eq!(reducer, ForReducer::List);
    assert_eq!(bindings.len(), 2);
    assert_eq!(bindings[0].pattern.bindings()[0].0, "x");
    assert!(bindings[0].pattern.bindings()[0].1);
    assert_eq!(bindings[0].pattern.span.column, 11);
    assert_eq!(body.len(), 2);
    check("def x = [3]\nfor List (x in [1], y in x):\n  def x = 9\n  x + y").unwrap();
    check("for (x in [1]): def y = x").unwrap();
    check("for List (mutable x in [1]): x := 9").unwrap();
}

#[test]
fn malformed_for_forms_parallel_scope_and_leaks_are_diagnostics() {
    for (source, expected) in [
        ("for: 1", "parenthesized for bindings"),
        ("for Map (x in [1]): x", "supported reducer"),
        ("for (): 1", "expected an identifier"),
        ("for (x = [1]): x", "expected in"),
        ("for (x in [1]) x", "expected :"),
        ("for (x in [1], x in [2]): x", "duplicate for binding x"),
        ("for ([x, x] in [[1,2]]): x", "duplicate for binding x"),
        ("for (x in [1], y in [x]): y", "unbound identifier x"),
        (
            "for (x in [1]): x := 2",
            "cannot assign to immutable binding x",
        ),
        ("for List (x in []): missing", "unbound identifier missing"),
        ("for (x in [1]): x\nx", "unbound identifier x"),
        (
            "for List (x in [1]): def y = x",
            "must end in an expression",
        ),
        (
            "for List (x in [1]): let y = x",
            "must end in an expression",
        ),
        (
            "for List (x in [1]): x ~into List",
            "expected a new statement",
        ),
        (
            "for (x in [1]):\n  export x",
            "export is allowed only in a module body",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn imported_member_checks_visit_parallel_sequences_before_scoped_for_bodies() {
    use std::cell::RefCell;
    let program = check("import \"data.rhm\" as data\nfor List (data in [data.items], x in data.other): data.length() + x").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.items", "data.other"]);
}

#[test]
fn for_accepts_64_parallel_bindings_and_rejects_larger_headers() {
    let bindings = (0..64)
        .map(|n| format!("x{n} in [{n}]"))
        .collect::<Vec<_>>()
        .join(", ");
    check(&format!("for List ({bindings}): x0 + x63")).unwrap();
    let error = check(&format!("for List ({bindings}, extra in []): extra")).unwrap_err();
    assert!(error.message.contains("64 parallel bindings"), "{error:?}");
}

#[test]
fn finite_range_tokens_and_arithmetic_bounds_preserve_source_locations() {
    let tokens = lex("1..3  1.0..=3.0  -0xff .. -1").unwrap();
    assert_eq!(tokens[1].kind, Kind::Op("..".into()));
    assert_eq!(tokens[1].span.column, 2);
    assert_eq!(tokens[4].kind, Kind::Op("..=".into()));
    assert_eq!(tokens[4].span.column, 10);
    let expr = expression("1 + 2..=4 * 5");
    let ExprKind::Binary { op, left, right } = expr.kind else {
        panic!("expected range")
    };
    assert_eq!(op, "..=");
    assert!(matches!(left.kind, ExprKind::Binary { op, .. } if op == "+"));
    assert!(matches!(right.kind, ExprKind::Binary { op, .. } if op == "*"));
    check("for List (i in -3 .. -1): i").unwrap();
    check("check (1..3) == (1..3) ~is #true").unwrap();
    check("(1..3).contains(2)\n(1..3).is_empty()").unwrap();
}

#[test]
fn unsupported_range_forms_and_ambiguous_chains_are_rejected() {
    for source in [
        "..3", "..", "..=3", "1 <.. 3", "1 <..= 3", "3 >=.. 1", "3 >..= 1", "1..2..3", "1..=2..3",
        "1 < 2..3", "1..2 < 3", "-3..-1", "1...3",
    ] {
        assert!(
            check(source).is_err(),
            "accepted unsupported range syntax {source}"
        );
    }
    assert!(check("(1..3).is_empty(missing)")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
}

#[test]
fn imported_range_bounds_are_checked_before_iteration_bindings_shadow_prefixes() {
    use std::cell::RefCell;
    let program =
        check("import \"data.rhm\" as data\nfor List (data in data.start..data.end): data + 1")
            .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.start", "data.end"]);
}

#[test]
fn reducer_ast_records_boolean_modes_and_single_accumulator_pattern_and_initial() {
    let expr =
        expression("for values([mutable sum, & tail] = [0, 1]) (n in 1..3): [sum + n, & tail]");
    let ExprKind::For { reducer, .. } = expr.kind else {
        panic!("expected for")
    };
    let ForReducer::Fold { pattern, initial } = reducer else {
        panic!("expected fold")
    };
    assert_eq!(pattern.span.column, 12);
    assert_eq!(pattern.bindings()[0].0, "sum");
    assert!(pattern.bindings()[0].1);
    assert!(matches!(initial.kind, ExprKind::List(_)));
    for (source, expected) in [
        ("for any (n in []): n", ForReducer::Any),
        ("for all (n in []): n", ForReducer::All),
        ("for math.sum (n in []): n", ForReducer::Sum),
        ("for math.product (n in []): n", ForReducer::Product),
    ] {
        let ExprKind::For { reducer, .. } = expression(source).kind else {
            panic!("expected for")
        };
        assert_eq!(reducer, expected);
    }
    check("def acc = [1]\nfor fold(acc = 0) (n in acc): acc + n").unwrap();
    check("for fold(x = 0) (n in [1]):\n  def x = 9\n  x").unwrap();
}

#[test]
fn malformed_reducers_and_invalid_accumulator_scopes_are_diagnostics() {
    for (source, expected) in [
        (
            "for fold(x = 0, y = 1) (n in []): x",
            "single accumulated value",
        ),
        (
            "for values(x = 0, y = 1) (n in []): x",
            "single accumulated value",
        ),
        (
            "for fold(x: 0) (n in []): x",
            "block initializers are not implemented",
        ),
        (
            "for fold(x = missing) (n in []): x",
            "unbound identifier missing",
        ),
        ("for fold(x = x) (n in []): x", "unbound identifier x"),
        ("for fold(x = 0) (n in [x]): x", "unbound identifier x"),
        ("for fold(x = 0) (x in [1]): x", "duplicate for binding x"),
        (
            "for fold([x, x] = [0, 1]) (n in []): x",
            "duplicate for binding x",
        ),
        (
            "for fold(x = 0) (n in [1]): x := n",
            "cannot assign to immutable binding x",
        ),
        (
            "for fold(x = 0) (n in [1]): x + n\nx",
            "unbound identifier x",
        ),
        (
            "for fold(x = 0) (n in []): def z = x",
            "must end in an expression",
        ),
        ("for any (n in []): def x = n", "must end in an expression"),
        ("for all (n in []): let x = n", "must end in an expression"),
        ("for any (n in []): missing", "unbound identifier missing"),
        (
            "for math.sum (n in []): let x = n",
            "must end in an expression",
        ),
        (
            "for math.product (n in []): missing",
            "unbound identifier missing",
        ),
        (
            "for math.average (n in []): n",
            "supported numeric reducers",
        ),
        ("for math (n in []): n", "expected .sum or .product"),
        (
            "for fold(x = 0) (n in []): x + missing",
            "unbound identifier missing",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
    check("for fold(mutable x = 0) (n in [1]): x := n").unwrap();
}

#[test]
fn imported_reducer_initializers_and_sequences_keep_outer_prefix_metadata() {
    use std::cell::RefCell;
    let program = check("import \"data.rhm\" as data\nfor fold([data] = [data.start]) (n in data.items): [data.length() + n]").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.start", "data.items"]);
}

#[test]
fn for_guards_record_order_source_and_block_tests_before_body_scope() {
    let expr = expression("for List (n in 0..3):\n  keep_when n > 0\n  skip_when #false\n  break_when n == 2\n  final_when:\n    n == 1\n  n");
    let ExprKind::For { guards, body, .. } = expr.kind else {
        panic!("expected for")
    };
    assert_eq!(
        guards.iter().map(|g| g.kind).collect::<Vec<_>>(),
        [
            ForGuardKind::Keep,
            ForGuardKind::Skip,
            ForGuardKind::Break,
            ForGuardKind::Final
        ]
    );
    assert_eq!((guards[0].span.line, guards[0].span.column), (2, 3));
    assert!(matches!(guards[3].condition.kind, ExprKind::Block(_)));
    assert_eq!(body.len(), 1);
    check("for fold(acc = 0) (n in 0..3):\n  keep_when acc < 3\n  acc + n").unwrap();
    check("for (n in []): break_when #true").unwrap();
    check("for (mutable n in [1]):\n  keep_when:\n    n := n + 1\n    #true\n  n").unwrap();
}

#[test]
fn malformed_or_interleaved_for_guards_and_scope_leaks_are_diagnostics() {
    for (source, expected) in [
        (
            "for List (n in []): keep_when #false",
            "must end in an expression",
        ),
        (
            "for any (n in []): final_when #true",
            "must end in an expression",
        ),
        (
            "for (n in []):\n  keep_when missing\n  n",
            "unbound identifier missing",
        ),
        (
            "for (n in []):\n  keep_when later\n  def later = #true\n  n",
            "unbound identifier later",
        ),
        (
            "for (n in []):\n  keep_when:\n    def local = #true\n    local\n  local",
            "unbound identifier local",
        ),
        (
            "for (n in []):\n  n\n  skip_when #false",
            "guard clauses must precede body statements",
        ),
        (
            "for (n in []):\n  let x = n\n  final_when #true\n  x",
            "guard clauses must precede body statements",
        ),
        (
            "for (n in []):\n  each x in [1]\n  x",
            "each and keep_let clauses are not implemented",
        ),
        (
            "for (n in []):\n  keep_let x = n\n  x",
            "each and keep_let clauses are not implemented",
        ),
        (
            "for (n in []):\n  keep_when:\n    n := 1\n    #true\n  n",
            "cannot assign to immutable binding n",
        ),
        (
            "for (n in []):\n  keep_when #false\n  skip_when missing\n  n",
            "unbound identifier missing",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
}

#[test]
fn imported_member_checks_visit_skipped_guard_tests_with_outer_body_prefixes() {
    use std::cell::RefCell;
    let program = check("import \"data.rhm\" as data\nfor List (n in []):\n  keep_when #false\n  skip_when data.enabled\n  def data = n\n  data").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["data.enabled"]);
}

#[test]
fn for_accepts_64_prefix_guards_and_rejects_larger_prefixes() {
    let prefix = "  keep_when #true\n".repeat(64);
    check(&format!("for List (n in []):\n{prefix}  n")).unwrap();
    let error = check(&format!(
        "for List (n in []):\n{prefix}  skip_when #false\n  n"
    ))
    .unwrap_err();
    assert!(error.message.contains("64 guard clauses"), "{error:?}");
}

#[test]
fn character_literals_decode_one_scalar_and_preserve_the_complete_source_span() {
    for (source, expected) in [
        (r#"Char"a""#, 'a'),
        (r#"Char "😀""#, '😀'),
        (r#"Char"\0""#, '\0'),
        (r#"Char"\n""#, '\n'),
        (r#"Char"\"""#, '"'),
        (r#"Char"\\""#, '\\'),
        (r#"Char"\u0301""#, '\u{301}'),
        (r#"Char"\U0010FFFF""#, '\u{10ffff}'),
    ] {
        let expr = expression(source);
        assert!(matches!(expr.kind, ExprKind::Char(value) if value == expected));
        assert_eq!(expr.span.start, 0);
        assert_eq!(expr.span.end, source.len());
        assert_eq!(expr.span.column, 1);
    }
    assert!(check("Char\"a\".to_int()").is_ok());
}

#[test]
fn character_patterns_work_in_definitions_parameters_matches_and_loops() {
    let program = check("def Char\"😀\" = Char\"😀\"\nlet [Char\"a\", x] = [Char\"a\", 1]\nfun f(Char\"a\", x = Char\"b\"): x\nmatch x | Char\"a\": 1 | _: 2\nfor (Char\"a\" in []): 1").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!()
    };
    assert!(matches!(
        pattern.kind,
        PatternKind::Literal(Literal::Char('😀'))
    ));
    assert_eq!(pattern.span.column, 5);
    assert_eq!(pattern.span.end, "def Char\"😀\"".len());
}

#[test]
fn character_literal_errors_reject_empty_multiple_and_nonliteral_strings() {
    for source in [
        "Char",
        "Char(\"a\")",
        "Char 1",
        "Char\"\"",
        "Char\"ab\"",
        "Char\"é\"",
        "def Char\"ab\" = 1",
        "fun f(Char\"\"): 1",
        "match 1 | Char\"ab\": 1",
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains("Char"), "{source}: {error:?}");
        assert!(
            error.message.contains("Unicode scalar"),
            "{source}: {error:?}"
        );
    }
    let error = check("Char\"ab\"").unwrap_err();
    assert_eq!(error.span.column, 5);
    assert!(check(r#"Char"\uD800""#)
        .unwrap_err()
        .message
        .contains("invalid Unicode scalar"));
}

#[test]
fn list_callbacks_resolve_predicates_and_all_argument_expressions() {
    check("[1].find(fun (x): x > 0)\n[1].find_index(fun (x): x == 1)\n[].for_each(println)")
        .unwrap();
    for method in ["find", "find_index", "for_each"] {
        let error = check(&format!("[].{method}(missing)")).unwrap_err();
        assert!(
            error.message.contains("unbound identifier missing"),
            "{error:?}"
        );
    }
}

#[test]
fn call_splices_allow_all_positions_and_record_each_ampersand_site() {
    let ExprKind::Call { args, .. } = expression("List(& [1], 2, & [], & 3..5, 6,)").kind else {
        panic!("expected call")
    };
    assert_eq!(
        args.iter().map(|a| a.splice).collect::<Vec<_>>(),
        [true, false, true, true, false]
    );
    assert_eq!(
        args.iter()
            .filter(|a| a.splice)
            .map(|a| a.span.column)
            .collect::<Vec<_>>(),
        [6, 16, 22]
    );
    check("List(& [], 1, & [])\n[1, 2].sublist(& [0], & [], 2)").unwrap();
    for source in ["List(& [], &)", "List(& [], &, 1)", "List(& & [])"] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("expected an expression"));
    }
    assert!(check("List(& [], 1, & missing)")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
}

#[test]
fn multiple_call_splices_visit_every_imported_operand_in_order() {
    use std::cell::RefCell;
    let program =
        check("import \"data.rhm\" as data\nList(& data.first, data.middle, & data.last)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        ["data.first", "data.middle", "data.last"]
    );
}

#[test]
fn native_namespace_functions_resolve_calls_values_and_arguments_without_namespace_values() {
    check("def sum = math.sum\ndef c = Char.from_int\nmath.product(1, 2)\nc(65)\n[1].map(sum)")
        .unwrap();
    for (source, expected) in [
        ("def m = math", "unbound identifier math"),
        (
            "math.cis(1)",
            "native namespace function math.cis is not implemented",
        ),
        (
            "Char.unknown(65)",
            "native namespace function Char.unknown is not implemented",
        ),
        ("math.sum(missing)", "unbound identifier missing"),
        ("def math = 9\nmath.sum(1)", "method sum is not implemented"),
        ("fun f(math): math.sum(1)", "method sum is not implemented"),
    ] {
        assert!(
            check(source).unwrap_err().message.contains(expected),
            "{source}"
        );
    }
}

#[test]
fn imported_native_prefix_names_keep_export_checks_and_shadowing() {
    use std::cell::RefCell;
    let program = check(
        "import \"user.rhm\" as math\nimport \"char.rhm\" as Char\nmath.sum(1)\nChar.from_int(65)",
    )
    .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.sum", "Char.from_int"]);
}

#[test]
fn numeric_reducers_reject_shadowed_native_prefixes_before_binding_iteration_names() {
    check("for math.sum (math in [1]): math").unwrap();
    for source in [
        "def math = 9\nfor math.sum (n in []): n",
        "fun f(math): for math.product (n in []): n",
        "import \"custom.rhm\" as math\nfor math.sum (n in []): n",
    ] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("unshadowed built-in math prefix"));
    }
}

#[test]
fn function_iteration_namespace_members_and_receiver_calls_resolve_arguments() {
    check("def mapper = Function.map\ndef visit = Function.for_each\nmapper(math.sum, [1], [2])\nmath.sum.map([1], [2])").unwrap();
    for (source, expected) in [
        (
            "Function.map(math.sum, missing)",
            "unbound identifier missing",
        ),
        (
            "Function.unknown()",
            "native namespace function Function.unknown",
        ),
        ("def f = Function", "unbound identifier Function"),
    ] {
        assert!(check(source).unwrap_err().message.contains(expected));
    }
}

#[test]
fn imported_function_prefix_keeps_its_own_iteration_exports() {
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as Function\nFunction.map(9, [])\nFunction.for_each(9, [])")
            .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["Function.map", "Function.for_each"]);
}

#[test]
fn list_sort_resolves_callbacks_splices_and_imported_prefixes() {
    for source in [
        "[3, 1, 2].sort()",
        "List.sort([3, 1, 2])",
        "fun less(a, b): a < b\n[3, 1, 2].sort(less)",
        "[3, 1, 2].sort(& [])",
        "import \"other.rhm\" as List\nList.sort([1])",
    ] {
        assert!(check(source).is_ok(), "{source}");
    }
    assert!(check("[1].sort(missing)")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
}

#[test]
fn while_lowers_to_an_endless_void_loop_with_an_initial_source_located_break_guard() {
    let expr = expression("while 0:\n  keep_when #true\n  skip_when #false\n  break_when #false\n  final_when #true\n  9");
    let ExprKind::For {
        bindings,
        guards,
        body,
        reducer,
    } = expr.kind
    else {
        panic!()
    };
    assert!(bindings.is_empty());
    assert_eq!(reducer, ForReducer::Void);
    assert_eq!(guards.len(), 5);
    assert_eq!(guards[0].kind, ForGuardKind::Break);
    assert_eq!((guards[0].span.line, guards[0].span.column), (1, 7));
    assert!(
        matches!(&guards[0].condition.kind, ExprKind::Unary { op, value } if op == "!" && matches!(&value.kind, ExprKind::Number(n) if n == "0"))
    );
    assert_eq!(guards[1].kind, ForGuardKind::Keep);
    assert_eq!(guards[2].kind, ForGuardKind::Skip);
    assert_eq!(guards[3].kind, ForGuardKind::Break);
    assert_eq!(guards[4].kind, ForGuardKind::Final);
    assert_eq!(body.len(), 1);
    check("def mutable i = 0\nwhile (block: i < 3): i := i + 1").unwrap();
}

#[test]
fn while_rejects_malformed_clauses_scope_leaks_and_excessive_nesting() {
    for (source, expected) in [
        ("while #true", "expected : before a while body"),
        ("while #true:\n", "expected an indented while body"),
        (
            "while #true:\n  1\n  break_when #true",
            "while guard clauses must precede body",
        ),
        (
            "while #false:\n  each x in [1]\n  x",
            "each and keep_let clauses are not implemented",
        ),
        ("while missing: 1", "unbound identifier missing"),
        ("while hidden: def hidden = 1", "unbound identifier hidden"),
        (
            "while #false: def hidden = 1\nhidden",
            "unbound identifier hidden",
        ),
        (
            "while #false: let hidden = 1",
            "a local body cannot end with let",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error:?}");
    }
    for source in [
        format!("{}0", "while #false: ".repeat(200)),
        format!(
            "{}{}0{}",
            "(".repeat(50),
            "while #false: for (x in []): ".repeat(200),
            ")".repeat(50)
        ),
    ] {
        assert!(check(&source).unwrap_err().message.contains("nesting"));
    }
    let guards = "  keep_when #true\n".repeat(64);
    check(&format!("while #false:\n{guards}  1")).unwrap();
    let error = check(&format!("while #false:\n{guards}  final_when #false\n  1")).unwrap_err();
    assert!(error.message.contains("64 guard clauses"));
}

#[test]
fn while_imported_member_checks_visit_the_condition_guards_and_body_even_when_unreachable() {
    use std::cell::RefCell;
    let program = check("import \"other.rhm\" as m\nwhile m.test():\n  keep_when m.keep\n  skip_when m.skip\n  break_when m.stop\n  final_when m.last\n  m.body()").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        ["m.test", "m.keep", "m.skip", "m.stop", "m.last", "m.body"]
    );
}

#[test]
fn unary_numeric_members_resolve_values_callbacks_and_shadowed_imports() {
    for name in [
        "abs", "floor", "ceiling", "round", "truncate", "exact", "inexact",
    ] {
        check(&format!(
            "def f = math.{name}\nf(-5/2)\n[1/2].map(f)\nmath.{name}(& [1/2])"
        ))
        .unwrap();
        assert!(check(&format!("math.{name}(missing)"))
            .unwrap_err()
            .message
            .contains("unbound identifier missing"));
        assert!(check(&format!("fun f(math): math.{name}(1)"))
            .unwrap_err()
            .message
            .contains("is not implemented"));
    }
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as math\nmath.floor(1)\nmath.round(1)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.floor", "math.round"]);
}

#[test]
fn composition_is_left_associative_and_requires_explicit_mixed_operator_grouping() {
    let ExprKind::Binary { op, left, right } =
        expression("to_string compose math.abs compose math.round").kind
    else {
        panic!()
    };
    assert_eq!(op, "compose");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "compose"));
    assert!(matches!(right.kind, ExprKind::Member { .. }));
    for source in [
        "((to_string compose math.abs)) || #false",
        "fun f(x):\n  x\n(f compose math.abs) || #false",
        "(#false || to_string) compose math.abs",
        "to_string compose (math.abs || math.round)",
        "to_string compose !math.abs",
        "to_string compose - math.abs",
        "(!to_string) compose math.abs",
        "to_string compose (!math.abs) compose math.round",
        "(to_string compose math.abs)(-3)",
    ] {
        check(source).unwrap();
    }
    for source in [
        "to_string compose math.abs || #false",
        "#false || to_string compose math.abs",
        "to_string compose math.abs + 1",
        "(to_string) compose (math.abs) + 1",
        "(to_string) + math.abs compose math.round",
        "- to_string compose math.abs",
        "! to_string compose math.abs",
        "to_string compose !math.abs compose math.round",
        "to_string compose - math.abs compose math.round",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("explicit parentheses"),
            "{source}: {error:?}"
        );
    }
}

#[test]
fn composition_resolves_both_operands_and_checks_imports_in_source_order() {
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as m\ndef f = m.post compose m.pre\nf(1)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["m.post", "m.pre"]);
    assert!(check("to_string compose missing")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
    for source in [
        format!("{}1{}", "(".repeat(200), ")".repeat(200)),
        format!(
            "{}to_string{}",
            "(to_string compose ".repeat(200),
            ")".repeat(200)
        ),
    ] {
        assert!(check(&source).unwrap_err().message.contains("nesting"));
    }
}

#[test]
fn numeric_extrema_resolve_first_class_calls_and_preserve_namespace_shadowing() {
    for name in ["min", "max"] {
        check(&format!(
            "def f = math.{name}\nf(1, 2)\n[1].map(f)\nmath.{name}(& [1, 2])"
        ))
        .unwrap();
        assert!(check(&format!("math.{name}(missing)"))
            .unwrap_err()
            .message
            .contains("unbound identifier missing"));
        assert!(check(&format!("fun f(math): math.{name}(1)"))
            .unwrap_err()
            .message
            .contains("is not implemented"));
    }
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as math\nmath.min(1)\nmath.max(1)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.min", "math.max"]);
}

#[test]
fn special_real_literals_keep_numeric_ast_patterns_and_exact_source_spans() {
    let tokens = lex("#inf #neginf #nan").unwrap();
    for (token, literal, start, end) in [
        (&tokens[0], "#inf", 0, 4),
        (&tokens[1], "#neginf", 5, 12),
        (&tokens[2], "#nan", 13, 17),
    ] {
        assert_eq!(token.kind, Kind::Number(literal.into()));
        assert_eq!((token.span.start, token.span.end), (start, end));
        assert_eq!((token.span.line, token.span.column), (1, start + 1));
        assert!(matches!(expression(literal).kind, ExprKind::Number(ref n) if n == literal));
    }
    assert!(matches!(expression("-#inf").kind, ExprKind::Unary { .. }));
    check("def [#inf, #neginf, #nan] = [#inf, #neginf, #nan]\nfun f(#nan): #inf\nmatch #neginf | #inf: 1 | #neginf: 2 | #nan: 3").unwrap();
    check("[#inf,#neginf,#nan]\nmath.min(#inf, #neginf)\n#nan / 2\n#inf/* comment */+1").unwrap();
    let tokens = lex("// heading\r\n  #nan").unwrap();
    let token = tokens
        .iter()
        .find(|t| matches!(t.kind, Kind::Number(_)))
        .unwrap();
    assert_eq!((token.span.line, token.span.column), (2, 3));
}

#[test]
fn special_real_literal_suffixes_and_unknown_hash_forms_are_diagnostics() {
    for literal in ["#inf", "#neginf", "#nan"] {
        for suffix in ["0", "_", "x", "文"] {
            let error = lex(&format!("  {literal}{suffix}")).unwrap_err();
            assert_eq!(error.message, "invalid literal suffix");
            assert_eq!((error.span.line, error.span.column), (1, 3));
        }
    }
    for source in [
        "#in",
        "#NaN",
        "#Inf",
        "#negativeinf",
        "#i_nf",
        "#n_an",
        "2#inf",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn unbounded_ranges_have_a_source_located_ast_and_stop_at_expression_boundaries() {
    let expr = expression("1 + 2 ..");
    assert_eq!((expr.span.start, expr.span.end), (0, 8));
    let ExprKind::RangeFrom { start } = expr.kind else {
        panic!()
    };
    assert!(matches!(start.kind, ExprKind::Binary { ref op, .. } if op == "+"));
    for source in [
        "def r = 1..\nr",
        "[1.., 2..]",
        "List(1 .., 2 ..)",
        "check 1 .. ~is Range.from(1)",
        "if #true | 1 .. | 2 ..",
        "for List (n in 1 ..):\n  break_when n == 3\n  n",
        "(1 ..).contains(2)",
        "(1 ..) == (1 ..)",
        "1 .. // comment\n2",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn unbounded_ranges_resolve_start_expressions_native_constructor_values_and_import_shadowing() {
    assert!(check("missing ..")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
    check("def f = Range.from\nf(1)\n[1].map(f)\nRange.from(& [1])").unwrap();
    assert!(check("fun f(Range): Range.from(1)")
        .unwrap_err()
        .message
        .contains("is not implemented"));
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as Range\nRange.from(1)\nRange.start ..").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["Range.from", "Range.start"]);
}

#[test]
fn unbounded_ranges_keep_unsupported_forms_and_nesting_as_diagnostics() {
    for source in [
        "..",
        "..3",
        "1..=",
        "1..2..",
        "1 .. ..",
        "Range.full()",
        "(1 ..) + 2 .. 3 ..",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("{}0 ..{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn range_inspection_resolves_chains_and_checks_receivers_and_arguments() {
    check("fun inspect(r): [r.start(), r.end(), r.includes_start(), r.includes_end()]\n(1 ..= 3).canonicalize().end()\n(1 ..).canonicalize().start()").unwrap();
    for source in [
        "missing.start()",
        "missing.end()",
        "missing.includes_start()",
        "missing.includes_end()",
        "missing.canonicalize()",
        "(1 ..).canonicalize(missing)",
    ] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unbound identifier missing"),
            "{source}"
        );
    }
    assert!(check("Range.start() ").is_err());
}

#[test]
fn list_membership_methods_check_receivers_targets_and_comparator_expressions() {
    check(
        "[1,2].contains(2)\n[1,2].index(2, fun (a,b): a == b)\n[1,2].remove(2)\n[1,2].index(& [2])",
    )
    .unwrap();
    for source in [
        "missing.index(1)",
        "missing.remove(1)",
        "[].index(missing)",
        "[].contains(1, missing)",
        "[].remove(missing)",
    ] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unbound identifier missing"),
            "{source}"
        );
    }
    for source in ["List.index([], 1)", "List.remove([], 1)"] {
        assert!(check(source).is_ok(), "{source}");
    }
}

#[test]
fn string_constructors_resolve_qualified_values_arguments_and_import_shadowing() {
    check("def make = String.make\ndef from_chars = String.from_list\nmake(2, Char\"a\")\nfrom_chars([Char\"a\"])\nFunction.map(String.make, [], [])\nfun forward(String): String([])").unwrap();
    for source in [
        "String.make(missing, Char\"a\")",
        "String.make(2, missing)",
        "String.from_list(missing)",
    ] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unbound identifier missing"),
            "{source}"
        );
    }
    assert!(check("String.unknown()").is_err());
    assert!(check("String").is_err());
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as String\nString.make(1, Char\"a\")\nString.from_list([])")
            .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.make", "String.from_list"]);
}

#[test]
fn membership_operators_preserve_ast_spans_bang_tokens_and_boolean_precedence() {
    let tokens = lex("2 !in [3]").unwrap();
    assert_eq!(tokens[1].kind, Kind::Op("!".into()));
    assert_eq!(tokens[2].kind, Kind::Ident("in".into()));
    for source in ["2 in [2]", "2 !in [3]", "2 ! in [3]"] {
        let expr = expression(source);
        assert_eq!((expr.span.start, expr.span.end), (0, source.len()));
        let ExprKind::Binary { op, left, right } = expr.kind else {
            panic!()
        };
        assert_eq!(op, if source.contains('!') { "!in" } else { "in" });
        assert!(matches!(left.kind, ExprKind::Number(_)));
        assert!(matches!(right.kind, ExprKind::List(_)));
    }
    let expr = expression("1 + 1 in [2] && 3 !in [2]");
    let ExprKind::Binary { op, left, right } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "&&");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "in"));
    assert!(matches!(right.kind, ExprKind::Binary { ref op, .. } if op == "!in"));
    check("for List (x in [1,2]): x in [2]\nfor List (x in [1]): x !in (2 ..)").unwrap();
}

#[test]
fn membership_operators_resolve_operands_and_keep_bounded_reader_diagnostics() {
    for source in ["missing in []", "0 !in missing", "0 ! in missing"] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unbound identifier missing"),
            "{source}"
        );
    }
    for source in [
        "1 in",
        "1 !in",
        "in [1]",
        "1 ! [1]",
        "1 in [] in []",
        "1 in [] !in []",
        "1 !in [] in []",
        "1 in [] == #true",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    check("(1 in [1]) in [#true]\n1 in (0 .. 2)\n(1 .. 2) in [1 .. 2]\n(1 !in []) == #true")
        .unwrap();
    let source = format!("{}1 in [1]{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn range_enumeration_binds_before_membership_and_equality_after_arithmetic() {
    let expr = expression("1 + 1 in 0 .. 3 * 2");
    let ExprKind::Binary { op, left, right } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "in");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "+"));
    assert_eq!((right.span.start, right.span.end), (9, 19));
    let ExprKind::Binary { op, right, .. } = right.kind else {
        panic!()
    };
    assert_eq!(op, "..");
    assert!(matches!(right.kind, ExprKind::Binary { ref op, .. } if op == "*"));
    for source in [
        "1..2 == 1..2",
        "1..=2 != 1..3",
        "1 .. 2 in [1 .. 2]",
        "2 !in 0 .. 2",
        "1 .. == 1 ..",
        "2 in 1 ..",
        "1 .. in [1 ..]",
        "1 .. !in [1 ..]",
        "1 .. == 1 .. && #true",
        "0 in 0 .. || #false",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn postfix_unbounded_ranges_end_at_weaker_operators_and_preserve_their_own_span() {
    let expr = expression("1 .. == 1 ..");
    let ExprKind::Binary { op, left, right } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "==");
    assert!(matches!(left.kind, ExprKind::RangeFrom { .. }));
    assert!(matches!(right.kind, ExprKind::RangeFrom { .. }));
    assert_eq!((left.span.start, left.span.end), (0, 4));
    assert_eq!((right.span.start, right.span.end), (8, 12));
    for source in [
        "1 .. +& \"suffix\"",
        "1 .. || #false",
        "1 .. && 2",
        "check 1 .. == 1 .. ~is #true",
        "for List (x in 0 .. 3): x in 1 ..",
        "[1 .. == 1 .., 1 in 0 ..]",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn range_precedence_preserves_unrelated_operator_and_chain_diagnostics() {
    for source in [
        "1 < 2 .. 3",
        "1 .. 2 < 3",
        "1 <= 2 ..= 3",
        "1 ..= 2 >= 3",
        "1 .. < 3",
        "1 > 2 ..",
        "1 .. 2 .. 3",
        "1 .. 2 ..",
        "1 .. == 1 .. == 1 ..",
        "1 in 0 .. 3 !in []",
        "1 .. compose List",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    check("(1 .. 2) < 3\n1 < (2 .. 3)\n(1 ..) compose List").unwrap();
    let source = format!("{}1 in 0 ..{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn string_composition_resolves_native_values_methods_splices_and_shadowed_imports() {
    check("def join = String.join\ndef replace = String.replace\njoin([\"a\", \"b\"])\nreplace(\"aaa\", \"a\", \"b\")\n\"aaa\".replace(& [\"a\"], \"b\")\nFunction.map(join, [], [])\nfun forward(String): String([])").unwrap();
    for source in [
        "String.join(missing)",
        "String.replace(\"a\", missing, \"b\")",
        "\"a\".replace(\"a\", missing)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    use std::cell::RefCell;
    let program = check(
        "import \"user.rhm\" as String\nString.join([])\nString.replace(\"a\", \"b\", \"c\")",
    )
    .unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.join", "String.replace"]);
}

#[test]
fn quoted_symbols_and_keywords_are_literal_values_with_complete_source_spans() {
    let sym = expression("#'λ");
    assert!(matches!(sym.kind, ExprKind::Symbol(ref name) if name == "λ"));
    assert_eq!((sym.span.start, sym.span.end, sym.span.column), (0, 4, 1));
    let keyword = expression("#'~is");
    assert!(matches!(keyword.kind, ExprKind::Keyword(ref name) if name == "is"));
    assert_eq!((keyword.span.start, keyword.span.end), (0, 5));
    for source in [
        "#'missing",
        "#'if",
        "#'Char",
        "#' hello",
        "#'~keyword",
        "check (#'~is) ~is (#'~is)",
        "def #'ok = #'ok",
        "fun f(#'ok, [#'~key, x]): x",
        "match #'ok\n| #'~ok: 0\n| #'ok: 1",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn malformed_symbol_quotation_and_unsupported_keyword_calls_remain_diagnostics() {
    for source in [
        "#'",
        "#'1",
        "#'\"hello\"",
        "#'+",
        "#'[]",
        "#'#true",
        "#'#'x",
        "#'\nx",
        "~key",
        "fun f(~key: x): x",
        "Symbol.missing(\"x\")",
        "Keyword.from_symbol(missing)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    assert!(check("#'+")
        .unwrap_err()
        .message
        .contains("expected an identifier or keyword"));
}

#[test]
fn symbol_keyword_conversions_resolve_native_values_and_respect_module_prefix_shadowing() {
    check("def symbol = Symbol.from_string\ndef keyword = Keyword.from_string\ndef from_symbol = Keyword.from_symbol\n[\"a\"].map(symbol)\nfrom_symbol(#'a)\nkeyword(& [\"a\"])\nfun use(Symbol): Symbol([])").unwrap();
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as Symbol\nimport \"user.rhm\" as Keyword\nSymbol.from_string(\"a\")\nKeyword.from_string(\"a\")\nKeyword.from_symbol(#'a)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        [
            "Symbol.from_string",
            "Keyword.from_string",
            "Keyword.from_symbol"
        ]
    );
}

#[test]
fn primitive_type_tests_parse_annotation_names_instead_of_expression_lookups() {
    for annotation in PRIMITIVE_ANNOTATIONS {
        let expr = expression(&format!("1 is_a {annotation}"));
        let ExprKind::TypeTest {
            value,
            annotation: parsed,
            annotation_span,
            inverted,
        } = expr.kind
        else {
            panic!()
        };
        assert_eq!(parsed, *annotation);
        assert!(!inverted);
        assert!(matches!(value.kind, ExprKind::Number(ref n) if n == "1"));
        assert_eq!(annotation_span.start, 7);
        assert_eq!(expr.span.end, 7 + annotation.len());
        check(&format!("1 !is_a ({annotation})")).unwrap();
    }
    assert!(matches!(
        expression("1 ! is_a Int").kind,
        ExprKind::TypeTest { inverted: true, .. }
    ));
    for source in [
        "1 is_a",
        "1 is_a Unknown",
        "1 is_a List.of(Missing)",
        "1 is_a Int()",
        "1 is_a (Int || Missing)",
        "1 is_a !Missing",
        "1 is_a (Int, String)",
        "1 :~ Int",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!("1 is_a {}Int{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&nested).unwrap_err().message.contains("nesting"));
}

#[test]
fn type_test_precedence_preserves_public_macro_chaining_and_grouping_requirements() {
    for source in [
        "1 + 2 is_a Int",
        "!1 is_a Boolean",
        "1 is_a Int == #true",
        "1 is_a Int is_a Boolean",
        "1 is_a Int && #true",
        "1 !is_a String || #false",
        "1 .. is_a Range",
        "1 .. 3 is_a Range",
        "(1 == 2) is_a Boolean",
        "1 is_a Int + 1",
        "1 is_a Int compose to_string",
        "(1 is_a Int) in [#true]",
    ] {
        check(source).unwrap();
    }
    for source in [
        "1 == 2 is_a Boolean",
        "1 < 2 is_a Boolean",
        "1 in [] is_a Boolean",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let ExprKind::Binary { op, left, .. } = expression("1 is_a Int == #true").kind else {
        panic!()
    };
    assert_eq!(op, "==");
    assert!(matches!(left.kind, ExprKind::TypeTest { .. }));
    let ExprKind::TypeTest { value, .. } = expression("1 .. is_a Range").kind else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::RangeFrom { .. }));
}

#[test]
fn type_tests_reject_shadowed_annotations_and_visit_imported_value_members() {
    for source in [
        "def String = 3\n\"x\" is_a String",
        "fun f(Int): 1 is_a Int",
        "import \"user.rhm\" as List\n[] is_a List",
        "1 is_a Int\ndef Int = 2",
    ] {
        assert!(
            check(source).unwrap_err().message.contains("shadowed"),
            "{source}"
        );
    }
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as m\nm.value is_a Int\nm.test() !is_a String").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["m.value", "m.test"]);
}

#[test]
fn checked_expressions_parse_primitive_annotations_and_bound_their_syntax() {
    for annotation in PRIMITIVE_ANNOTATIONS {
        let expr = expression(&format!("1 :: ({annotation})"));
        let ExprKind::Checked {
            value,
            annotation: parsed,
            annotation_span,
        } = expr.kind
        else {
            panic!()
        };
        assert_eq!(parsed, *annotation);
        assert!(matches!(value.kind, ExprKind::Number(ref n) if n == "1"));
        assert_eq!(annotation_span.start, 5);
        assert_eq!(expr.span.end, 7 + annotation.len());
    }
    for source in [
        "1 ::",
        "1 :: Unknown",
        "1 :: List.of(Missing)",
        "1 :: Int()",
        "1 :: (Int || Missing)",
        "1 :: Int || Missing",
        "1 :: Int && #true",
        "1 :: (Int).length()",
        "1 :~ Int",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!("1 :: {}Int{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&nested).unwrap_err().message.contains("nesting"));
}

#[test]
fn checked_expression_precedence_matches_weak_annotation_macro_and_chaining() {
    for source in [
        "1 + 2 :: Int",
        "1 == 2 :: Boolean",
        "1 :: Int + 2",
        "1 :: Int :: Real",
        "1 :: Int == 1",
        "1 .. :: Range",
        "1 :: Int is_a Int",
        "1 is_a Int :: Boolean",
        "!1 :: Boolean",
        "to_string compose to_string :: Function",
        "to_string :: Function compose to_string",
        "(1 :: Int) && #true",
        "(1 :: Int) in [1]",
    ] {
        check(source).unwrap();
    }
    let ExprKind::Checked { value, .. } = expression("1 == 2 :: Boolean").kind else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::Binary { ref op, .. } if op == "=="));
    let ExprKind::Binary { left, op, .. } = expression("1 :: Int + 2").kind else {
        panic!()
    };
    assert_eq!(op, "+");
    assert!(matches!(left.kind, ExprKind::Checked { .. }));
    let ExprKind::Checked { value, .. } =
        expression("to_string compose to_string :: Function").kind
    else {
        panic!()
    };
    assert!(matches!(value.kind, ExprKind::Binary { ref op, .. } if op == "compose"));
}

#[test]
fn checked_expressions_respect_annotation_shadowing_and_import_member_checks() {
    for source in [
        "def Int = 1\n2 :: Int",
        "fun f(String): 1 :: String",
        "import \"user.rhm\" as List\n[] :: List",
        "1 :: Int\ndef Int = 2",
    ] {
        assert!(
            check(source).unwrap_err().message.contains("shadowed"),
            "{source}"
        );
    }
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as m\nm.value :: Int\nm.make() :: Function").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["m.value", "m.make"]);
}

#[test]
fn string_segmentation_resolves_native_values_methods_and_shadowed_module_members() {
    check("def split = String.split\ndef trim = String.trim\n\"a b\".split()\n\"aaa\".trim(\"a\")\nsplit(& [\"x y\"])\n[\"x\"].map(trim)\nfun use(String): String([])").unwrap();
    for source in ["String.split(missing)", "String.trim(\"x\", missing)"] {
        assert!(check(source).is_err(), "{source}");
    }
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as String\nString.split(\"x\")\nString.trim(\"x\")").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.split", "String.trim"]);
}

#[test]
fn rational_components_resolve_first_class_native_values_and_shadowed_math_members() {
    check("def numerator = math.numerator\ndef denominator = math.denominator\nnumerator(1/3)\ndenominator(& [0.1])\n[].map(numerator)\nfun shadow(math): math(1/3)").unwrap();
    assert!(check("math.numerator(missing)").is_err());
    check("math.denominator(1, ~option: #true)").unwrap();
    use std::cell::RefCell;
    let program =
        check("import \"user.rhm\" as math\nmath.numerator(1/3)\nmath.denominator(1/3)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.numerator", "math.denominator"]);
}

#[test]
fn string_escapes_decode_named_controls_octal_hex_and_short_unicode_for_strings_and_chars() {
    for (source, expected) in [
        (r#""\a\b\e\f\v\'""#, "\x07\x08\x1b\x0c\x0b'"),
        (r#""\0\01\012\123\377""#, "\0\x01\nSÿ"),
        (r#""\08\1234\0000""#, "\u{0}8S4\u{0}0"),
        (r#""\x1Z\x41f\x001\xff""#, "\x01ZAf\u{0}1ÿ"),
        (r#""\u3bbZ\u41f\u0010a""#, "λZП\x10a"),
        (r#""\U1f600Z\U000000411""#, "😀ZA1"),
        (r#""\xCE\xBB""#, "Î»"),
    ] {
        let expr = expression(source);
        assert!(
            matches!(expr.kind, ExprKind::String(ref value) if value == expected),
            "{source}: {expr:?}"
        );
        assert_eq!(expr.span.end, source.len());
    }
    for (source, expected) in [
        (r#"Char"\a""#, '\x07'),
        (r#"Char"\'""#, '\''),
        (r#"Char"\12""#, '\n'),
        (r#"Char"\377""#, 'ÿ'),
        (r#"Char"\xff""#, 'ÿ'),
        (r#"Char"\u3bb""#, 'λ'),
        (r#"Char"\U1f600""#, '😀'),
    ] {
        let expr = expression(source);
        assert!(
            matches!(expr.kind, ExprKind::Char(value) if value == expected),
            "{source}: {expr:?}"
        );
        assert_eq!(expr.span.end, source.len());
    }
}

#[test]
fn unicode_escapes_pair_utf16_surrogates_and_accept_scalar_boundaries() {
    for (source, expected) in [
        (r#"Char"\uD800\uDC00""#, '\u{10000}'),
        (r#"Char"\uDBFF\uDFFF""#, '\u{10ffff}'),
        (r#"Char"\uD83D\uDE00""#, '😀'),
        (r#"Char"\U0010FFFF""#, '\u{10ffff}'),
        (r#"Char"\uD7FF""#, '\u{d7ff}'),
        (r#"Char"\uE000""#, '\u{e000}'),
        (r#"Char"\uffff""#, '\u{ffff}'),
    ] {
        let expr = expression(source);
        assert!(
            matches!(expr.kind, ExprKind::Char(value) if value == expected),
            "{source}: {expr:?}"
        );
    }
    let expr = expression(r#""\uD83D\uDE000""#);
    assert!(matches!(expr.kind, ExprKind::String(ref value) if value == "😀0"));
}

#[test]
fn invalid_string_escapes_remain_source_located_diagnostics_without_consuming_following_code() {
    for source in [
        r#""\x""#,
        r#""\u""#,
        r#""\U""#,
        r#""\8""#,
        r#""\q""#,
        r#""\400""#,
        r#""\777""#,
        r#""\uD800""#,
        r#""\uDC00""#,
        r#""\uD800\u41""#,
        r#""\uD800\Udc00""#,
        r#""\UD800\uDC00""#,
        r#""\U110000""#,
        r#""\UFFFFFFFF""#,
        "\"trailing\\",
        "\"raw\nnewline\"",
    ] {
        let source = format!("def value = {source}");
        let error = check(&source).unwrap_err();
        assert_eq!(error.span.line, 1, "{source}");
        assert_eq!(error.span.column, 13, "{source}: {error:?}");
    }
    for source in [r#"Char"\08""#, r#"Char"\xCE\xBB""#, r#"Char"\u41g""#] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("one Unicode scalar"),
            "{source}"
        );
    }
}

#[test]
fn string_escape_source_spans_count_spelling_and_keep_layout_on_physical_lines() {
    let source = "\"λ\\n\\x41\\u3bb\"\r\nmissing";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].kind, Kind::String("λ\nAλ".into()));
    let end = source.find('\r').unwrap();
    assert_eq!(tokens[0].span.end, end);
    let missing = tokens
        .iter()
        .find(|t| t.kind == Kind::Ident("missing".into()))
        .unwrap();
    assert_eq!(
        (missing.span.line, missing.span.column, missing.span.start),
        (2, 1, end + 2)
    );
    let source = "\"λ\\n\\x41\\u3bb\" missing";
    let tokens = lex(source).unwrap();
    let missing = tokens
        .iter()
        .find(|t| t.kind == Kind::Ident("missing".into()))
        .unwrap();
    assert_eq!(missing.span.line, 1);
    assert_eq!(
        missing.span.column,
        source[..missing.span.start].chars().count() + 1
    );
}

#[test]
fn rational_divisors_resolve_variadic_native_functions_and_preserve_shadowing() {
    check("def divisor = math.gcd\ndef multiple = math.lcm\ndivisor()\nmultiple(& [1/2, 1/3], 2)\n[].map(divisor)\nfun shadow(math): math(1/3)").unwrap();
    assert!(check("math.gcd(missing)").is_err());
    check("math.lcm(1, ~option: #true)").unwrap();
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as math\nmath.gcd()\nmath.lcm(1/3)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.gcd", "math.lcm"]);
}

#[test]
fn function_result_annotations_preserve_header_spans_defaults_rest_patterns_and_bodies() {
    let source = "fun f([x], y = 2, &rest) :: (Int): x + y";
    let program = check(source).unwrap();
    let StmtKind::Define { value, .. } = &program.body[0].kind else {
        panic!()
    };
    let ExprKind::Function {
        params,
        rest,
        result,
        body,
    } = &value.kind
    else {
        panic!()
    };
    assert_eq!(params.len(), 2);
    assert!(params[1].default.is_some());
    assert!(rest.is_some());
    assert_eq!(body.len(), 1);
    let annotation = result.as_ref().unwrap();
    assert_eq!(annotation.name, "Int");
    assert_eq!(&source[annotation.span.start..annotation.span.end], "(Int)");
    let ExprKind::Function { result, .. } = expression("fun(x) :: Any: x").kind else {
        panic!()
    };
    assert_eq!(result.unwrap().name, "Any");
    let ExprKind::Function { result, .. } = expression("fun(x): x").kind else {
        panic!()
    };
    assert!(result.is_none());
}

#[test]
fn function_result_annotations_resolve_outside_parameters_and_body_with_conservative_outer_shadowing(
) {
    check("fun f(Int) :: Int: Int\nfun g() :: Int:\n  def Int = 1\n  Int").unwrap();
    for source in [
        "def Int = 3\nfun f() :: Int: 1",
        "fun outer(Int):\n  fun inner() :: Int: 1\n  inner()",
        "fun outer():\n  def Int = 3\n  fun inner() :: Int: 1\n  inner()",
        // Current conservative scope deliberately also rejects forward and
        // self bindings, unlike the public declaration-header expander.
        "fun f() :: Int: 1\ndef Int = 3",
        "fun Int() :: Int: 1",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("Int is shadowed"),
            "{source}: {error}"
        );
    }
    for annotation in PRIMITIVE_ANNOTATIONS {
        check(&format!("fun f() :: {annotation}: #void")).unwrap();
    }
}

#[test]
fn unsupported_function_result_annotations_fail_at_the_header_without_panics() {
    for source in [
        "fun f() :: Missing: 1",
        "fun f() :: List.of(Missing): []",
        "fun f() :: Int && Missing: 1",
        "fun f() :: (Int, String): 1",
        "fun f() :: values(Int): 1",
        "fun f() :: (): 1",
        "fun f() :: Int :: Real: 1",
        "fun f() :: Int\n  1",
        "fun f() :~ Int: 1",
    ] {
        let error = check(source).unwrap_err();
        assert_eq!(error.span.line, 1, "{source}: {error}");
        assert!(error.span.column > 8, "{source}: {error}");
    }
    let source = format!("fun f() :: {}Int{}: 1", "(".repeat(200), ")".repeat(200));
    let error = check(&source).unwrap_err();
    assert!(error.message.contains("nesting"));
}

#[test]
fn character_property_methods_and_first_class_namespace_values_resolve() {
    for member in [
        "is_alphabetic",
        "is_lowercase",
        "is_uppercase",
        "is_numeric",
        "is_whitespace",
        "is_blank",
        "is_iso_control",
        "to_int",
        "utf8_length",
    ] {
        check(&format!("def operation = Char.{member}\noperation(Char\"λ\")\nChar\"λ\".{member}()\n[].map(operation)")).unwrap();
    }
    assert!(check("Char.is_numeric(missing)").is_err());
    check("Char.is_blank(1, ~extra: 2)").unwrap();
    assert!(check("Char.grapheme_step(Char\"a\", 0)").is_err());
}

#[test]
fn character_namespace_import_shadowing_still_checks_module_exports() {
    use std::cell::RefCell;
    let program = check("import \"support.rhm\" as Char\nChar.is_alphabetic(Char.from_int(955))\nChar.utf8_length(Char.from_int(97))").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        [
            "Char.is_alphabetic",
            "Char.from_int",
            "Char.utf8_length",
            "Char.from_int"
        ]
    );
}

#[test]
fn string_namespace_operations_resolve_calls_saved_values_and_callbacks() {
    for member in [
        "length",
        "get",
        "append",
        "substring",
        "slice",
        "find",
        "contains",
        "starts_with",
        "ends_with",
        "utf8_length",
        "to_list",
        "to_sequence",
    ] {
        check(&format!("def f = String.{member}\nf(\"a\")\n[].map(f)")).unwrap();
        assert!(check(&format!("String.{member}(missing)"))
            .unwrap_err()
            .message
            .contains("unbound"));
    }
    check("String.append(& [], \"a\", & [])\nFunction.map(String.get, [], [])\nString.substring(\"aλ\", 0..=1)").unwrap();
    assert!(check("String.unknown(\"a\")").is_err());
    assert!(check("String.locale_downcase(\"a\")").is_err());
}

#[test]
fn string_namespace_operations_respect_import_shadowing_and_visit_arguments() {
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as String\ndef f = String.length\nString.get(\"a\", 0)\nString.append(String.value)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        [
            "String.length",
            "String.get",
            "String.append",
            "String.value"
        ]
    );
    check("def String = [1, 2]\nString.length()\nString.get(0)").unwrap();
    check("fun f(String): String.length()\nf(\"abc\")").unwrap();
}

#[test]
fn expt_resolves_function_values_splices_and_lexically_shadowed_namespaces() {
    check("def power = math.expt\npower(2, 3)\npower(& [2], 3)\nFunction.map(power, [], [])\nfun shadow(math): math(2, 3)").unwrap();
    assert!(check("math.expt(missing, 2)").is_err());
    let paths = std::cell::RefCell::new(Vec::new());
    let program = check("import \"user.rhm\" as math\nmath.expt(2, 3)").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.expt"]);
}

#[test]
fn string_case_conversions_resolve_function_values_receivers_and_shadowed_imports() {
    check("def upper = String.upcase\ndef lower = String.downcase\nupper(& [\"a\"])\n[].map(lower)\n\"a\".upcase()\n\"B\".downcase()\nfun shadow(String): String(\"a\")").unwrap();
    assert!(check("String.upcase(missing)").is_err());
    assert!(check("\"a\".downcase(missing)").is_err());
    for source in ["String.titlecase(\"a\")", "String.locale_upcase(\"a\")"] {
        assert!(check(source).is_err(), "{source}");
    }
    let paths = std::cell::RefCell::new(Vec::new());
    let program =
        check("import \"user.rhm\" as String\nString.upcase(\"a\")\nString.downcase(\"B\")")
            .unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.upcase", "String.downcase"]);
}

#[test]
fn range_relations_resolve_function_values_methods_and_shadowed_imports() {
    check("def encloses = Range.encloses\ndef connected = Range.is_connected\nencloses()\nconnected(& [1..3], 3..5)\n(1..5).encloses(2..4)\n(1..3).is_connected(3..5)\nfun shadow(Range): Range(1..3, 3..5)").unwrap();
    assert!(check("Range.encloses(missing)").is_err());
    assert!(check("(1..3).is_connected(missing)").is_err());
    assert!(check("(1..3).overlaps(2..4)").is_err());
    let paths = std::cell::RefCell::new(Vec::new());
    let program =
        check("import \"user.rhm\" as Range\nRange.encloses()\nRange.is_connected(1..3, 3..5)")
            .unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["Range.encloses", "Range.is_connected"]);
}

#[test]
fn range_span_resolves_saved_values_receiver_forms_and_shadowed_imports() {
    check("def span = Range.span\nspan(& [1..3], 5..7)\n(1..3).span()\n[].map(span)\nfun shadow(Range): Range(1..3)").unwrap();
    assert!(check("Range.span(missing)").is_err());
    assert!(check("(1..3).span(missing)").is_err());
    assert!(check("Range.gap(1..3, 2..4)").is_err());
    let paths = std::cell::RefCell::new(Vec::new());
    let program = check("import \"user.rhm\" as Range\nRange.span(1..3, 5..7)").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["Range.span"]);
}

#[test]
fn numeric_comparison_functions_resolve_saved_values_splices_and_shadowed_imports() {
    check("def equal = math.equal\ndef less = math.less\nmath.less_or_equal()\nmath.greater(3, 2, 1)\nmath.greater_or_equal(1, 1.0)\nequal(& [1], 1.0)\n[].sort(less)\nfun shadow(math): math(1, 2)").unwrap();
    assert!(check("math.equal(missing)").is_err());
    let paths = std::cell::RefCell::new(Vec::new());
    let program = check("import \"user.rhm\" as math\nmath.equal()\nmath.less()\nmath.less_or_equal()\nmath.greater()\nmath.greater_or_equal()").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        [
            "math.equal",
            "math.less",
            "math.less_or_equal",
            "math.greater",
            "math.greater_or_equal"
        ]
    );
}

#[test]
fn numeric_comparison_operators_lex_longest_forms_without_consuming_decimal_or_member_dots() {
    for op in [".=", ".!=", ".<", ".<=", ".>", ".>="] {
        let source = format!("1{op}2");
        let tokens = lex(&source).unwrap();
        assert_eq!(tokens[0].kind, Kind::Number("1".into()));
        assert_eq!(tokens[1].kind, Kind::Op(op.into()));
        assert_eq!(tokens[1].span.column, 2);
        assert_eq!(&source[tokens[1].span.start..tokens[1].span.end], op);
        assert_eq!(tokens[2].kind, Kind::Number("2".into()));
        let source = format!("1.25{op}2.5");
        let tokens = lex(&source).unwrap();
        assert_eq!(tokens[0].kind, Kind::Number("1.25".into()));
        assert_eq!(tokens[1].kind, Kind::Op(op.into()));
        assert_eq!(tokens[2].kind, Kind::Number("2.5".into()));
    }
    check("\"a\".length()\n(1..=3).start()\n1/2.<=0.5\n1e2.>=100").unwrap();
    for source in ["1 .== 2", "1 .!== 2", "1 .<> 2", "1 .>== 2", "1.=", "1.e2"] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn numeric_comparison_operators_keep_arithmetic_precedence_non_associativity_and_range_grouping() {
    let expr = expression("1 + 2 .= 3 * 1");
    let ExprKind::Binary { op, left, right } = expr.kind else {
        panic!("expected numeric comparison")
    };
    assert_eq!(op, ".=");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "+"));
    assert!(matches!(right.kind, ExprKind::Binary { ref op, .. } if op == "*"));
    for source in [
        "(1 .< 2) && (3 .>= 3)",
        "(1 .= 1.0) == #true",
        "1 .= 1.0 :: Boolean",
        "fun compare(a, b): a .!= b",
    ] {
        check(source).unwrap();
    }
    for source in [
        "1 .< 2 .< 3",
        "1 .= 1 == #true",
        "1 .>= 0 != #false",
        "1 .. 3 .= 2",
        "1 .= 2 .. 3",
        "1 .< 2 .. 3",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    assert!(check("missing .= 1")
        .unwrap_err()
        .message
        .contains("unbound"));
    // Explicit grouping resolves syntax even though ranges are not numbers.
    check("(1..3) .= (1..3)").unwrap();
}

#[test]
fn list_properties_resolve_nested_fields_calls_and_lexically_shadowed_list_prefixes() {
    check("[1, 2].first\n[1, 2].last\n[1, 2].rest\n[[1]].first.first\nfun f(xs): xs.first(1)\nfun shadow(List): List.first\ndef List = [1, 2]\nList.rest").unwrap();
    assert!(check("missing.first")
        .unwrap_err()
        .message
        .contains("unbound"));
    assert!(check("[1].unknown").is_err());
    for source in ["List.first([1])", "List.last", "List.rest([1])"] {
        check(source).unwrap();
    }
}

#[test]
fn list_properties_on_exported_values_check_actual_exports_without_inventing_nested_module_paths() {
    let paths = std::cell::RefCell::new(Vec::new());
    let program = check("import \"user.rhm\" as saved\nsaved.items.first\nsaved.items.rest.first\nsaved.functions.first(1)\nsaved.first").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        [
            "saved.items",
            "saved.items",
            "saved.functions",
            "saved.first"
        ]
    );
}

#[test]
fn nonempty_list_annotation_scope_and_unsupported_forms_are_checked() {
    for source in [
        "[1] is_a NonemptyList",
        "[] !is_a (NonemptyList)",
        "[1] :: ((NonemptyList))",
        "fun keep(x) :: NonemptyList: x",
        "fun keep(NonemptyList) :: NonemptyList: NonemptyList",
    ] {
        check(source).unwrap();
    }
    for source in [
        "def NonemptyList = 1\n[1] is_a NonemptyList",
        "[1] :: NonemptyList\ndef NonemptyList = 1",
        "import \"support.rhm\" as NonemptyList\n[1] is_a NonemptyList",
        "def NonemptyList = 1\nfun f() :: NonemptyList: [1]",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("NonemptyList is shadowed"),
            "{source}: {error}"
        );
    }
    for source in [
        "[1] is_a NonemptyList.of(Missing)",
        "[1] :: NonemptyList.of(Missing)",
        "fun f() :: NonemptyList.of(Missing): [1]",
        "NonemptyList",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn function_utilities_resolve_as_first_class_values_and_respect_namespace_shadowing() {
    for member in ["pass", "count", "black_box"] {
        check(&format!(
            "def saved = Function.{member}\nsaved(& [1], 2)\nFunction.map(Function.{member}, [])"
        ))
        .unwrap();
    }
    check("fun shadow(Function): Function(1)\ndef Function = fun(x): x").unwrap();
    use std::cell::RefCell;
    let paths = RefCell::new(vec![]);
    let program = check(
        "import \"user.rhm\" as Function\nFunction.pass(1)\nFunction.count\nFunction.black_box(1)",
    )
    .unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        paths.into_inner(),
        ["Function.pass", "Function.count", "Function.black_box"]
    );
    for source in [
        "Function.unknown()",
        "Function.count(missing)",
        "Function.count(1, ...)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn bit_inspection_functions_resolve_values_calls_splices_and_shadowed_prefixes() {
    check("def size = bits.length\ndef field = bits.field\nsize(2 ** 400)\nfield(& [255], 1, 4)\nFunction.map(size, [])").unwrap();
    check("fun shadow(bits): bits(1)\ndef bits = fun(x): x").unwrap();
    use std::cell::RefCell;
    let paths = RefCell::new(vec![]);
    let program = check("import \"user.rhm\" as bits\nbits.length(1)\nbits.field").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["bits.length", "bits.field"]);
    for source in ["bits", "bits.unknown(1)", "bits.length(missing)"] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn qualified_bitwise_operators_parse_internal_precedence_associativity_and_spans() {
    let expr = expression("bits.not 3 bits.and 7 bits.or 2 bits.xor 1");
    let ExprKind::Binary { op, left, .. } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "bits.xor");
    let ExprKind::Binary { op, left, .. } = left.kind else {
        panic!()
    };
    assert_eq!(op, "bits.or");
    let ExprKind::Binary { op, left, .. } = left.kind else {
        panic!()
    };
    assert_eq!(op, "bits.and");
    assert!(matches!(left.kind, ExprKind::Unary { ref op, .. } if op == "bits.not"));
    let expr = expression("bits.not (bits.not 3)");
    assert_eq!(expr.span.start, 0);
    assert_eq!(expr.span.end, 21);
    for source in [
        "-1 bits.and -2",
        "bits.not -1",
        "1 bits /* comment */ . and 2",
        "bits.length(1 bits.or 2)",
        "(1 bits.and 3) == 1",
        "1 bits.and (2 + 3)",
        "(1 + 2) bits.or 4",
        "-(1 bits.or 2)",
        "(1 bits.or 2) :: Int",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn bitwise_mixing_shadowed_prefixes_and_malformed_operators_are_explicit_diagnostics() {
    for source in [
        "1 bits.and 2 + 3",
        "1 + 2 bits.and 3",
        "bits.not (1 + 2) + 3",
        "1 bits.or 2 == 3",
        "1 == 2 bits.or 3",
        "1 bits.or 2 && #true",
        "#false || 1 bits.and 2",
        "bits.not !1",
        "!(bits.not 1) bits.or 2",
        "1 bits.or 2 :: Int",
        "1 bits.and 2 is_a Int",
        "1 bits.and 2 .. 3",
        "-bits.not 1",
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains("parentheses"), "{source}: {error}");
    }
    for source in [
        "def bits = 1\n1 bits.and 2",
        "1 bits.or 2\ndef bits = 1",
        "fun f(bits): bits.not 1",
        "import \"user.rhm\" as bits\n1 bits.xor 2",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("bits is shadowed"),
            "{source}: {error}"
        );
    }
    for source in [
        "bits.not",
        "1 bits.and",
        "bits.and 1",
        "1 bits.not 2",
        "bits.and(1, 2)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let error = check(&format!("{}1", "bits.not ".repeat(200))).unwrap_err();
    assert!(error.message.contains("nesting"), "{error}");
}

#[test]
fn symbolic_bitwise_operators_preserve_tokens_spans_and_internal_precedence() {
    let expr = expression("8 bits.(>>) 1 bits.(<<) 2 bits.(?) 3");
    let ExprKind::Binary { op, left, .. } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "bits.?");
    let ExprKind::Binary { op, left, .. } = left.kind else {
        panic!()
    };
    assert_eq!(op, "bits.<<");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "bits.>>"));
    let expr = expression("1 bits.(<<) 2 bits.or 1");
    let ExprKind::Binary { op, left, .. } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "bits.or");
    assert!(matches!(left.kind, ExprKind::Binary { ref op, .. } if op == "bits.<<"));
    let expr = expression("1 bits.(?) 0");
    assert_eq!(expr.span.start, 0);
    assert_eq!(expr.span.end, 12);
    for source in [
        "bits.not 1 bits.(>>) 1",
        "1 bits /* comment */ . ( << ) 2",
        "(1 bits.(<<) 3) + 2",
        "(1 bits.(?) 0) && #true",
        "1 bits.(<<) (2 + 3)",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn symbolic_bitwise_operators_diagnose_malformed_mixed_and_shadowed_forms() {
    for source in [
        "1 << 2",
        "1 >> 2",
        "1 ? 0",
        "bits.(<<) 1",
        "1 bits.(<) 2",
        "1 bits.(<<",
        "1 bits.(<<)",
        "1 bits.(? 0",
        "1 bits.(?)",
        "1 bits.(??) 2",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    for source in [
        "1 bits.(<<) 2 + 3",
        "1 + 2 bits.(>>) 3",
        "1 bits.(?) 0 && #true",
        "1 bits.(<<) 2 == 4",
        "1 bits.(>>) 2 :: Int",
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains("parentheses"), "{source}: {error}");
    }
    for source in [
        "def bits = 1\n1 bits.(<<) 2",
        "fun f(bits): 1 bits.(?) 0",
        "import \"user.rhm\" as bits\n1 bits.(>>) 2",
    ] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("bits is shadowed"));
    }
}

#[test]
fn parameter_annotations_keep_header_spans_patterns_defaults_and_result_checks() {
    let source = "fun f([x] :: List, y :: (Int) = x, &rest) :: Int: y";
    let program = check(source).unwrap();
    let StmtKind::Define { value, .. } = &program.body[0].kind else {
        panic!()
    };
    let ExprKind::Function {
        params,
        rest,
        result,
        ..
    } = &value.kind
    else {
        panic!()
    };
    assert_eq!(params.len(), 2);
    assert!(rest.is_some());
    assert_eq!(result.as_ref().unwrap().name, "Int");
    for (param, expected) in params.iter().zip(["List", "(Int)"]) {
        let annotation = param.annotation.as_ref().unwrap();
        assert_eq!(
            &source[annotation.span.start..annotation.span.end],
            expected
        );
    }
    assert!(params[1].default.is_some());
    for annotation in PRIMITIVE_ANNOTATIONS {
        check(&format!("fun f(x :: {annotation}): x")).unwrap();
        check(&format!("def f = fun(x :: ({annotation}) = #void): x")).unwrap();
    }
    check("fun f(x, y :: Int): x + y").unwrap();
}

#[test]
fn parameter_annotations_resolve_before_parameter_scope_and_preserve_default_scopes() {
    check("fun f(Int, x :: Int): x\nfun g(x :: Int):\n  def Int = 1\n  x").unwrap();
    check("fun f(x :: Int, y :: Int = x): y").unwrap();
    for source in [
        "def Int = 0\nfun f(x :: Int): x",
        "fun f(x :: Int): x\ndef Int = 0",
        "fun Int(x :: Int): x",
        "fun outer(Int): fun(x :: Int): x",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("Int is shadowed"),
            "{source}: {error}"
        );
    }
    for source in [
        "fun f(x :: Int = y, y = 1): x",
        "fun f(x :: Int = x): x",
        "fun f(x :: Int, x :: Nat): x",
        "fun f(x :: Int = 1, y :: Int): x",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn unsupported_parameter_annotations_are_bounded_header_diagnostics() {
    for source in [
        "fun f(x :: Missing): x",
        "fun f(x :: List.of(Missing)): x",
        "fun f(x :: Int && Missing): x",
        "fun f(x :: Int :: Real): x",
        "fun f(x :: (Int, Nat)): x",
        "fun f(x :~ Int): x",
        "fun f(&rest :: List): rest",
        "fun f(mutable x :: Int): x",
        "fun f([mutable x] :: List): x",
    ] {
        let error = check(source).unwrap_err();
        assert_eq!(error.span.line, 1, "{source}: {error}");
    }
    let source = format!("fun f(x :: {}Int{}): x", "(".repeat(200), ")".repeat(200));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn checked_bindings_record_outer_annotations_initializer_forms_and_source_spans() {
    for (source, sequential, expected) in [
        ("def [a, b] :: List = [1, 2]", false, "List"),
        ("let value :: (Int):\n  1", true, "(Int)"),
        ("def _ :: Any = #void", false, "Any"),
        ("let 1 :: Int = 1", true, "Int"),
    ] {
        let program = check(source).unwrap();
        let annotation = match &program.body[0].kind {
            StmtKind::Define { annotation, .. } if !sequential => annotation,
            StmtKind::Let { annotation, .. } if sequential => annotation,
            _ => panic!(),
        }
        .as_ref()
        .unwrap();
        assert_eq!(
            &source[annotation.span.start..annotation.span.end],
            expected
        );
    }
    for annotation in PRIMITIVE_ANNOTATIONS {
        check(&format!("def value :: {annotation} = #void")).unwrap();
        check(&format!("let value :: ({annotation}) = #void")).unwrap();
    }
    check("def recursive :: Function = fun(n): if n == 0 | 1 | recursive(n - 1)").unwrap();
    check("def value :: Int:\n  let local :: Int = 1\n  local").unwrap();
}

#[test]
fn checked_binding_scope_preserves_recursive_definitions_and_sequential_let_prefixes() {
    check("let Int :: Int = 1\nInt").unwrap();
    check("let x :: Int = 1\nlet x :: Int = x + 1\nx").unwrap();
    for source in [
        "def Int :: Int = 1",
        "def x :: Int = 1\ndef Int = 2",
        "let Int = 1\nlet x :: Int = 2",
        "fun f(Int):\n  let x :: Int = 1\n  x",
    ] {
        let error = check(source).unwrap_err();
        assert!(
            error.message.contains("Int is shadowed"),
            "{source}: {error}"
        );
    }
    for source in [
        "let x :: Int = x",
        "def x :: Int = missing",
        "let x :: Int = missing",
        "def x :: Int = 1\nx := 2",
        "let x :: Int = 1\nx := 2",
        "def x :: Int = 1\nlet x :: Int = 2",
        "fun f():\n  let x :: Int = 1",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn checked_bindings_reject_mutability_and_unsupported_annotation_protocols() {
    for prefix in ["def", "let"] {
        for binding in [
            "mutable x :: Int = 1",
            "[mutable x] :: List = [1]",
            "x :: Missing = 1",
            "x :: List.of(Missing) = []",
            "x :: Int && Missing = 1",
            "x :: Int :: Real = 1",
            "x :: (Int, Nat) = 1",
            "x :~ Int = 1",
            "x :: Int",
        ] {
            let source = format!("{prefix} {binding}");
            let error = check(&source).unwrap_err();
            assert_eq!(error.span.line, 1, "{source}: {error}");
        }
        let source = format!(
            "{prefix} x :: {}Int{} = 1",
            "(".repeat(200),
            ")".repeat(200)
        );
        assert!(check(&source).unwrap_err().message.contains("nesting"));
    }
}

#[test]
fn normalization_resolves_saved_values_receiver_calls_and_shadowed_imports() {
    for method in [
        "normalize_nfc",
        "normalize_nfd",
        "normalize_nfkc",
        "normalize_nfkd",
    ] {
        check(&format!("def operation = String.{method}\noperation(\"text\")\n[].map(operation)\n\"text\".{method}()\nfun shadow(String): String(\"text\")")).unwrap();
        assert!(check(&format!("String.{method}(missing)")).is_err());
        assert!(check(&format!("\"text\".{method}(missing)")).is_err());
        let program = check(&format!(
            "import \"user.rhm\" as String\nString.{method}(\"text\")"
        ))
        .unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("String.{method}")]);
    }
    assert!(check("String.normalize_unknown(\"text\")").is_err());
    check("\"text\".normalize_nfc(~extra: 1)").unwrap();
}

#[test]
fn square_root_resolves_saved_native_functions_and_preserves_math_shadowing() {
    check(
        "def operation = math.sqrt\noperation(& [4])\n[].map(operation)\nfun shadow(math): math(4)",
    )
    .unwrap();
    assert!(check("math.sqrt(missing)").is_err());
    check("math.sqrt(4, ~extra: 1)").unwrap();
    assert!(check("(4).sqrt()").is_err());
    let program = check("import \"user.rhm\" as math\nmath.sqrt(4)").unwrap();
    let paths = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.sqrt"]);
}

#[test]
fn trigonometric_functions_are_native_values_with_lexical_namespace_shadowing() {
    check("def operations = [math.sin, math.cos, math.tan]\n[0].map(math.sin)\nmath.cos(& [0])")
        .unwrap();
    for name in ["sin", "cos", "tan"] {
        assert!(check(&format!("math.{name}(missing)")).is_err());
        check(&format!("math.{name}(0, ~extra: 1)")).unwrap();
        assert!(check(&format!("(0).{name}()")).is_err());
        let program = check(&format!("import \"user.rhm\" as math\nmath.{name}(0)")).unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("math.{name}")]);
    }
}

#[test]
fn range_intersection_resolves_saved_values_receiver_forms_and_shadowed_imports() {
    check("def intersect = Range.intersect\nintersect(& [1..3], 5..7)\n(1..3).intersect()\n[].map(intersect)\nfun shadow(Range): Range(1..3)").unwrap();
    assert!(check("Range.intersect(missing)").is_err());
    assert!(check("(1..3).intersect(missing)").is_err());
    assert!(check("Range.gap(1..3, 2..4)").is_err());
    let paths = std::cell::RefCell::new(Vec::new());
    let program = check("import \"user.rhm\" as Range\nRange.intersect(1..3, 5..7)").unwrap();
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["Range.intersect"]);
}

#[test]
fn grapheme_operations_resolve_values_bounds_receivers_and_import_shadowing() {
    check("def count = String.grapheme_count\ncount(& [\"text\", 0], 4)\n\"text\".grapheme_span()\n[].map(count)").unwrap();
    for name in ["grapheme_count", "grapheme_span"] {
        assert!(check(&format!("String.{name}(missing)")).is_err());
        check(&format!("\"x\".{name}(~extra: 1)")).unwrap();
        let program = check(&format!(
            "import \"user.rhm\" as String\nString.{name}(\"x\")"
        ))
        .unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("String.{name}")]);
    }
}

#[test]
fn inverse_trigonometry_resolves_aliases_optional_atan_and_shadowed_imports() {
    check("def operations = [math.asin, math.acos, math.atan]\nmath.atan(& [1], 2)\n[].map(math.asin)\n[].sort(math.atan)").unwrap();
    for name in ["asin", "acos", "atan"] {
        assert!(check(&format!("math.{name}(missing)")).is_err());
        check(&format!("math.{name}(0, ~extra: 1)")).unwrap();
        let program = check(&format!("import \"user.rhm\" as math\nmath.{name}(0)")).unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("math.{name}")]);
    }
}

#[test]
fn exponential_and_pi_resolve_native_values_and_preserve_import_shadowing() {
    check("def pi = math.pi\ndef exp = math.exp\nmath.sin(pi)\nexp(& [0])\n[].map(exp)\ncheck pi is_a Flonum ~is #true").unwrap();
    assert!(check("math.exp(missing)").is_err());
    check("math.exp(0, ~extra: 1)").unwrap();
    let program = check("import \"user.rhm\" as math\nmath.pi\nmath.exp(0)").unwrap();
    let paths = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.pi", "math.exp"]);
}

#[test]
fn logarithms_resolve_optional_bases_aliases_and_shadowed_imports() {
    check("def log = math.log\nlog(& [2], 10)\n[].map(log)\n[].sort(log)").unwrap();
    assert!(check("math.log(missing)").is_err());
    check("math.log(1, ~base: 2)").unwrap();
    let program = check("import \"user.rhm\" as math\nmath.log(1)").unwrap();
    let paths = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["math.log"]);
}

#[test]
fn finite_range_constructors_resolve_values_splices_and_import_shadowing() {
    check(
        "def make = Range.from_to\nmake(& [1], 3)\nFunction.map(Range.from_to_inclusive, [], [])",
    )
    .unwrap();
    for name in ["from_to", "from_to_inclusive"] {
        assert!(check(&format!("Range.{name}(missing, 3)")).is_err());
        check(&format!("Range.{name}(1, ~end: 3)")).unwrap();
        assert!(check(&format!("(1..3).{name}(1, 3)")).is_err());
        let program = check(&format!("import \"user.rhm\" as Range\nRange.{name}(1, 3)")).unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("Range.{name}")]);
    }
}

#[test]
fn character_control_function_values_resolve_in_calls_and_import_shadowing() {
    check("def f = Char.is_iso_control\nf(& [Char\"\\0\"])\n(to_string compose f)(Char\"a\")\nfun use(c, f = Char.is_iso_control): f(c)").unwrap();
    assert!(check("Char.is_iso_control(missing)").is_err());
    check("Char.is_iso_control(Char\"a\", ~extra: 1)").unwrap();
    let program = check("import \"user.rhm\" as Char\nChar.is_iso_control(1)").unwrap();
    let seen = std::cell::Cell::new(false);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        assert_eq!(path.join("."), "Char.is_iso_control");
        seen.set(true);
        Ok(())
    })
    .unwrap();
    assert!(seen.get());
}

#[test]
fn real_component_math_values_resolve_with_import_shadowing_and_callbacks() {
    for name in ["real_part", "imag_part", "magnitude", "angle"] {
        check(&format!("def f = math.{name}\nf(& [1])\n[].map(f)\n(to_string compose f)(1)\nfun use(x, f = math.{name}): f(x)")).unwrap();
        assert!(check(&format!("math.{name}(missing)")).is_err());
        check(&format!("math.{name}(1, ~extra: 1)")).unwrap();
        assert!(check(&format!("(1).{name}()")).is_err());
        let program = check(&format!("import \"user.rhm\" as math\nmath.{name}(1)")).unwrap();
        let paths = std::cell::RefCell::new(Vec::new());
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            paths.borrow_mut().push(path.join("."));
            Ok(())
        })
        .unwrap();
        assert_eq!(paths.into_inner(), [format!("math.{name}")]);
    }
}

#[test]
fn inline_type_checks_parse_all_primitives_without_value_bindings() {
    for name in PRIMITIVE_ANNOTATIONS {
        let program = check(&format!("check 1 ~is_a ({name})")).unwrap();
        let StmtKind::CheckType { actual, annotation } = &program.body[0].kind else {
            panic!()
        };
        assert!(matches!(actual.kind, ExprKind::Number(_)));
        assert_eq!(annotation.name, *name);
        assert_eq!(annotation.span.column, 15);
        assert_eq!(program.body[0].span.column, 1);
    }
    check("check [1, 2] ~is_a NonemptyList\ncheck 0 .. ~is_a Range").unwrap();
}

#[test]
fn inline_type_checks_resolve_operands_inside_local_and_module_scopes() {
    check("fun test(x):\n  check x ~is_a Number\n  x\ncheck test(1) ~is 1").unwrap();
    let error = check("check missing ~is_a Int").unwrap_err();
    assert!(error.message.contains("unbound"));
    assert_eq!(error.span.column, 7);
    check("import \"support.rhm\" as user\ncheck user.value ~is_a Int").unwrap();
}

#[test]
fn inline_type_checks_reject_unsupported_annotations_and_check_modes() {
    assert!(check("def Int = 7\ncheck Int ~is_a Int")
        .unwrap_err()
        .message
        .contains("shadowed"));
    for source in [
        "check 1 ~is_a Missing",
        "check 1 ~is_a List.of(Missing)",
        "check 1 ~is_a Int && Missing",
        "check 1 ~is_a",
        "check 1 ~is_a: Int",
        "check 1 ~is_a (Int, Real)",
        "check 1 ~is_a Int ~is 1",
        "check 1 ~is_now 1",
        "check: 1 ~is_a Int",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("check 1 ~is_a {}Int{}", "(".repeat(200), ")".repeat(200));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn signed_numeric_annotations_resolve_in_all_supported_contract_positions() {
    for name in [
        "PosInt",
        "NegInt",
        "NonnegInt",
        "PosReal",
        "NegReal",
        "NonnegReal",
    ] {
        for source in [
            format!("1 is_a {name}"),
            format!("1 !is_a ({name})"),
            format!("1 :: {name}"),
            format!("def n :: {name} = 1"),
            format!("let n :: ({name}) = 1"),
            format!("fun f(x :: {name} = 1) :: {name}: x"),
            format!("check 1 ~is_a {name}"),
        ] {
            check(&source).unwrap();
        }
        assert!(check(&format!("def {name} = 1\n1 is_a {name}"))
            .unwrap_err()
            .message
            .contains("shadowed"));
        assert!(check(&format!("1 is_a {name}.of(Int)")).is_err());
    }
}

#[test]
fn list_sequence_receiver_forms_resolve_in_loops_exports_and_functions() {
    check("def sequence = [1, 2].to_sequence()\nfor List (a in sequence, b in sequence): a + b\nfun wrap(xs): xs.to_sequence()\nexport sequence").unwrap();
    check("import \"user.rhm\" as user\nfor List (x in user.sequence): x").unwrap();
    assert!(check("missing.to_sequence()").is_err());
    check("[].to_sequence(~extra: 1)").unwrap();
}

#[test]
fn sequence_annotations_resolve_in_contracts_and_reject_shadowed_or_protocol_forms() {
    for source in [
        "[] is_a Sequence",
        "1 !is_a (Sequence)",
        "[1].to_sequence() :: ((Sequence))",
        "def seq :: Sequence = []",
        "let seq :: (Sequence) = \"\"",
        "fun keep(x :: Sequence = []) :: Sequence: x",
        "check 0 .. ~is_a Sequence",
        "import \"support.rhm\" as user\ncheck user.seq ~is_a Sequence",
    ] {
        check(source).unwrap();
    }
    for source in [
        "def Sequence = 1\n[] is_a Sequence",
        "[] :: Sequence\ndef Sequence = 1",
        "import \"support.rhm\" as Sequence\n[] is_a Sequence",
        "def Sequence = 1\nfun f() :: Sequence: []",
    ] {
        assert!(
            check(source).unwrap_err().message.contains("shadowed"),
            "{source}"
        );
    }
    for source in [
        "Sequence",
        "[] is_a Sequence.assume_of(Int)",
        "[] :: Sequence.of(Int)",
        "fun f(x :: Sequenceable): x",
        "check [] ~is_a Sequenceable",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn integer_string_formatter_resolves_values_callbacks_and_shadowed_import_members() {
    check("def format = String.from_int\nformat(-42)\nFunction.map(format, [1, 2])\nfun f(n) :: String: String.from_int(n)\nexport format").unwrap();
    assert!(check("String.from_int(missing)")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
    check("String.from_number(1)").unwrap();
    for source in ["(1).from_int()", "(1).from_number()"] {
        assert!(check(source).is_err(), "{source}");
    }
    use std::cell::RefCell;
    let program = check("import \"user.rhm\" as String\nString.from_int(1)").unwrap();
    let paths = RefCell::new(vec![]);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.from_int"]);
}

#[test]
fn mutable_boxes_parse_property_assignments_and_resolve_receivers_before_replacements() {
    let program = check("def b = Box(1)\nb.value := 2\ncheck b.value ~is 2").unwrap();
    assert!(matches!(program.body[1].kind, StmtKind::AssignBox { .. }));
    for source in [
        "fun f(x :: Box) :: MutableBox: x\nf(Box([])).value := 1",
        "def b :: MutableBox = Box(1)\nb.value := b\nb.value is_a Box",
        "def b = Box(fun (x): x)\nb.value(1)\nb.value(& [1])",
        "import \"user.rhm\" as user\nuser.box.value := 1\nuser.box.value",
        "fun Box(x): x\nBox(1)",
    ] {
        check(source).unwrap();
    }
    for source in ["missing.value := 1", "Box(1).value := missing"] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("unbound identifier missing"));
    }
    for source in [
        "Box.missing(Box(1))",
        "Box.compare_and_set(Box(1), 1, 2)",
        "Box(1).compare_and_set(1, 2)",
        "Box(1) is_a Box.later_of(Int)",
        "def Box = 1\n1 is_a Box",
        "Box(1).other := 2",
        "(1 + 2) := 3",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn box_snapshots_and_immutable_annotations_resolve_supported_contracts_and_imports() {
    for source in [
        "def frozen :: ImmutableBox = Box(1).snapshot()\nfrozen.copy().value := 2",
        "fun f(b :: ImmutableBox = Box(1).snapshot()) :: Box: b.snapshot()",
        "let frozen :: (ImmutableBox) = Box(1).snapshot()\ncheck frozen ~is_a ImmutableBox\nfrozen !is_a MutableBox",
        "import \"user.rhm\" as user\nuser.frozen.copy()\nuser.frozen.snapshot()",
        "Box(1).snapshot().value := 2",
    ] { check(source).unwrap(); }
    assert!(check("def ImmutableBox = 1\nBox(1) is_a ImmutableBox")
        .unwrap_err()
        .message
        .contains("shadowed"));
    for source in ["Box(1).snapshot(missing)", "missing.copy()"] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("unbound identifier missing"));
    }
    for source in [
        "Box(1) is_a ImmutableBox.of(Int)",
        "Box.unknown(Box(1))",
        "Box.compare_and_set(Box(1), 1, 2)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn box_namespace_functions_preserve_constructor_values_and_lexical_prefix_shadowing() {
    for source in [
        "def make = Box\ndef get = Box.value\ndef copy = Box.copy\ndef freeze = Box.snapshot\nget(make(1))\nFunction.map(get, [])",
        "Box.value(Box(1), 2)\n(Box.value)(Box(1))\nBox . value(Box(1))",
        "fun field(Box): Box.value\nfun call(Box, x): Box.value(x)\nfun copy(Box): Box.copy()",
        "import \"user.rhm\" as Box\nBox.value(1)\nBox.copy(1)\nBox.snapshot(1)",
        "fun f(x) :: Box: Box.copy(x)\nfun g(x) :: ImmutableBox: Box.snapshot(& [x])",
        "(Box).value(Box(1))",
    ] { check(source).unwrap(); }
    for source in [
        "Box.value(missing)",
        "Box.copy(missing)",
        "Box.snapshot(missing)",
    ] {
        assert!(check(source)
            .unwrap_err()
            .message
            .contains("unbound identifier missing"));
    }
    for source in ["Box.unknown", "Box.compare_and_set(Box(1), 1, 2)"] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn list_accessors_are_first_class_and_respect_constructor_grouping_and_shadows() {
    for source in [
        "def make = List\ndef head = List.first\nhead(make(1))\n(List.rest)([1])",
        "fun shadow(mutable List): List.first\n(List).first([1])",
        "Function.map(List.last, [])\nList . rest(& [[1]])",
    ] {
        check(source).unwrap();
    }
    assert!(check("List.first(missing)")
        .unwrap_err()
        .message
        .contains("unbound"));
    assert!(check("List.unknown([1])").is_err());
}

#[test]
fn list_namespace_operations_resolve_saved_functions_splices_shadows_and_argument_names() {
    for name in [
        "length",
        "get",
        "set",
        "add",
        "insert",
        "delete",
        "append",
        "reverse",
        "take",
        "take_last",
        "drop",
        "drop_last",
        "sublist",
        "slice",
        "to_sequence",
    ] {
        check(&format!("def saved = List.{name}\nsaved(& [])")).unwrap();
        assert!(check(&format!("List.{name}(missing)"))
            .unwrap_err()
            .message
            .contains("unbound"));
    }
    check(
        "fun f(mutable List): List.length()\n(List).length()\nFunction.map(List.set, [], [], [])",
    )
    .unwrap();
    check("List.to_list([])").unwrap();
}

#[test]
fn list_namespace_callbacks_search_and_sort_resolve_values_and_actual_arguments() {
    for name in [
        "map",
        "for_each",
        "find",
        "find_index",
        "contains",
        "index",
        "remove",
        "sort",
    ] {
        check(&format!("def saved = List.{name}\nsaved(& [])")).unwrap();
        assert!(check(&format!("List.{name}(missing)"))
            .unwrap_err()
            .message
            .contains("unbound"));
    }
    check("List.map([1], math.sum)\nList.for_each([1], println)\nfun f(mutable List): List.map(math.abs)").unwrap();
    check("List.filter([])").unwrap();
    assert!(check("List.partition([], math.abs)").is_err());
}

#[test]
fn list_builders_resolve_saved_functions_arguments_and_lexical_shadows() {
    for source in [
        "def cons = List.cons\ndef iota = List.iota\ndef same = List.to_list\ncons(1, iota(2)).to_list()\nsame([1])",
        "Function.map(List.cons, [], [])\nFunction.map(List.iota, [])\n(List.to_list)([])\nList . iota(& [2])",
        "fun f(mutable List): List.to_list()\nimport \"user.rhm\" as List\nList.cons(1, [])",
    ] { check(source).unwrap(); }
    for source in [
        "List.cons(missing, [])",
        "List.cons(1, missing)",
        "List.iota(missing)",
        "List.to_list(missing)",
    ] {
        assert!(check(source).unwrap_err().message.contains("unbound"));
    }
    assert!(check("List.copy([])").is_err());
}

#[test]
fn qualified_list_patterns_retain_the_prefix_and_bind_only_their_leaf_names() {
    let program = check("def List.cons([mutable x], List.cons(y, List.empty)) = [[1], 2]").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!()
    };
    let PatternKind::QualifiedList(inner) = &pattern.kind else {
        panic!()
    };
    let PatternKind::List { elements, rest } = &inner.kind else {
        panic!()
    };
    assert_eq!(elements.len(), 1);
    assert!(matches!(
        rest.as_ref().unwrap().kind,
        PatternKind::QualifiedList(_)
    ));
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(n, m, _)| (*n, *m))
            .collect::<Vec<_>>(),
        vec![("x", true), ("y", false)]
    );
    for source in [
        "def List.empty = []",
        "let List.cons(x, xs) = [1]\nx",
        "fun f(List.cons(x, xs) = [1], & List.empty): x",
        "for List (List.cons(x, xs) in [[1]]): x",
        "for fold(List.cons(x, xs) = [1]) (n in []): [x]",
        "match [] | List.empty: 1 | List.cons(x, xs): x",
        "[] matches List.empty\n[1] !matches List.cons(x, xs)",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn qualified_list_patterns_reject_malformed_forms_duplicates_and_excessive_nesting() {
    for source in [
        "def List.cons() = []",
        "def List.cons(x) = []",
        "def List.cons(x, xs, z) = []",
        "def List.empty() = []",
        "def List.unknown = []",
        "def List.cons(x, x) = [1]",
        "fun f(List.cons(x, xs), x): x",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!(
        "def {}List.empty{} = []",
        "List.cons(_, ".repeat(300),
        ")".repeat(300)
    );
    assert!(check(&source)
        .unwrap_err()
        .message
        .contains("binding pattern nesting"));
}

#[test]
fn qualified_list_patterns_require_the_builtin_prefix_in_every_pattern_context() {
    for source in [
        "def List = []\ndef List.empty = []",
        "fun f(mutable List):\n  def List.cons(x, xs) = [1]\n  x",
        "fun f(mutable List, List.cons(x, xs)): x",
        "fun f(mutable List, & List.empty): 1",
        "import \"user.rhm\" as List\nlet List.empty = []\n1",
        "def List = []\n[] matches List.empty",
        "def List = []\nmatch [] | List.empty: 1 | ~else: 2",
        "def List = []\nfor List (List.cons(x, xs) in [[1]]): x",
        "def List = []\nfor fold(List.cons(x, xs) = [1]) (n in []): [x]",
    ] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unshadowed built-in List prefix"),
            "{source}"
        );
    }
}

#[test]
fn box_patterns_bind_only_contents_and_work_in_all_existing_binding_positions() {
    let program = check("def Box([mutable x, Box(y)]) = Box([1, Box(2)])").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!()
    };
    assert!(matches!(pattern.kind, PatternKind::Box(_)));
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(n, m, _)| (*n, *m))
            .collect::<Vec<_>>(),
        vec![("x", true), ("y", false)]
    );
    for source in [
        "let Box(x) = Box(1)\nx",
        "fun f(Box(x) = Box(1), & [Box(y)]): x + y",
        "Box(1) matches Box(x)",
        "match Box(1) | Box(x): x",
        "for List (Box(x) in [Box(1)]): x",
        "for fold(Box(x) = Box(0)) (n in []): Box(x)",
        "def List.cons(Box(x), List.empty) = [Box(1)]",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn box_patterns_reject_bad_shapes_duplicates_annotations_and_excessive_nesting() {
    for source in [
        "def Box() = Box(1)",
        "def Box(x, y) = Box(1)",
        "def MutableBox(x) = Box(1)",
        "def Box([x, x]) = Box([1, 2])",
        "fun f(Box(x), x): x",
        "def Box(mutable x) :: Box = Box(1)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("def {}x{} = Box(1)", "Box(".repeat(300), ")".repeat(300));
    assert!(check(&source)
        .unwrap_err()
        .message
        .contains("binding pattern nesting"));
}

#[test]
fn box_patterns_require_the_builtin_prefix_in_every_pattern_context() {
    for source in [
        "def Box = 1\ndef Box(x) = 1",
        "fun f(mutable Box):\n  let Box(x) = 1\n  x",
        "fun f(mutable Box, Box(x)): x",
        "fun f(mutable Box, & [Box(x)]): x",
        "import \"user.rhm\" as Box\ndef Box(x) = 1",
        "def Box = 1\n1 matches Box(x)",
        "def Box = 1\nmatch 1 | Box(x): x",
        "def Box = 1\nfor List (Box(x) in [1]): x",
        "def Box = 1\nfor fold(Box(x) = 1) (n in []): 1",
        "def Box = 1\n[] matches List.cons(Box(x), xs)",
    ] {
        assert!(
            check(source)
                .unwrap_err()
                .message
                .contains("unshadowed built-in Box prefix"),
            "{source}"
        );
    }
}

#[test]
fn nested_pattern_annotations_collect_names_and_resolve_all_binding_positions() {
    let program = check("def [Box(x :: Int), & rest :: List] = [Box(1)]").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!()
    };
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        ["x", "rest"]
    );
    for source in [
        "def (x :: Int) = 1\nx",
        "fun f([x :: Int], Box(y :: Int) = Box(x)): x + y",
        "fun f(& [x :: Int, & rest :: List]): rest",
        "1 matches (_ :: Int)",
        "match [1] | [x :: Int]: x | _: 0",
        "for List (Box(x :: Int) in [Box(1)]): x",
        "for fold([n :: Int] = [0]) ([x :: Int] in [[1]]): [n + x]",
        "fun f():\n  let [x :: Int, mutable y] = [1, 2]\n  y := 3\n  x + y",
        "def [List.cons(x :: Int, rest :: List) :: NonemptyList] = [[1]]",
    ] {
        check(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}

#[test]
fn nested_pattern_annotations_preserve_shadowing_mutability_duplicates_and_depth_limits() {
    for source in [
        "def Box(mutable x :: Int) = Box(1)",
        "def ([mutable x] :: List) = [1]",
        "def [x :: Missing] = [1]",
        "def [x :: List.of(Missing)] = [[]]",
        "def [x :~ Int] = [1]",
        "def [x :: Int :: Real] = [1]",
        "def [x :: Int, x] = [1, 2]",
        "def Int = 1\ndef Box(x :: Int) = Box(1)",
        "fun f(Int, [x :: Int]): x",
        "def Int = 1\n[1] matches [x :: Int]",
        "fun f([x :: Int]): x\nx",
        "[1] matches [x :: Int]\nx",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("def {}x :: Int{} = 1", "(".repeat(300), ")".repeat(300));
    assert!(check(&source).unwrap_err().message.contains("nesting"));
    let source = format!(
        "def Box(x :: {}Int{}) = Box(1)",
        "(".repeat(300),
        ")".repeat(300)
    );
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn range_patterns_collect_bound_names_and_resolve_all_binding_contexts() {
    let program = check("def Range.from_to(a :: Int, mutable b) = 1..3").unwrap();
    let StmtKind::Define { pattern, .. } = &program.body[0].kind else {
        panic!()
    };
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(name, mutable, _)| (*name, *mutable))
            .collect::<Vec<_>>(),
        [("a", false), ("b", true)]
    );
    for source in [
        "fun f(Range.from_to(a, b), c = b): a + c",
        "fun f(& [Range.from(a)]): a",
        "fun f():\n  let Range.from_to_inclusive(a, b) = 1..=3\n  b - a",
        "match 1..3 | Range.from_to(a, b): b - a | _: 0",
        "(1..) matches Range.from(_)",
        "for List (Range.from_to(a, b) in [1..3]): b - a",
        "for fold(Range.from(a) = 0..) (n in [1]): (a + n)..",
        "def Box([Range.from(a)]) = Box([1..])",
    ] {
        check(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}

#[test]
fn range_patterns_reject_unknown_shapes_bad_arities_duplicates_and_excessive_depth() {
    for source in [
        "def Range.from() = 1..",
        "def Range.from(a, b) = 1..",
        "def Range.from_to(a) = 1..3",
        "def Range.from_to(a, b, c) = 1..3",
        "def Range.from_to_inclusive(a) = 1..=3",
        "def Range.full() = 1..",
        "def Range.from_exclusive(a) = 1..",
        "def Range.from_to(a, a) = 1..3",
        "def Range.from(mutable a) :: Range = 1..",
        "def Range.from(a :: Missing) = 1..",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!(
        "def {}x{} = 1..",
        "Range.from(".repeat(300),
        ")".repeat(300)
    );
    assert!(check(&source).unwrap_err().message.contains("nesting"));
}

#[test]
fn range_patterns_require_an_unshadowed_prefix_in_every_binding_context() {
    for body in [
        "def Range.from(a) = 1..",
        "fun f(Range.from(a)): a",
        "(1..) matches Range.from(_)",
        "match 1.. | Range.from(a): a",
        "for List (Range.from(a) in [1..]): a",
        "for fold(Range.from(a) = 0..) (n in [1]): (a + n)..",
    ] {
        let source = format!("def Range = 1\n{body}");
        assert!(
            check(&source)
                .unwrap_err()
                .message
                .contains("unshadowed built-in Range"),
            "{source}"
        );
    }
}

#[test]
fn range_operator_patterns_resolve_names_defaults_rest_loops_and_shadowed_range_names() {
    for source in [
        "def a..b = 1..3\na + b",
        "def a..matches = 1..3\na + matches",
        "def mutable a ..= b = 1..=3\na := 2",
        "def a.. = 1..\na",
        "def (a :: Int)..(b :: Int) :: Range = 1..3",
        "fun f(a..b, c = b): a + c",
        "fun f(& [a..]): a",
        "for List (a.. in [1..]): a",
        "for fold(a..b = 0..1) (n in [1]): a..b + n",
        "def Range = 9\ndef a..b = 1..3\nRange + a + b",
        "fun f(Range):\n  let a.. = 1..\n  a + Range",
        "match 1..3 | a..b: b - a | _: 0",
        "def Box([a..b]) = Box([1..3])",
    ] {
        check(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}

#[test]
fn range_operator_pattern_precedence_preserves_probe_results_and_grouped_bounds() {
    let expr = expression("(1..) matches (_..) == #true");
    let ExprKind::Binary { op, left, .. } = expr.kind else {
        panic!()
    };
    assert_eq!(op, "==");
    let ExprKind::Matches { pattern, .. } = left.kind else {
        panic!()
    };
    assert!(matches!(
        pattern.kind,
        PatternKind::Range {
            qualified: false,
            kind: RangePatternKind::From,
            ..
        }
    ));
    let ExprKind::Binary { op, left, .. } = expression("1 matches x .. 3").kind else {
        panic!()
    };
    assert_eq!(op, "..");
    assert!(matches!(left.kind, ExprKind::Matches { .. }));
    let program = check("def a..b :: Range = 1..3").unwrap();
    let StmtKind::Define {
        pattern,
        annotation,
        ..
    } = &program.body[0].kind
    else {
        panic!()
    };
    assert_eq!(
        pattern
            .bindings()
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(annotation.as_ref().unwrap().name, "Range");
    assert!(check("(1..) matches (_..) && #true").is_ok());
}

#[test]
fn range_operator_patterns_reject_chains_duplicates_missing_bounds_and_bound_deep_syntax() {
    for source in [
        "def a..b..c = 1..3",
        "def a..=b..c = 1..3",
        "def a..= = 1..3",
        "def ..b = 1..3",
        "def a <.. b = 1..3",
        "def a..a = 1..3",
        "def (mutable a)..b :: Range = 1..3",
        "fun f(a..b): a\na",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    for (open, close) in [("Box(", ")"), ("[", "]"), ("(", ")"), ("Range.from(", ")")] {
        let source = format!("def {}a..b{} = 1..3", open.repeat(300), close.repeat(300));
        assert!(
            check(&source).unwrap_err().message.contains("nesting"),
            "{open}"
        );
    }
}

#[test]
fn immutable_string_snapshots_resolve_saved_functions_callbacks_splices_and_shadowing() {
    for source in [
        "def f = String.snapshot\nf(\"a\")",
        "def f = String.to_string\nFunction.map(f, [\"a\"])",
        "String.snapshot(& [\"a\"])",
        "String.to_string(& [], \"a\")",
        "\"λ\".snapshot().to_string()",
        "fun f(String): String.snapshot(1)",
        "def String = 1\nString.to_string(2)",
        "fun f(n, s) :: String: if n == 0 | s.snapshot() | f(n - 1, s.to_string())",
    ] {
        check(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}

#[test]
fn immutable_string_snapshot_scope_preserves_unsupported_mutable_string_and_alias_protocols() {
    for source in [
        "String.copy(\"a\")",
        "ReadableString.copy(\"a\")",
        "MutableString(\"a\")",
        "String.missing(\"a\")",
        "fun f(): String.snapshot(missing)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn text_contract_annotations_resolve_in_checks_bindings_parameters_results_and_patterns() {
    for annotation in ["ReadableString", "StringNoNull"] {
        for source in [
            format!("\"a\" is_a {annotation}"),
            format!("check \"a\" ~is_a {annotation}"),
            format!("def x :: {annotation} = \"a\"\nx"),
            format!("fun f(x :: {annotation}) :: {annotation}: x"),
            format!("def Box(x :: {annotation}) = Box(\"a\")"),
            format!("\"a\" matches (_ :: {annotation})"),
        ] {
            check(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
        }
    }
    for source in [
        "fun f(ReadableString, s :: ReadableString): s",
        "def f = ReadableString.to_string\nFunction.map(f, [\"a\"])",
        "ReadableString.to_string(& [\"a\"])",
        "fun f(ReadableString): ReadableString.to_string(1)",
    ] {
        check(source).unwrap();
    }
}

#[test]
fn text_contracts_preserve_annotation_shadowing_and_reject_converter_and_mutable_protocols() {
    for source in [
        "def ReadableString = 1\n\"a\" is_a ReadableString",
        "def StringNoNull = 1\ncheck \"a\" ~is_a StringNoNull",
        "fun f(StringNoNull, [s :: StringNoNull]): s",
        "def mutable s :: StringNoNull = \"a\"",
        "def s :: ReadableString.to_string = \"a\"",
        "ReadableString.snapshot(\"a\")",
        "ReadableString.copy(\"a\")",
        "StringNoNull.to_string(\"a\")",
        "def s :: MutableString = \"a\"",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn character_categories_resolve_function_values_receiver_calls_and_import_shadows() {
    for name in [
        "general_category",
        "is_titlecase",
        "is_symbolic",
        "is_punctuation",
        "is_graphic",
    ] {
        check(&format!("def f = Char.{name}\nf(& [Char\"a\"])\nChar\"a\".{name}()\n[].map(f)\n(to_string compose f)(Char\"a\")\nfun use(c, f = Char.{name}): f(c)")).unwrap();
        let program = check(&format!("import \"user.rhm\" as Char\nChar.{name}(1)")).unwrap();
        let seen = std::cell::Cell::new(false);
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            assert_eq!(path.join("."), format!("Char.{name}"));
            seen.set(true);
            Ok(())
        })
        .unwrap();
        assert!(seen.get());
    }
}

#[test]
fn character_categories_validate_arguments_and_keep_unsupported_protocols_closed() {
    for name in [
        "general_category",
        "is_titlecase",
        "is_symbolic",
        "is_punctuation",
        "is_graphic",
    ] {
        assert!(check(&format!("Char.{name}(missing)")).is_err());
        check(&format!("Char.{name}(Char\"a\", ~extra: 1)")).unwrap();
        assert!(check(&format!("Char\"a\".{name}(missing)")).is_err());
    }
    assert!(check("Char.grapheme_step(Char\"a\", 0)").is_err());
}

#[test]
fn symbol_kind_constructors_resolve_saved_functions_callbacks_and_shadowed_imports() {
    for name in ["uninterned_from_string", "unreadable_from_string"] {
        check(&format!("def f = Symbol.{name}\nf(& [\"a\"])\n[].map(f)\n(Keyword.from_symbol compose f)(\"a\")\nfun use(s, f = Symbol.{name}) :: Symbol: f(s)")).unwrap();
        let program = check(&format!("import \"user.rhm\" as Symbol\nSymbol.{name}(1)")).unwrap();
        let seen = std::cell::Cell::new(false);
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            assert_eq!(path.join("."), format!("Symbol.{name}"));
            seen.set(true);
            Ok(())
        })
        .unwrap();
        assert!(seen.get());
        assert!(check(&format!("Symbol.{name}(missing)")).is_err());
        check(&format!("Symbol.{name}(\"a\", ~extra: 1)")).unwrap();
        assert!(check(&format!("\"a\".{name}()")).is_err());
    }
}

#[test]
fn generated_symbols_resolve_optional_named_saved_spliced_and_shadowed_calls() {
    check("Symbol.gen()\nSymbol.gen(& [])\nSymbol.gen(& [#'name])\ndef make = Symbol.gen\n[].map(make)\nfun use(make = Symbol.gen) :: Symbol: make()\n(Keyword.from_symbol compose make)(\"name\")").unwrap();
    let program = check("import \"user.rhm\" as Symbol\nSymbol.gen(1)").unwrap();
    let seen = std::cell::Cell::new(false);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        assert_eq!(path.join("."), "Symbol.gen");
        seen.set(true);
        Ok(())
    })
    .unwrap();
    assert!(seen.get());
    assert!(check("Symbol.gen(missing)").is_err());
    check("Symbol.gen(~name: \"a\")").unwrap();
    assert!(check("\"a\".gen()").is_err());
}

#[test]
fn character_foldcase_resolves_first_class_values_receivers_and_import_shadows() {
    check("def fold = Char.foldcase\nfold(& [Char\"Σ\"])\nChar\"Σ\".foldcase()\n[].map(fold)\n(to_string compose fold)(Char\"Σ\")\nfun use(c, f = Char.foldcase) :: Char: f(c)").unwrap();
    let program = check("import \"user.rhm\" as Char\nChar.foldcase(1)").unwrap();
    let seen = std::cell::Cell::new(false);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        assert_eq!(path.join("."), "Char.foldcase");
        seen.set(true);
        Ok(())
    })
    .unwrap();
    assert!(seen.get());
    assert!(check("Char.foldcase(missing)").is_err());
    check("Char.foldcase(Char\"a\", ~extra: 1)").unwrap();
    assert!(check("String.locale_downcase(\"a\")").is_err());
    assert!(check("Char.grapheme_step(Char\"a\", 0)").is_err());
}

#[test]
fn character_case_functions_resolve_callbacks_and_shadowed_namespace_imports() {
    for name in ["upcase", "downcase", "titlecase"] {
        check(&format!("def convert = Char.{name}\nChar\"a\".{name}()\nconvert(& [Char\"a\"])\n[].map(convert)\n(to_string compose convert)(Char\"a\")\nfun use(c, f = Char.{name}) :: Char: f(c)")).unwrap();
        let program = check(&format!("import \"user.rhm\" as Char\nChar.{name}(1)")).unwrap();
        let seen = std::cell::Cell::new(false);
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            assert_eq!(path.join("."), format!("Char.{name}"));
            seen.set(true);
            Ok(())
        })
        .unwrap();
        assert!(seen.get());
        assert!(check(&format!("Char.{name}(missing)")).is_err());
        check(&format!("Char.{name}(Char\"a\", ~locale: 1)")).unwrap();
    }
    assert!(check("String.titlecase(\"a\")").is_err());
}

#[test]
fn character_grapheme_properties_resolve_callbacks_and_shadowed_namespace_imports() {
    for name in ["is_extended_pictographic", "grapheme_break_property"] {
        check(&format!("def convert = Char.{name}\nChar\"a\".{name}()\nconvert(& [Char\"a\"])\n[].map(convert)\n(to_string compose convert)(Char\"a\")\nfun use(c, f = Char.{name}): f(c)")).unwrap();
        let program = check(&format!("import \"user.rhm\" as Char\nChar.{name}(1)")).unwrap();
        let seen = std::cell::Cell::new(false);
        rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
            assert_eq!(path.join("."), format!("Char.{name}"));
            seen.set(true);
            Ok(())
        })
        .unwrap();
        assert!(seen.get());
        assert!(check(&format!("Char.{name}(missing)")).is_err());
        check(&format!("Char.{name}(Char\"a\", ~locale: 1)")).unwrap();
    }
    assert!(check("Char.grapheme_step(Char\"a\", 0)").is_err());
}

#[test]
fn string_full_foldcase_resolves_saved_callbacks_and_imported_namespace_shadows() {
    check("def fold = String.foldcase\nfold(& [\"ß\"])\n[].map(fold)\n\"Σ\".foldcase()\n(to_string compose fold)(\"ß\")\nfun use(s, f = String.foldcase) :: String: f(s)").unwrap();
    let program = check("import \"user.rhm\" as String\nString.foldcase(1)").unwrap();
    let seen = std::cell::Cell::new(false);
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        assert_eq!(path.join("."), "String.foldcase");
        seen.set(true);
        Ok(())
    })
    .unwrap();
    assert!(seen.get());
    assert!(check("String.foldcase(missing)").is_err());
    check("String.foldcase(\"a\", ~locale: 1)").unwrap();
    assert!(check("String.titlecase(\"a\")").is_err());
}

#[test]
fn named_call_arguments_preserve_labels_and_resolve_values() {
    check("String.from_int(42, ~radix: 16)\nString.from_int(~radix: 2, & [5])\nfun f(n) :: String: String.from_int(n, ~radix: 16)").unwrap();
    assert!(check("String.from_int(42, ~radix: missing)")
        .unwrap_err()
        .message
        .contains("unbound identifier missing"));
    for source in [
        "f(~radix: 2, ~radix: 16)",
        "[~radix: 2]",
        "f(~radix: & [2])",
        "f(~& [])",
        "fun f(~radix: r): r",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    check("fun f(x): x\nf(#'~radix)\n[#'~radix]\nf(~is: 3)").unwrap();
    // Keyword validity belongs to the runtime callee, just like positional arity.
    for source in [
        "String.join([], ~before_last: \"x\")",
        "\"a\".replace(\"a\", \"b\", ~all: #true)",
        "\"x\".split(~trim: #false)",
        "\"x\".trim(~repeat: #true)",
        "Function.pass(~name: 1)",
        "Box(1).snapshot(~extra: 1)",
        "Box.value(Box(1), ~extra: 2)",
    ] {
        check(source).unwrap();
    }
    let program =
        check("import \"user.rhm\" as user\nString.from_int(3, ~radix: user.radix)").unwrap();
    let seen = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        seen.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(seen.into_inner(), ["user.radix"]);
}

#[test]
fn list_filter_resolves_native_values_receivers_predicates_and_import_shadows() {
    check("def select = List.filter\nselect([1], ~keep: math.abs)\n[1].filter(~skip: fun (x): #false)\nfun f(xs) :: List: List.filter(xs, ~keep: math.abs)\nFunction.map(select, [[], [1]])").unwrap();
    for source in [
        "List.filter(missing)",
        "[].filter(~keep: missing)",
        "[].filter(~skip: missing)",
        "List.partition([], math.abs)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let program = check("import \"user.rhm\" as List\nList.filter([], ~keep: List.keep)").unwrap();
    let paths = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["List.filter", "List.keep"]);
}

#[test]
fn string_from_number_resolves_first_class_exports_and_lexical_shadows() {
    check("def show = String.from_number\nshow(1/3)\nFunction.map(show, [1, 2.0])\nfun f(n) :: String: String.from_number(n)").unwrap();
    assert!(check("String.from_number(missing)").is_err());
    let program = check("import \"user.rhm\" as String\nString.from_number(1)").unwrap();
    let paths = std::cell::RefCell::new(Vec::new());
    rhombus_rust_frontend::resolve::resolve_with_member_check(&program, &|path, _| {
        paths.borrow_mut().push(path.join("."));
        Ok(())
    })
    .unwrap();
    assert_eq!(paths.into_inner(), ["String.from_number"]);
}

#[test]
fn function_arity_annotations_parse_all_checked_positions_and_reject_computed_forms() {
    check("check math.abs ~is_a Function.of_arity(1)\ndef f :: (Function.of_arity(1, 2, ~radix,)) = math.abs\nfun use(f :: Function.of_arity(0, 1)) :: Function.of_arity(1): f\nfun accept(x :: Function.of_arity(1)): x\nmatch math.abs\n| (x :: Function.of_arity(1)): x\n| _: #false").unwrap();
    for source in [
        "math.abs is_a Function.of_arity()",
        "math.abs is_a Function.of_arity(-1)",
        "math.abs is_a Function.of_arity(1.0)",
        "math.abs is_a Function.of_arity(0x10)",
        "math.abs is_a Function.of_arity(n)",
        "math.abs is_a Function.of_arity(1 + 1)",
        "math.abs is_a Function.of_arity(~radix, ~radix)",
        "math.abs is_a Function.of_arity(~is, ~is)",
        "math.abs is_a Function.of_arity(~radix: 1)",
        "math.abs is_a Function.unknown(1)",
        "math.abs is_a Function.of_arity[1]",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    check("math.abs is_a Function.of_arity(1_000, 0001, ~is)").unwrap();
    for source in [
        "def Function = 1\nmath.abs is_a Function.of_arity(1)",
        "import \"user.rhm\" as Function\nmath.abs is_a Function.of_arity(1)",
        "fun f(Function): math.abs is_a Function.of_arity(1)",
    ] {
        assert!(
            check(source).unwrap_err().message.contains("shadowed"),
            "{source}"
        );
    }
}

#[test]
fn list_element_annotations_parse_nested_checked_positions_and_validate_each_prefix() {
    check("check [] ~is_a List.of(Int)\ndef xs :: NonemptyList.of(List.of(Function.of_arity(1, ~radix))) = [[String.from_int]]\nfun keep(xs :: List.of(Int)) :: List.of(Int): xs\ndef [part :: List.of(Int)] = [[1]]\n[1] is_a (List.of((Int),))").unwrap();
    for source in [
        "[] is_a List.of()",
        "[] is_a List.of(Int, String)",
        "[] is_a List.of(Unknown)",
        "[] is_a List.of(1)",
        "[] is_a List.tuple_of[Missing]",
        "[] is_a NonemptyList.of[Int]",
        "[] is_a List.of(Int || Missing)",
        "[] is_a List.of(Function.of_arity())",
        "def List = 1\n[] is_a List.of(Int)",
        "def Int = 1\n[] is_a List.of(Int)",
        "def NonemptyList = 1\n[] is_a List.of(NonemptyList.of(Int))",
        "import \"user.rhm\" as Function\n[] is_a List.of(Function.of_arity(1))",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!("[] is_a {}Int{}", "List.of(".repeat(150), ")".repeat(150));
    assert!(check(&nested).unwrap_err().message.contains("limit"));
}

#[test]
fn tuple_annotations_accept_closed_nested_positions_and_reject_malformed_or_shadowed_names() {
    check("check [] ~is_a List.tuple_of[]\ndef xs :: List.tuple_of[Int, String, ...] = [1]\nfun f(x :: List.of(List.tuple_of[Int, Function.of_arity(1, ~radix)])) :: List.tuple_of[NonemptyList.of(Int),]: [[1]]\ndef [x :: List.tuple_of[Int]] = [[1]]").unwrap();
    for source in [
        "[] is_a List.tuple_of[...]",
        "[] is_a List.tuple_of[Int, ..., String]",
        "[] is_a List.tuple_of[Int,,String]",
        "[] is_a List.tuple_of[Int, ...",
        "[] is_a List.tuple_of[Missing]",
        "[] is_a NonemptyList.tuple_of[Int]",
        "[] is_a [Missing]",
        "def List = 1\n[] is_a List.tuple_of[]",
        "def Int = 1\n[] is_a List.tuple_of[List.of(Int)]",
        "def Function = 1\n[] is_a List.tuple_of[Function.of_arity(1, ~radix)]",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!(
        "[] is_a {}Int{}",
        "List.tuple_of[".repeat(150),
        "]".repeat(150)
    );
    assert!(check(&nested).is_err());
}

#[test]
fn bracket_annotations_preserve_implicit_and_qualified_resolution_and_expression_lists() {
    check("check [] ~is_a []\ndef xs :: [Int, String, ...] = [1]\nfun f(x :: List.of([Int, Function.of_arity(1, ~radix)])) :: [[Int], []]: [[1], []]\ndef [part :: [Int]] = [[1]]").unwrap();
    check("import \"user.rhm\" as List\ncheck [1] ~is_a [Int]").unwrap();
    let ExprKind::Checked { annotation, .. } = expression("[[1]] :: [[Int]]").kind else {
        panic!();
    };
    assert_eq!(annotation, "[[Int]]");
    let ExprKind::List(items) = expression("[[1], []]").kind else {
        panic!();
    };
    assert_eq!(items.len(), 2);
    assert!(check("def List = 1\n[] is_a List.tuple_of[]").is_err());
    assert!(check("def List = 1\n[] is_a []").is_ok());
}

#[test]
fn bracket_annotations_reject_invalid_fields_repetition_and_shadowed_leaves_with_bounded_nesting() {
    for source in [
        "[] is_a [...]",
        "[] is_a [Int, ..., String]",
        "[] is_a [Int,,String]",
        "[] is_a [Int,",
        "[] is_a [Missing]",
        "[] is_a [1]",
        "[] is_a [Int || Missing]",
        "def Int = 1\n[] is_a [Int]",
        "import \"user.rhm\" as Function\n[] is_a [[Function.of_arity(1)]]",
        "[] is_a [List.tuple_of[Missing]]",
        "[] is_a List.of([Missing])",
        "def List = 1\n[] is_a [List.tuple_of[]]",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let source = format!("[] is_a {}Int{}", "[".repeat(150), "]".repeat(150));
    assert!(check(&source).is_err());
}

#[test]
fn negated_annotations_parse_nested_closed_predicates_in_all_checked_positions() {
    check("check 1 ~is_a !String\ndef x :: !String = 1\nfun f(x :: ![String]) :: !Never: x\ndef [part :: !String] = [1]\n[] is_a List.of(!Int)\n[] is_a !List.tuple_of[Int, !String]\nString.from_int is_a !Function.of_arity(2)").unwrap();
    let ExprKind::TypeTest { annotation, .. } = expression("1 is_a !(!Int)").kind else {
        panic!();
    };
    assert_eq!(annotation, "!(!(Int))");
    for source in [
        "1 is_a !",
        "1 is_a !Missing",
        "1 is_a !(Int || Missing)",
        "1 is_a !List.of(Missing)",
        "1 is_a ![Missing]",
        "def Int = 1\n1 is_a !Int",
        "import \"user.rhm\" as List\n[] is_a !List.tuple_of[]",
        "fun f(x :: !Int && Missing): x",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!("1 is_a {}Int{}", "!(".repeat(150), ")".repeat(150));
    assert!(check(&nested).is_err());
}

#[test]
fn binary_annotations_preserve_precedence_checked_positions_and_expression_boolean_boundaries() {
    check("check 1 ~is_a Int || String\ndef xs :: List.of(Int || String) = [1, \"a\"]\nfun f(x :: Int || String) :: Int || String: x\ndef [x :: Int || String] = [1]").unwrap();
    for (source, expected) in [
        ("1 is_a (Int || String && Never)", "(Int||(String&&Never))"),
        (
            "1 is_a ((Int || String) && Never)",
            "((Int||String)&&Never)",
        ),
        ("1 :: !Int && Real || String", "((!(Int)&&Real)||String)"),
    ] {
        let kind = expression(source).kind;
        let annotation = match kind {
            ExprKind::TypeTest { annotation, .. } | ExprKind::Checked { annotation, .. } => {
                annotation
            }
            _ => panic!(),
        };
        assert_eq!(annotation, expected, "{source}");
    }
    assert!(matches!(
        expression("1 is_a Int || #false").kind,
        ExprKind::Binary { .. }
    ));
    check("(1 :: Int) || #false").unwrap();
}

#[test]
fn binary_annotations_validate_both_sides_and_bound_flat_and_nested_combinations() {
    for source in [
        "1 :: Any || Missing",
        "1 :: Never && Missing",
        "1 :: Int ||",
        "1 :: Int && #true",
        "[] is_a (List.of(Int) || List.of(Missing))",
        "def String = 1\n1 is_a (Int || String)",
        "import \"user.rhm\" as List\n[] is_a (Any || List.tuple_of[])",
        "1 is_a (Int || String, Real)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    assert!(check(&format!("1 :: {}Int", "Int || ".repeat(150))).is_err());
    let nested = format!("1 :: {}Int{}", "(Any || ".repeat(150), ")".repeat(150));
    assert!(check(&nested).is_err());
}

#[test]
fn box_current_annotations_accept_closed_contents_and_validate_every_name() {
    check("check Box(1) ~is_a Box.now_of(Int)\ndef x :: Box.now_of(Int || String) = Box(1)\nfun f(x :: Box.now_of([Int])) :: Box.now_of(List.of(!String)): x\ndef [part :: Box.now_of(Function.of_arity(1, ~radix))] = [Box(String.from_int)]").unwrap();
    for source in [
        "Box(1) is_a Box.now_of()",
        "Box(1) is_a Box.now_of(Int, String)",
        "Box(1) is_a Box.now_of(Missing)",
        "Box(1) is_a Box.now_of(1)",
        "Box(1) is_a Box.later_of(Int)",
        "Box(1) is_a MutableBox.now_of(Int)",
        "def Box = 1\n1 is_a Box.now_of(Int)",
        "def Int = 1\n1 is_a Box.now_of(Int)",
        "import \"user.rhm\" as Function\n1 is_a Box.now_of(Function.of_arity(1))",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
    let nested = format!("1 is_a {}Int{}", "Box.now_of(".repeat(150), ")".repeat(150));
    assert!(check(&nested).is_err());
}

#[test]
fn real_bound_annotations_accept_numeric_literals_in_all_closed_positions() {
    check("check 1 ~is_a Real.at_least(-1/2)\ndef x :: Real.above(-0.0) = 1\nfun f(x :: List.of(Real.below(#inf))) :: Real.at_most(0xff): 1\ndef [part :: Box.now_of(Real.above(#neginf))] = [Box(1)]").unwrap();
    for (source, expected) in [
        ("1 is_a Real.at_least(1_000,)", "Real.at_least(1_000)"),
        ("1 :: Real.above(-1/2)", "Real.above(-1/2)"),
        ("1 is_a Real.below(+1e-10)", "Real.below(+1e-10)"),
        ("1 is_a Real.at_most(#nan)", "Real.at_most(#nan)"),
    ] {
        let annotation = match expression(source).kind {
            ExprKind::TypeTest { annotation, .. } | ExprKind::Checked { annotation, .. } => {
                annotation
            }
            _ => panic!(),
        };
        assert_eq!(annotation, expected);
    }
}

#[test]
fn real_bound_annotations_reject_computed_bounds_bad_arity_and_shadowed_roots() {
    for source in [
        "1 is_a Real.above()",
        "1 is_a Real.above(0, 1)",
        "1 is_a Real.above(1 + 2)",
        "1 is_a Real.above((1))",
        "1 is_a Real.above(\"a\")",
        "1 is_a Real.above(x)",
        "1 is_a Real.in(0, missing)",
        "1 is_a Real.above(0 ~inclusive)",
        "def Real = 1\n1 is_a Real.above(0)",
        "import \"user.rhm\" as Real\n[] is_a List.of(Real.above(0))",
        "def Real = 1\n1 :: Any || Real.at_least(0)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn numeric_interval_annotations_accept_literal_endpoints_and_canonicalize_inclusivity() {
    check("check 1 ~is_a Int.in(0, 2 ~exclusive)\ndef x :: Real.in(-1/2 ~exclusive, 2.0) = 1\nfun f(x :: List.of(Int.in(0, 2))) :: Real.in(#neginf, #inf): 1\ndef [part :: Box.now_of(Real.in(0, 1))] = [Box(1)]").unwrap();
    for (source, expected) in [
        ("1 is_a Int.in(0, 2)", "Int.in(0~inclusive,2~inclusive)"),
        (
            "1 :: Real.in(-1/2 ~exclusive, 1.0 ~inclusive,)",
            "Real.in(-1/2~exclusive,1.0~inclusive)",
        ),
        (
            "1 is_a Int.in(0xff ~inclusive, 1_000 ~exclusive)",
            "Int.in(0xff~inclusive,1_000~exclusive)",
        ),
    ] {
        let annotation = match expression(source).kind {
            ExprKind::TypeTest { annotation, .. } | ExprKind::Checked { annotation, .. } => {
                annotation
            }
            _ => panic!(),
        };
        assert_eq!(annotation, expected);
    }
    // Bound type validity is checked at runtime, even before an empty container.
    check("[] is_a List.of(Int.in(0.0, 1))").unwrap();
}

#[test]
fn numeric_interval_annotations_reject_computed_bounds_bad_flags_and_shadowed_roots() {
    for source in [
        "1 is_a Int.in()",
        "1 is_a Int.in(1)",
        "1 is_a Int.in(0, 1, 2)",
        "1 is_a Real.in(0 ..= 2)",
        "1 is_a Int.in(.. missing)",
        "1 is_a Real.in(0, 1 + 2)",
        "1 is_a Real.in(x, 1)",
        "1 is_a Real.in(0 ~other, 1)",
        "1 is_a Real.in(0 ~inclusive ~exclusive, 1)",
        "1 is_a Int.in(0, \"a\")",
        "1 is_a Real.in(0, (1))",
        "def Int = 1\n1 is_a Int.in(0, 1)",
        "import \"user.rhm\" as Real\n[] is_a List.of(Real.in(0, 1))",
        "def Int = 1\n1 :: Any || Int.in(0, 2)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn integer_range_annotations_accept_direct_literal_operators_and_optional_endpoints() {
    check("check 1 ~is_a Int.in(0 .. 2)\ndef x :: Int.in(0 <..= 2) = 1\nfun f(x :: List.of(Int.in(..= 2))) :: Int.in(0 ..): 1\ndef [part :: Box.now_of(Int.in(..))] = [Box(1)]").unwrap();
    for (source, expected) in [
        ("1 is_a Int.in(0 .. 2)", "Int.in(0..2)"),
        ("1 :: Int.in(-1 <..= +2,)", "Int.in(-1<..=+2)"),
        ("1 is_a Int.in(..= 0xff)", "Int.in(..=0xff)"),
        ("1 is_a Int.in(1_000 <..)", "Int.in(1_000<..)"),
        ("1 is_a Int.in(..)", "Int.in(..)"),
    ] {
        let annotation = match expression(source).kind {
            ExprKind::TypeTest { annotation, .. } | ExprKind::Checked { annotation, .. } => {
                annotation
            }
            _ => panic!(),
        };
        assert_eq!(annotation, expected);
    }
    check("[] is_a List.of(Int.in(0.0 .. 2))").unwrap();
}

#[test]
fn integer_range_annotations_reject_computed_chained_and_missing_required_endpoints() {
    for source in [
        "1 is_a Int.in(..=)",
        "1 is_a Int.in(<.. 2)",
        "1 is_a Int.in(1 <..=)",
        "1 is_a Int.in(0 .. 1 .. 2)",
        "1 is_a Int.in(0 .. 2, 3)",
        "1 is_a Int.in(0 .. 2 ~inclusive)",
        "1 is_a Int.in(0 ~exclusive .. 2)",
        "1 is_a Int.in(lo .. 2)",
        "1 is_a Int.in(0 .. hi)",
        "1 is_a Int.in((0 .. 2))",
        "1 is_a Int.in(r)",
        "1 is_a Real.in(0 .. 2)",
        "1 is_a Int.in(0 + 1 .. 2)",
        "def Int = 1\n1 is_a Int.in(..)",
        "import \"user.rhm\" as Int\n[] is_a List.of(Int.in(0 ..))",
        "1 <.. 2",
        "def a <.. b = 1 .. 3",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn byte_literals_decode_every_byte_and_preserve_complete_source_spans() {
    for byte in 0u8..=255 {
        for escape in [format!("\\{byte:03o}"), format!("\\x{byte:02x}")] {
            let source = format!("Byte#\"{escape}\"");
            let tokens = lex(&source).unwrap();
            assert_eq!(tokens[1].kind, Kind::ByteString(vec![byte]));
            let expr = expression(&source);
            assert_eq!(expr.kind, ExprKind::Number(byte.to_string()));
            assert_eq!((expr.span.start, expr.span.end), (0, source.len()));
        }
    }
    for (source, byte) in [
        (r#"Byte#"a""#, 97),
        (r#"Byte#"\e""#, 27),
        (r#"Byte#"\n""#, 10),
        (r#"Byte#"\"""#, 34),
        (r#"Byte#"\\""#, 92),
    ] {
        assert_eq!(expression(source).kind, ExprKind::Number(byte.to_string()));
    }
    assert_eq!(
        expression(r#"Byte#"é""#).kind,
        ExprKind::Number("233".into())
    );
    assert_eq!(
        expression(r#"Byte#"ÿ""#).kind,
        ExprKind::Number("255".into())
    );
    assert!(lex(r#"#"λ""#).is_err());
    assert!(lex(r#"#"🙂""#).is_err());
    let tokens = lex("#\"é\"").unwrap();
    assert_eq!(tokens[0].kind, Kind::ByteString(vec![233]));
}

#[test]
fn byte_literals_and_annotations_work_in_closed_patterns_and_checked_positions() {
    check(
        r#"import "user.rhm" as Byte
Byte.only_a(97)"#,
    )
    .unwrap();
    check("check Byte#\"a\" ~is_a Byte\ndef x :: Byte = Byte#\"\\377\"\nfun f(x :: Byte) :: List.of(Byte): [x]\ndef [Byte#\"a\", part :: Box.now_of(Byte)] = [97, Box(1)]\ncheck [97] matches [Byte#\"a\"] ~is #true\nfun g(Byte#\"a\"): 1").unwrap();
    for source in [
        "import \"user.rhm\" as Byte\n1 is_a Byte",
        "Byte.of(Int)",
        "def mutable x :: Byte = 1",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn byte_literals_reject_wrong_lengths_nonliteral_operands_and_bad_escapes() {
    for source in [
        r#"Byte#"""#,
        r#"Byte#"ab""#,
        r#"Byte#"λ""#,
        r#"Byte#"\x100""#,
        r#"Byte#"\400""#,
        r#"Byte#"\x""#,
        r#"Byte#"\u0041""#,
        r#"Byte#"\q""#,
        r#"Byte"a""#,
        "Byte(x)",
        "Byte",
        r#"def Byte#"ab" = 1"#,
        "Byte#\"unterminated",
        "Byte#\"a\nb\"",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn immutable_byte_string_literals_preserve_decoded_bytes_spans_and_literal_patterns() {
    let source = r##"#"a\0\xffé""##;
    let expr = expression(source);
    assert_eq!(expr.kind, ExprKind::Bytes(vec![97, 0, 255, 233]));
    assert_eq!((expr.span.start, expr.span.end), (0, source.len()));
    check(
        r##"def #"a" = #"a"
fun f(#"a", x :: ImmutableBytes) :: Bytes: x
check [#"a"] matches [#"a"] ~is #true
check #"" ~is_a BytesNoNull
check (#"" is_a MutableBytes) ~is #false
"##,
    )
    .unwrap();
}

#[test]
fn bytes_namespace_resolves_first_class_values_imports_callbacks_and_shadowing() {
    check(
        r##"def length = Bytes.length
check Function.map(length, [#"a"]) ~is [1]
check Bytes.get(#"a", 0) ~is 97
check #"a".length() ~is 1
check #"a"[0] ~is 97
check (for List ((b :: Byte) in #"a"): b) ~is [97]
"##,
    )
    .unwrap();
    check("import \"user.rhm\" as Bytes\nBytes.length(1)").unwrap();
    for source in [
        "import \"user.rhm\" as Bytes\n1 is_a Bytes",
        "Bytes.get(missing, 0)",
        "Bytes.length(missing)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn byte_strings_keep_unimplemented_constructors_mutations_and_protocols_explicit() {
    for source in [
        r##"Bytes.append(#"a", #"b")"##,
        r##"#"a"[0] := 1"##,
        r##"def mutable x :: Bytes = #"a""##,
        r##"#"\u0041""##,
        r##"#"a" is_a Bytes.of(Byte)"##,
        "Bytes",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn bytes_conversions_resolve_saved_functions_callbacks_and_preserve_shadowing() {
    check(
        r##"def snapshot = Bytes.snapshot
check snapshot(#"a") ~is #"a"
check Function.map(Bytes.to_list, [#"a", #""]) ~is [[97], []]
check (for List (b in Bytes.to_sequence(#"a")): b) ~is [97]
check #"a".snapshot().to_list() ~is [97]
"##,
    )
    .unwrap();
    check(
        "import \"user.rhm\" as Bytes\nBytes.to_list(1)\nBytes.snapshot(1)\nBytes.to_sequence(1)",
    )
    .unwrap();
    for source in [
        "Bytes.snapshot(missing)",
        "Bytes.to_list(missing)",
        "Bytes.to_sequence(missing)",
        "import \"user.rhm\" as Bytes\n1 is_a Bytes",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn byte_text_decoders_resolve_optional_saved_callbacks_and_module_shadowing() {
    check(
        r##"def decode = Bytes.utf8_string
check decode(#"a") ~is "a"
check Bytes.latin1_string(#"é", #false, 0, 1) ~is "é"
check Function.map(decode, [#"a"]) ~is ["a"]
check #"a".utf8_string() ~is "a"
"##,
    )
    .unwrap();
    check("import \"user.rhm\" as Bytes\nBytes.utf8_string(1)\nBytes.latin1_string(1)").unwrap();
    for source in [
        "Bytes.utf8_string(missing)",
        "Bytes.latin1_string(missing)",
        "Bytes.locale_string(1)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn utf8_inspection_resolves_optional_callbacks_and_keeps_prefix_shadowing() {
    check(
        r##"def length = Bytes.utf8_length
check length(#"a") ~is 1
check Bytes.utf8_ref(#"a", 0) ~is Char"a"
check #"a".utf8_index(0) ~is 0
check Function.map(Bytes.utf8_index, [#"a"], [0]) ~is [0]
"##,
    )
    .unwrap();
    check("import \"user.rhm\" as Bytes\nBytes.utf8_length(1)\nBytes.utf8_ref(1)\nBytes.utf8_index(1)").unwrap();
    for source in [
        "Bytes.utf8_length(missing)",
        "Bytes.utf8_ref(missing, 0)",
        "Bytes.utf8_index(missing, 0)",
        "Bytes.locale_string(1)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}

#[test]
fn mutable_bytes_resolve_constructors_writes_saved_functions_and_shadowing() {
    check(
        r##"def make = Bytes.make
def from_list = Bytes.from_list
def copy = Bytes.copy
def set = Bytes.set
def b :: MutableBytes = make(3, 255)
set(b, 0, 1)
copy(b).set(0, 0)
check from_list([1]).to_list() ~is [1]
"##,
    )
    .unwrap();
    check("import \"user.rhm\" as Bytes\nBytes.make()\nBytes.from_list(1)\nBytes.copy(1)\nBytes.set(1)").unwrap();
    for source in [
        "Bytes.make(missing)",
        "Bytes.from_list(missing)",
        "Bytes.copy(missing)",
        "Bytes.set(missing, 0, 0)",
    ] {
        assert!(check(source).is_err(), "{source}");
    }
}
