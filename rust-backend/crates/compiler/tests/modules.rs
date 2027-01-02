use rhombus_rust_compiler::{build, compile_file, modules};
use std::{fs, path::Path, process::Command};

#[test]
fn graph_resolves_relative_to_importer_and_shares_canonical_dependencies() {
    let temp = build::Temp::new().unwrap();
    fs::create_dir(temp.0.join("sub")).unwrap();
    fs::write(
        temp.0.join("main.rhm"),
        "import:\n  \"sub/left.rhm\"\n  \"right.rhm\"\n",
    )
    .unwrap();
    fs::write(temp.0.join("sub/left.rhm"), "import \"../state.rhm\"").unwrap();
    fs::write(temp.0.join("right.rhm"), "import \"./state.rhm\"").unwrap();
    fs::write(temp.0.join("state.rhm"), "def value = 1\nexport value").unwrap();
    let graph = modules::load(&temp.0.join("main.rhm")).unwrap();
    assert_eq!(graph.units.len(), 4);
    assert_eq!(graph.units[1].imports["state"], 0);
    assert_eq!(graph.units[2].imports["state"], 0);
    assert!(graph.units[3].file.ends_with("main.rhm"));
}

#[test]
fn graph_errors_identify_import_sites_and_dependency_sources() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    let dependency = temp.0.join("dependency.rhm");
    fs::write(&entry, "import \"missing.rhm\"").unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(
        error.contains("main.rhm:1:8: error: cannot import missing.rhm"),
        "{error}"
    );
    fs::write(&entry, "import \"dependency.rhm\"").unwrap();
    fs::write(&dependency, "import \"main.rhm\"").unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(
        error.contains("dependency.rhm:1:8: error: cyclic file imports"),
        "{error}"
    );
    fs::write(&dependency, "unknown").unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(
        error.contains("dependency.rhm:1:1: error: unbound identifier unknown"),
        "{error}"
    );
    fs::write(&dependency, [0xff]).unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("dependency.rhm"));
    fs::write(&entry, "import \"library.rkt\"").unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("only local .rhm"));
}

#[test]
fn native_module_graph_shares_live_bindings_and_needs_no_source_at_runtime() {
    let temp = build::Temp::new().unwrap();
    let sources = temp.0.join("sources");
    fs::create_dir(&sources).unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/modules");
    for name in ["main", "left", "right", "state"] {
        fs::copy(
            examples.join(format!("{name}.rhm")),
            sources.join(format!("{name}.rhm")),
        )
        .unwrap();
    }
    let binary = temp
        .0
        .join(format!("native{}", std::env::consts::EXE_SUFFIX));
    build::build(
        &compile_file(&sources.join("main.rhm")).unwrap(),
        &binary,
        true,
    )
    .unwrap();
    fs::remove_dir_all(sources).unwrap();
    let result = Command::new(binary)
        .env("PATH", "/no-compilers-or-runtimes")
        .current_dir(&temp.0)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        result.stdout,
        b"state initialized\nnative module checks passed\n"
    );
    assert!(result.stderr.is_empty());
}

#[test]
fn module_access_never_exposes_private_bindings_or_falls_back_to_methods() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("private.rhm"), "def hidden = 42").unwrap();
    for name in [
        "hidden",
        "length()",
        "to_sequence()",
        "step_by(2)",
        "to_int()",
    ] {
        let entry = temp.0.join("main.rhm");
        fs::write(&entry, format!("import \"private.rhm\"\nprivate.{name}\n")).unwrap();
        let error = compile_file(&entry).unwrap_err();
        assert!(
            error.contains("main.rhm:2:1: error: module does not export"),
            "{error}"
        );
    }
}

#[test]
fn excessive_dependency_depth_is_a_diagnostic() {
    let temp = build::Temp::new().unwrap();
    for i in 0..65 {
        fs::write(
            temp.0.join(format!("m{i}.rhm")),
            format!("import \"m{}.rhm\"", i + 1),
        )
        .unwrap();
    }
    let error = modules::load(&temp.0.join("m0.rhm")).err().unwrap();
    assert!(
        error.contains("module graph exceeds the current limit"),
        "{error}"
    );
}

#[test]
fn linking_follows_reexported_aliases_and_reports_the_first_missing_component() {
    let temp = build::Temp::new().unwrap();
    fs::write(
        temp.0.join("state.rhm"),
        "def shown = 42\ndef hidden = 1\nexport shown",
    )
    .unwrap();
    fs::write(
        temp.0.join("facade.rhm"),
        "import \"state.rhm\" as data\nexport data",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    for (access, missing, prefix) in [
        ("pkg.data.hidden", "hidden", "pkg.data"),
        ("pkg.data.length()", "length", "pkg.data"),
        ("pkg.private.shown", "private", "pkg"),
        ("pkg.data.absent()", "absent", "pkg.data"),
    ] {
        fs::write(
            &entry,
            format!("import \"facade.rhm\" as pkg\nfun unused(): {access}\n"),
        )
        .unwrap();
        let error = modules::load(&entry).err().unwrap();
        assert!(
            error.contains(&format!(
                "module does not export {missing} (prefix {prefix})"
            )),
            "{error}"
        );
        assert!(error.contains("main.rhm:2:15: error:"), "{error}");
    }
    fs::write(
        &entry,
        "import \"facade.rhm\" as pkg\ncheck pkg.data.shown ~is 42",
    )
    .unwrap();
    let graph = modules::load(&entry).unwrap();
    assert_eq!(graph.units[0].exports["shown"], modules::Export::Value);
    assert_eq!(graph.units[1].exports["data"], modules::Export::Module(0));
}

#[test]
fn linking_checks_dependencies_even_when_the_importer_uses_no_members() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("state.rhm"), "def hidden = 42").unwrap();
    fs::write(
        temp.0.join("facade.rhm"),
        "import \"state.rhm\"\nfun unused(): state.hidden",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(&entry, "import \"facade.rhm\"\nprintln(1)").unwrap();
    let error = compile_file(&entry).unwrap_err();
    assert!(
        error.contains("facade.rhm:2:15: error: module does not export hidden"),
        "{error}"
    );
}

#[test]
fn export_metadata_uses_the_sequential_binding_visible_at_each_export() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("state.rhm"), "def shown = 1\nexport shown").unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        &entry,
        "import \"state.rhm\" as state\nexport state\nlet state = []",
    )
    .unwrap();
    let graph = modules::load(&entry).unwrap();
    assert_eq!(graph.units[1].exports["state"], modules::Export::Module(0));
    fs::write(
        &entry,
        "import \"state.rhm\" as state\nlet state = []\nexport state",
    )
    .unwrap();
    let graph = modules::load(&entry).unwrap();
    assert_eq!(graph.units[1].exports["state"], modules::Export::Value);
}

#[test]
fn pattern_bindings_shadow_prefix_metadata_and_check_initializer_members() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("data.rhm"), "def items = [1]\nexport items").unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nexport data\nlet [data] = [data.items]",
    )
    .unwrap();
    assert_eq!(
        modules::load(&entry).unwrap().units[1].exports["data"],
        modules::Export::Module(0)
    );
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nlet [data] = [data.items]\nexport data",
    )
    .unwrap();
    assert_eq!(
        modules::load(&entry).unwrap().units[1].exports["data"],
        modules::Export::Value
    );
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nlet [x] = [data.missing]",
    )
    .unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(error.contains("does not export missing"), "{error}");
}

#[test]
fn match_clause_bindings_shadow_prefixes_and_dead_clauses_still_link() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("data.rhm"), "def items = [1]\nexport items").unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nmatch [data.items] | [data]: data.length() | _: 0",
    )
    .unwrap();
    modules::load(&entry).unwrap();
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nmatch [] | []: 0 | _: data.private",
    )
    .unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(error.contains("does not export private"), "{error}");
}

#[test]
fn for_sequences_keep_outer_imports_and_empty_loop_bodies_still_link() {
    let temp = build::Temp::new().unwrap();
    fs::write(temp.0.join("data.rhm"), "def items = []\nexport items").unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(&entry, "import \"data.rhm\" as data\nfor List (data in [data.items], x in data.items): data.length() + x").unwrap();
    modules::load(&entry).unwrap();
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nfor (x in []): data.private",
    )
    .unwrap();
    let error = modules::load(&entry).err().unwrap();
    assert!(error.contains("does not export private"), "{error}");
}

#[test]
fn range_bounds_validate_imported_exports_and_empty_range_bodies_still_link() {
    let temp = build::Temp::new().unwrap();
    fs::write(
        temp.0.join("data.rhm"),
        "def start = 0\ndef end = 0\nexport start end",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        &entry,
        "import \"data.rhm\" as data\nfor (data in data.start..data.end): data + 1",
    )
    .unwrap();
    modules::load(&entry).unwrap();
    for source in [
        "import \"data.rhm\" as data\nfor (x in data.start..data.private): x",
        "import \"data.rhm\" as data\nfor (x in 0..0): data.private",
    ] {
        fs::write(&entry, source).unwrap();
        let error = modules::load(&entry).err().unwrap();
        assert!(error.contains("does not export private"), "{error}");
    }
}

#[test]
fn reducer_initializers_keep_imports_and_skipped_bodies_still_validate_exports() {
    let temp = build::Temp::new().unwrap();
    fs::write(
        temp.0.join("data.rhm"),
        "def start = []\ndef items = []\nexport start items",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(&entry, "import \"data.rhm\" as data\nfor fold([data] = [data.start]) (n in data.items): [data.add(n)]").unwrap();
    modules::load(&entry).unwrap();
    for source in [
        "import \"data.rhm\" as data\nfor fold(x = data.private) (n in []): x",
        "import \"data.rhm\" as data\nfor any (n in []): data.private",
        "import \"data.rhm\" as data\nfor all (n in [1]): #false && data.private",
    ] {
        fs::write(&entry, source).unwrap();
        let error = modules::load(&entry).err().unwrap();
        assert!(error.contains("does not export private"), "{error}");
    }
}

#[test]
fn guard_tests_link_before_body_definitions_and_skipped_tests_still_check_exports() {
    let temp = build::Temp::new().unwrap();
    fs::write(
        temp.0.join("data.rhm"),
        "def enabled = #false\nexport enabled",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(&entry, "import \"data.rhm\" as data\nfor List (n in []):\n  keep_when data.enabled\n  def data = n\n  data").unwrap();
    modules::load(&entry).unwrap();
    for source in [
        "import \"data.rhm\" as data\nfor (n in []):\n  keep_when #false\n  skip_when data.private\n  n",
        "import \"data.rhm\" as data\nfor (n in []):\n  break_when data.private\n  def data = n\n  data",
    ] {
        fs::write(&entry, source).unwrap();
        let error = modules::load(&entry).err().unwrap();
        assert!(error.contains("does not export private"), "{error}");
    }
}

#[test]
fn list_property_selection_checks_export_visibility_including_dead_branches() {
    let temp = build::Temp::new().unwrap();
    fs::write(
        temp.0.join("library.rhm"),
        "def items = [1, 2]\ndef hidden = [3]\nexport items",
    )
    .unwrap();
    let entry = temp.0.join("main.rhm");
    for source in ["saved.items.first", "saved.items.rest.first"] {
        fs::write(&entry, format!("import \"library.rhm\" as saved\n{source}")).unwrap();
        compile_file(&entry).unwrap();
    }
    for source in [
        "saved.first",
        "saved.hidden.first",
        "saved.missing.first(1)",
        "if #false | saved.missing.rest.first | 0",
    ] {
        fs::write(&entry, format!("import \"library.rhm\" as saved\n{source}")).unwrap();
        let error = compile_file(&entry).unwrap_err();
        assert!(
            error.contains("module does not export"),
            "{source}: {error}"
        );
    }
}

#[test]
fn box_property_assignment_validates_exported_receivers_and_replacements() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        temp.0.join("state.rhm"),
        "def shared = Box(1)\ndef private_box = Box(0)\nexport shared",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"state.rhm\"\nstate.shared.value := 2\nstate.shared.value",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for (source, expected) in [
        (
            "import \"state.rhm\"\nstate.private_box.value := 2",
            "module does not export private_box",
        ),
        (
            "import \"state.rhm\"\nstate.shared.value := state.missing",
            "module does not export missing",
        ),
        (
            "import \"state.rhm\"\nwhen #false | state.private_box.value := 2",
            "module does not export private_box",
        ),
    ] {
        fs::write(&entry, source).unwrap();
        let error = modules::load(&entry).err().unwrap();
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn box_namespace_shadow_imports_validate_actual_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "fun value(x): x\nexport value").unwrap();
    fs::write(&entry, "import \"user.rhm\" as Box\nBox.value(1)").unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as Box\nBox.copy(1)",
        "import \"user.rhm\" as Box\nwhen #false | Box.snapshot(1)",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn list_accessors_shadow_imports_validate_actual_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "fun first(x): x\nexport first").unwrap();
    fs::write(&entry, "import \"user.rhm\" as List\nList.first([1])").unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as List\nList.last([1])",
        "import \"user.rhm\" as List\nwhen #false | List.rest([1])",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn list_namespace_operations_validate_imported_shadows_and_nested_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "fun length(x): x\nexport length").unwrap();
    fs::write(&entry, "import \"user.rhm\" as List\nList.length([1])").unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as List\nList.reverse([1])",
        "import \"user.rhm\" as List\nwhen #false | List.slice([1], 0)",
        "import \"user.rhm\" as user\nwhen #false | List.append(user.missing)",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn list_namespace_callbacks_respect_imported_shadows_and_validate_callback_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "fun map(xs, f): xs\nexport map").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as List\nList.map([1], math.abs)",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as List\nList.sort([1])",
        "import \"user.rhm\" as List\nwhen #false | List.find([1], math.abs)",
        "import \"user.rhm\" as user\nwhen #false | List.map([], user.missing)",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn list_builders_validate_shadow_exports_and_actual_constructor_arguments() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "fun iota(n): [n]\nexport iota").unwrap();
    fs::write(&entry, "import \"user.rhm\" as List\nList.iota(1)").unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as List\nList.cons(1, [])",
        "import \"user.rhm\" as List\nwhen #false | List.to_list([])",
        "import \"user.rhm\" as user\nwhen #false | List.cons(1, user.missing)",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn qualified_list_patterns_reject_imported_binding_prefixes_and_validate_empty_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "def empty = []\nexport empty").unwrap();
    fs::write(&entry, "import \"user.rhm\" as List\nList.empty").unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(&entry, "import \"user.rhm\" as List\ndef List.empty = []").unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("unshadowed built-in List prefix"));
    fs::write(temp.0.join("user.rhm"), "def private = []").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as List\nwhen #false | List.empty",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn box_patterns_reject_imported_prefixes_and_check_actual_initializer_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "def cell = Box(1)\nexport cell").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as user\ndef Box(x) = user.cell",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(&entry, "import \"user.rhm\" as Box\ndef Box(x) = 1").unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("unshadowed built-in Box prefix"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | def Box(x) = user.missing",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn nested_pattern_annotations_validate_imported_shadows_and_initializer_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "def item = Box(1)\nexport item").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as user\ndef Box(x :: Int) = user.item\nexport x",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(
        &entry,
        "import \"user.rhm\" as Int\ndef Box(x :: Int) = Box(1)",
    )
    .unwrap();
    assert!(modules::load(&entry).err().unwrap().contains("shadowed"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | def [x :: Int] = user.missing",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn range_patterns_reject_imported_prefixes_and_validate_initializer_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "def bounds = 1..3\nexport bounds").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as user\ndef Range.from_to(a, b) = user.bounds\nexport a",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(
        &entry,
        "import \"user.rhm\" as Range\ndef Range.from(a) = 1..",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("unshadowed built-in Range"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | def Range.from(a) = user.missing",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn range_operator_patterns_allow_imported_range_names_and_validate_initializer_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(temp.0.join("user.rhm"), "def bounds = 1..3\nexport bounds").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Range\ndef a..b = Range.bounds\nexport a",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(
        &entry,
        "import \"user.rhm\" as Range\nwhen #false | def a..b = Range.missing",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn immutable_string_snapshot_names_validate_imported_shadows_and_actual_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        temp.0.join("user.rhm"),
        "fun snapshot(x): x\nexport snapshot",
    )
    .unwrap();
    fs::write(&entry, "import \"user.rhm\" as String\nString.snapshot(1)").unwrap();
    assert!(modules::load(&entry).is_ok());
    for source in [
        "import \"user.rhm\" as String\nwhen #false | String.to_string(1)",
        "import \"user.rhm\" as user\nwhen #false | String.snapshot(user.missing)",
    ] {
        fs::write(&entry, source).unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
}

#[test]
fn text_contracts_validate_imported_annotation_shadows_and_conversion_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("main.rhm");
    fs::write(
        temp.0.join("user.rhm"),
        "fun to_string(x): x\nexport to_string",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as ReadableString\nReadableString.to_string(1)",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for annotation in ["ReadableString", "StringNoNull"] {
        fs::write(
            &entry,
            format!("import \"user.rhm\" as {annotation}\ndef s :: {annotation} = \"a\""),
        )
        .unwrap();
        assert!(modules::load(&entry).err().unwrap().contains("shadowed"));
    }
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | ReadableString.to_string(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn character_categories_validate_shadowed_and_nested_import_paths() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(
        &dependency,
        "fun general_category(x): x\nexport general_category",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Char\nChar.general_category(1)",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for name in [
        "is_graphic",
        "is_titlecase",
        "is_punctuation",
        "is_symbolic",
    ] {
        fs::write(
            &entry,
            format!("import \"user.rhm\" as Char\nwhen #false | Char.{name}(1)"),
        )
        .unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nChar.general_category(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn symbol_kind_constructors_preserve_import_export_checks_and_namespace_shadows() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(
        &dependency,
        "fun uninterned_from_string(x): x\nexport uninterned_from_string",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Symbol\nSymbol.uninterned_from_string(1)",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(
        &entry,
        "import \"user.rhm\" as Symbol\nwhen #false | Symbol.unreadable_from_string(1)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nSymbol.uninterned_from_string(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn generated_symbols_validate_imported_and_shadowed_namespace_exports() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(&dependency, "def gen = Symbol.gen\nexport gen").unwrap();
    fs::write(&entry, "import \"user.rhm\" as Symbol\nSymbol.gen()").unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(&dependency, "def other = 1\nexport other").unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | Symbol.gen(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn character_foldcase_retains_import_path_checks_and_namespace_shadowing() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(&dependency, "def foldcase = Char.foldcase\nexport foldcase").unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Char\nChar.foldcase(Char\"A\")",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    fs::write(&dependency, "def other = 1\nexport other").unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nwhen #false | Char.foldcase(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn character_case_functions_validate_imported_members_and_shadowed_prefixes() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(
        &dependency,
        "def titlecase = Char.titlecase\nexport titlecase",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Char\nChar.titlecase(Char\"a\")",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for name in ["upcase", "downcase"] {
        fs::write(
            &entry,
            format!("import \"user.rhm\" as Char\nwhen #false | Char.{name}(Char\"a\")"),
        )
        .unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nChar.upcase(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn character_grapheme_properties_validate_imported_members_and_shadowed_prefixes() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(
        &dependency,
        "def grapheme_break_property = Char.grapheme_break_property\nexport grapheme_break_property",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as Char\nChar.grapheme_break_property(Char\"a\")",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for name in ["is_extended_pictographic", "grapheme_step"] {
        fs::write(
            &entry,
            format!("import \"user.rhm\" as Char\nwhen #false | Char.{name}(Char\"a\")"),
        )
        .unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nChar.is_extended_pictographic(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}

#[test]
fn string_full_foldcase_validates_imported_members_and_shadowed_prefixes() {
    let temp = build::Temp::new().unwrap();
    let entry = temp.0.join("entry.rhm");
    let dependency = temp.0.join("user.rhm");
    fs::write(
        &dependency,
        "def foldcase = String.foldcase\nexport foldcase",
    )
    .unwrap();
    fs::write(
        &entry,
        "import \"user.rhm\" as String\nString.foldcase(\"a\")",
    )
    .unwrap();
    assert!(modules::load(&entry).is_ok());
    for name in ["upcase", "titlecase"] {
        fs::write(
            &entry,
            format!("import \"user.rhm\" as String\nwhen #false | String.{name}(\"a\")"),
        )
        .unwrap();
        assert!(modules::load(&entry)
            .err()
            .unwrap()
            .contains("module does not export"));
    }
    fs::write(
        &entry,
        "import \"user.rhm\" as user\nString.upcase(user.missing)",
    )
    .unwrap();
    assert!(modules::load(&entry)
        .err()
        .unwrap()
        .contains("module does not export"));
}
