use std::{fs, process::Command};

use revia_core::{
    canonical_json::JsonValue,
    definition_identity::{
        builtin_definition_registry, definition_catalog, definition_digest,
        resolve_definition_by_digest, schema_definition_digest,
    },
    graph::{
        check_graph, check_graph_with_declared_schemas, load_canonical_graph, parse_compact_graph,
        serialize_canonical_graph,
    },
    host_schema_registry::parse_registry,
    project::parse_json,
};

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

fn text(value: &JsonValue) -> &str {
    let JsonValue::String(value) = value else {
        panic!()
    };
    value
}

#[test]
fn native_definition_digest_matches_the_shared_node_corpus() {
    let fixture = parse_json(include_str!(
        "../../../test/fixtures/definition-identity-native.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&fixture, "cases") else {
        panic!()
    };
    let registry = builtin_definition_registry().unwrap();
    assert_eq!(
        schema_definition_digest(registry.get("process.stdout@0.1.0").unwrap()).unwrap(),
        "sha256:0ffb5c0120ab1deb3a6d9a336139937df364aa6e435f00f428fcfd328fc2ed55",
    );
    let mut digests = Vec::new();
    for case in cases {
        let source = text(field(case, "source"));
        let graph = if source.starts_with("re 0.1 canonical\n")
            || source.starts_with("re 0.2 canonical\n")
        {
            load_canonical_graph(source).unwrap()
        } else {
            let parsed = parse_compact_graph(source, case_name(case));
            assert!(parsed.is_ok(), "{}: {parsed:?}", case_name(case));
            let checked = check_graph(parsed.unwrap());
            assert!(checked.is_ok(), "{}: {checked:?}", case_name(case));
            checked.unwrap()
        };
        let identities = definition_catalog(&graph, &registry).unwrap();
        assert_eq!(identities.len(), 1);
        assert_eq!(&identities[0].digest, text(field(case, "digest")));
        assert_eq!(&identities[0].name, "@main");
        if text(field(case, "id")) == "hello" {
            let resolved =
                resolve_definition_by_digest(&graph, text(field(case, "digest")), &registry)
                    .unwrap();
            assert_eq!(resolved.len(), 1);
            assert_eq!(resolved[0].name, "@main");
            assert_eq!(
                resolve_definition_by_digest(
                    &graph,
                    &format!("sha256:{}", "0".repeat(64)),
                    &registry
                )
                .unwrap_err()
                .code,
                "definition-not-found",
            );
            assert_eq!(
                resolve_definition_by_digest(&graph, "not-a-digest", &registry)
                    .unwrap_err()
                    .code,
                "invalid-definition-digest",
            );
        }
        digests.push((text(field(case, "id")), identities[0].digest.clone()));
    }
    assert_eq!(digests[2].1, digests[3].1);
    assert_eq!(digests[4].1, digests[5].1);
}

#[test]
fn native_cli_accepts_result_binding_edition() {
    let source = format!(
        "{}/../../test/fixtures/result-binding-echo.re",
        env!("CARGO_MANIFEST_DIR")
    );
    let expected = "sha256:02081afb42b53940632cb02643629ada1629bbd0197ddcb6bf9cccae09e60749";
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition", &source])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    assert_eq!(text(field(&definitions[0], "digest")), expected);
    let canonical = format!(
        "{}/../../test/fixtures/result-binding-echo-canonical.re",
        env!("CARGO_MANIFEST_DIR")
    );
    let canonical_output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition", &canonical])
        .output()
        .unwrap();
    assert!(canonical_output.status.success(), "{canonical_output:?}");
    let canonical_body = parse_json(&String::from_utf8(canonical_output.stdout).unwrap()).unwrap();
    let JsonValue::Array(canonical_definitions) = field(&canonical_body, "definitions") else {
        panic!()
    };
    assert_eq!(text(field(&canonical_definitions[0], "digest")), expected);
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition-resolve", "--digest", expected, &source])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    assert_eq!(text(field(&definitions[0], "name")), "@main");
    assert_eq!(
        text(field(field(&definitions[0], "function"), "name")),
        "@main"
    );
}

#[test]
fn std_intrinsic_rejects_invalid_input_and_preserves_matching_canonical_identity() {
    let fixture = parse_json(include_str!(
        "../../../test/fixtures/definition-identity-native.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&fixture, "cases") else {
        panic!()
    };
    let get = |id: &str| {
        cases
            .iter()
            .find(|case| text(field(case, "id")) == id)
            .unwrap()
    };
    let case = get("std-bytes-decode");
    let canonical = get("std-bytes-decode-canonical");
    let registry = builtin_definition_registry().unwrap();
    let graph = check_graph(parse_compact_graph(text(field(case, "source")), "decode.re").unwrap())
        .unwrap();
    let path = std::env::temp_dir().join(format!("revia-wp66-std-cli-{}.re", std::process::id()));
    std::fs::write(&path, text(field(case, "source"))).unwrap();
    let outputs = ["check", "graph-check", "definition"].map(|command| {
        Command::new(env!("CARGO_BIN_EXE_revia"))
            .arg(command)
            .arg(&path)
            .output()
            .unwrap()
    });
    std::fs::remove_file(path).unwrap();
    for (command, output) in ["check", "graph-check", "definition"].iter().zip(&outputs) {
        assert!(output.status.success(), "{command}: {output:?}");
    }
    assert!(String::from_utf8_lossy(&outputs[2].stdout).contains(text(field(case, "digest"))));
    assert_eq!(
        definition_catalog(&graph, &registry).unwrap()[0].digest,
        definition_catalog(
            &load_canonical_graph(text(field(canonical, "source"))).unwrap(),
            &registry
        )
        .unwrap()[0]
            .digest,
    );
    let invalid = text(field(case, "source")).replace("hex:410042", "not-hex");
    assert_eq!(
        parse_compact_graph(&invalid, "invalid.re")
            .unwrap_err()
            .code,
        "invalid-bytes-literal"
    );
    let unknown = text(field(case, "source")).replace(
        "std.bytes.decode_utf8(value:",
        "std.bytes.not_an_intrinsic(value:",
    );
    assert_eq!(
        parse_compact_graph(&unknown, "unknown.re")
            .unwrap_err()
            .code,
        "invalid-call-target"
    );
}

#[test]
fn native_identity_ignores_module_capability_function_and_uid_metadata() {
    let source = include_str!("../../../examples/hello.re")
        .replace("unit @hello", "unit @another_module")
        .replace("@stdout", "@output");
    let mut graph = check_graph(parse_compact_graph(&source, "renamed.re").unwrap()).unwrap();
    graph.functions[0].name = "@renamed".to_owned();
    let registry = builtin_definition_registry().unwrap();
    let expected = "sha256:c08c849868f6bd507523a8c6ad78a36ea2929b645850ac51c839c78fae5d69b2";
    assert_eq!(
        definition_digest(&graph.functions[0], &graph, &registry).unwrap(),
        expected,
    );
    let mut copies = graph.clone();
    let mut another = graph.functions[0].clone();
    another.name = "@another".to_owned();
    copies.functions.push(another);
    let resolved = resolve_definition_by_digest(&copies, expected, &registry).unwrap();
    assert_eq!(resolved.len(), 2);
    assert_eq!(resolved[0].name, "@another");
    assert_eq!(resolved[1].name, "@renamed");
    for statement in &mut copies.functions[0].statements {
        if let revia_core::graph::Statement::Return { value, .. } = statement {
            for branch in &mut value.branches {
                if let revia_core::graph::Target::PureOperation {
                    schema_reference, ..
                } = &mut branch.value.target
                {
                    *schema_reference = "process.exit@9.9.9".to_owned();
                }
            }
        }
    }
    assert_eq!(
        definition_digest(&copies.functions[0], &copies, &registry).unwrap(),
        expected,
    );
}

#[test]
fn native_definition_cli_emits_catalog_resolution_and_structured_failures() {
    let hello = format!("{}/../../examples/hello.re", env!("CARGO_MANIFEST_DIR"));
    let expected = "sha256:c08c849868f6bd507523a8c6ad78a36ea2929b645850ac51c839c78fae5d69b2";
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition", &hello])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let catalog = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(
        text(field(&catalog, "schema")),
        "re.definition-catalog-result@0.1.0"
    );
    let JsonValue::Array(definitions) = field(&catalog, "definitions") else {
        panic!()
    };
    assert_eq!(text(field(&definitions[0], "digest")), expected);

    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition-resolve", "--digest", expected, &hello])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let resolved = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&resolved, "definitions") else {
        panic!()
    };
    assert_eq!(text(field(&definitions[0], "name")), "@main");
    assert_eq!(
        text(field(field(&definitions[0], "function"), "name")),
        "@main"
    );

    let write = format!(
        "{}/../../examples/write-check.re",
        env!("CARGO_MANIFEST_DIR")
    );
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "definition-resolve",
            "--digest",
            "sha256:9dbb40a34da059681c732b52cd6964b67e4c4811c50da78d9f01f55983d1e8d1",
            &write,
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    let function = field(&definitions[0], "function");
    assert_eq!(
        field(field(function, "location"), "line"),
        &JsonValue::Number("8".to_owned())
    );
    let JsonValue::Array(statements) = field(function, "statements") else {
        panic!()
    };
    let call = field(&statements[0], "value");
    assert_eq!(
        field(field(call, "location"), "line"),
        &JsonValue::Number("9".to_owned())
    );
    let JsonValue::Array(arguments) = field(call, "arguments") else {
        panic!()
    };
    assert_eq!(text(field(&arguments[0], "name")), "path");
    assert_eq!(text(field(&arguments[1], "name")), "data");
    assert_eq!(
        field(field(&arguments[0], "location"), "line"),
        &JsonValue::Number("9".to_owned())
    );

    for (digest, code) in [
        ("not-a-digest", "invalid-definition-digest"),
        (
            &format!("sha256:{}", "0".repeat(64)),
            "definition-not-found",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_revia"))
            .args(["definition-resolve", "--digest", digest, &hello])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(65));
        let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
        assert_eq!(
            text(field(&body, "schema")),
            "re.definition-resolution-result@0.1.0"
        );
        let JsonValue::Array(diagnostics) = field(&body, "diagnostics") else {
            panic!()
        };
        assert_eq!(text(field(&diagnostics[0], "code")), code);
    }

    let root = std::env::temp_dir().join(format!("revia-wp66-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let missing = root.join("missing.re");
    for command in ["definition", "definition-resolve"] {
        let output = if command == "definition" {
            Command::new(env!("CARGO_BIN_EXE_revia"))
                .args([command, missing.to_str().unwrap()])
                .output()
                .unwrap()
        } else {
            Command::new(env!("CARGO_BIN_EXE_revia"))
                .args([command, "--digest", expected, missing.to_str().unwrap()])
                .output()
                .unwrap()
        };
        assert_eq!(output.status.code(), Some(65));
        let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
        let JsonValue::Array(diagnostics) = field(&body, "diagnostics") else {
            panic!()
        };
        assert_eq!(
            text(field(&diagnostics[0], "code")),
            "input-file-unreadable"
        );
    }
    let invalid = root.join("invalid.re");
    fs::write(&invalid, [0xff]).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition", invalid.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(65));
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(field(&body, "ok"), &JsonValue::Bool(false));
    let JsonValue::Array(diagnostics) = field(&body, "diagnostics") else {
        panic!()
    };
    assert_eq!(text(field(&diagnostics[0], "code")), "invalid-utf8-source");
    assert_eq!(
        field(&diagnostics[0], "byte_offset"),
        &JsonValue::Number("0".to_owned())
    );
    assert_eq!(
        field(&diagnostics[0], "line"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(&diagnostics[0], "column"),
        &JsonValue::Number("1".to_owned())
    );

    let unknown = root.join("unknown.re");
    fs::write(
        &unknown,
        include_str!("../../../examples/hello.re")
            .replace("process.stdout@0.1.0", "process.stdout@9.9.9"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["definition", unknown.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(65));
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(text(field(&body, "schema")), "re.check-result@0.1.0");
    let JsonValue::Array(diagnostics) = field(&body, "diagnostics") else {
        panic!()
    };
    assert_eq!(
        text(field(&diagnostics[0], "code")),
        "missing-schema-revision"
    );
    let fixture = parse_json(include_str!(
        "../../../test/fixtures/definition-identity-native.json"
    ))
    .unwrap();
    let declared = field(&fixture, "declared_case");
    let declared_source = root.join("declared.re");
    let declared_registry = root.join("declared-registry.json");
    fs::write(&declared_source, text(field(declared, "source"))).unwrap();
    fs::write(
        &declared_registry,
        revia_core::canonical_json::canonicalize(field(declared, "registry")),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "definition",
            "--schema-registry",
            declared_registry.to_str().unwrap(),
            declared_source.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    assert_eq!(
        text(field(&definitions[0], "digest")),
        text(field(declared, "digest")),
    );

    let registry_text = revia_core::canonical_json::canonicalize(field(declared, "registry"));
    let declarations = parse_registry(&registry_text).unwrap();
    let graph = check_graph_with_declared_schemas(
        parse_compact_graph(text(field(declared, "source")), "declared.re").unwrap(),
        &declarations,
    )
    .unwrap();
    let canonical_source = root.join("declared-canonical.re");
    fs::write(
        &canonical_source,
        serialize_canonical_graph(&graph).unwrap(),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "definition",
            "--schema-registry",
            declared_registry.to_str().unwrap(),
            canonical_source.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    assert_eq!(
        text(field(&definitions[0], "digest")),
        text(field(declared, "digest")),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "definition-resolve",
            "--schema-registry",
            declared_registry.to_str().unwrap(),
            "--digest",
            text(field(declared, "digest")),
            canonical_source.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let body = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Array(definitions) = field(&body, "definitions") else {
        panic!()
    };
    let function = field(&definitions[0], "function");
    let JsonValue::Array(statements) = field(function, "statements") else {
        panic!()
    };
    let call = field(&statements[0], "value");
    assert_eq!(
        field(field(call, "location"), "line"),
        &JsonValue::Number("8".to_owned())
    );
    let JsonValue::Array(arguments) = field(call, "arguments") else {
        panic!()
    };
    assert_eq!(
        field(field(&arguments[0], "location"), "line"),
        &JsonValue::Number("8".to_owned())
    );
    fs::remove_dir_all(root).unwrap();
}

fn case_name(value: &JsonValue) -> &str {
    text(field(value, "id"))
}
