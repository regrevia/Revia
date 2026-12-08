use revia_core::{
    canonical_json::{JsonValue, canonicalize},
    project::parse_json,
};
use std::{fs, path::PathBuf, process::Command};

fn json(value: &JsonValue) -> &[(String, JsonValue)] {
    let JsonValue::Object(fields) = value else {
        panic!("expected an object")
    };
    fields
}

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    json(value)
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn text(value: &JsonValue) -> &str {
    let JsonValue::String(value) = value else {
        panic!("expected a string")
    };
    value
}

fn check(corpus_root: &PathBuf, name: &str, source: &JsonValue) -> std::process::Output {
    let path = corpus_root.join(format!("{name}.json"));
    fs::write(&path, canonicalize(source)).unwrap();
    Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("check")
        .arg(path)
        .current_dir(corpus_root)
        .output()
        .unwrap()
}

fn output_json(output: &std::process::Output) -> JsonValue {
    parse_json(std::str::from_utf8(&output.stdout).unwrap()).unwrap()
}

fn root(case: &JsonValue) -> JsonValue {
    JsonValue::Object(vec![
        (
            "schema".to_owned(),
            JsonValue::String("revia.resource-handle-corpus@0.1.0".to_owned()),
        ),
        ("cases".to_owned(), JsonValue::Array(vec![case.clone()])),
    ])
}

#[test]
fn native_check_executes_the_entire_committed_resource_handle_corpus() {
    let corpus = parse_json(include_str!(
        "../../../test/fixtures/resource-handle-corpus.json"
    ))
    .unwrap();
    let work = std::env::temp_dir().join(format!("revia-wp61-cli-corpus-{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let output = check(&work, "all", &corpus);
    assert_eq!(
        output.status.code(),
        Some(65),
        "refusal corpus must exit 65"
    );
    let result = output_json(&output);
    assert_eq!(field(&result, "ok"), &JsonValue::Bool(false));
    let JsonValue::Array(diagnostics) = field(&result, "diagnostics") else {
        panic!("diagnostics must be an array")
    };
    assert_eq!(diagnostics.len(), 6, "{:?}", field(&result, "diagnostics"));
    assert_eq!(
        field(&result, "accepted"),
        &JsonValue::Number("3".to_owned())
    );
    assert_eq!(
        field(&result, "rejected"),
        &JsonValue::Number("6".to_owned())
    );
    assert_eq!(
        field(&result, "checked"),
        &JsonValue::Number("9".to_owned())
    );
    assert_eq!(
        field(&result, "schema"),
        &JsonValue::String("re.resource-handle-check-result@0.1.0".to_owned())
    );
    let JsonValue::Array(cases) = field(&corpus, "cases") else {
        panic!("corpus cases must be an array")
    };
    let mut accepted = 0;
    for case in cases {
        let id = text(field(case, "id"));
        let expected = field(case, "expected");
        if json(expected)
            .iter()
            .any(|(name, value)| name == "ok" && matches!(value, JsonValue::Bool(true)))
        {
            let output = check(&work, id, &root(case));
            assert!(
                output.status.success(),
                "{id}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let result = output_json(&output);
            assert_eq!(field(&result, "ok"), &JsonValue::Bool(true), "{id}");
            assert_eq!(
                field(&result, "accepted"),
                &JsonValue::Number("1".to_owned()),
                "{id}"
            );
            assert_eq!(
                field(&result, "diagnostics"),
                &JsonValue::Array(vec![]),
                "{id}"
            );
            accepted += 1;
            continue;
        }
        let code = text(field(expected, "code"));
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| {
                text(field(diagnostic, "code")) == code && text(field(diagnostic, "case")) == id
            })
            .unwrap_or_else(|| panic!("missing {id} diagnostic: {code}"));
        for (name, expected) in json(field(expected, "details")) {
            assert_eq!(field(diagnostic, name), expected, "{id}: {name}");
        }
        let output = check(&work, id, &root(case));
        assert_eq!(output.status.code(), Some(65), "{id}");
    }
    assert_eq!(accepted, 3);
    fs::remove_dir_all(work).unwrap();
}

#[test]
fn ordinary_compact_checks_do_not_change_into_a_corpus_probe() {
    let work = std::env::temp_dir().join(format!("revia-wp61-cli-normal-{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let source = parse_json(&format!(
        "{{\"schema\":{}, \"cases\": []}}",
        "\"unrelated-contract\""
    ))
    .unwrap();
    let output = check(&work, "unrelated", &source);
    let result = output_json(&output);
    assert_eq!(output.status.code(), Some(65));
    assert_eq!(
        field(&result, "schema"),
        &JsonValue::String("re.native-parser-result@0.1.0".to_owned())
    );

    let good = JsonValue::String(include_str!("../../../examples/hello.re").to_owned());
    let path = work.join("hello.re");
    fs::write(&path, text(&good)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("check")
        .arg(path)
        .output()
        .unwrap();
    let result = output_json(&output);
    assert!(output.status.success());
    assert_eq!(
        field(&result, "schema"),
        &JsonValue::String("re.native-parser-result@0.2.0".to_owned())
    );
    let JsonValue::Array(discarded) = field(&result, "discarded_values") else {
        panic!("expected discarded value records")
    };
    assert_eq!(discarded.len(), 2);
    for (index, record) in discarded.iter().enumerate() {
        assert_eq!(text(field(record, "branch")), ["ok", "err"][index]);
        assert_eq!(field(record, "carried"), &JsonValue::Bool(false));
        assert_eq!(field(record, "line"), &JsonValue::Number("10".to_owned()));
        assert_eq!(
            field(record, "statement"),
            &JsonValue::Number("2".to_owned())
        );
        assert_eq!(
            field(record, "value_type"),
            &JsonValue::String(["unit", "io.write_error"][index].to_owned(),)
        );
    }
    fs::remove_dir_all(work).unwrap();
}
