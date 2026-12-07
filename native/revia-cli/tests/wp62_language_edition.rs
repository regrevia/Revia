use std::{fs, process::Command};

use revia_core::{canonical_json::JsonValue, parser::parse_source, project::parse_json};

const HELLO: &str = include_str!("../../../examples/hello.re");
const INPUT: &str = "sha256:0000000000000000000000000000000000000000000000000000000000000000";
const GRAPH_REVISION: &str =
    "sha256:fbc879084d06d619f700d640826bebd4e758489171e269d162c57f1c26a19083";

#[test]
fn the_pinned_0_1_hello_keeps_native_parse_and_execution_meaning() {
    parse_source(HELLO, "examples/hello.re").expect("the 0.1 parser edition stays available");
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["execute", "examples/hello.re", INPUT])
        .current_dir(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()
                .unwrap(),
        )
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let receipt = parse_json(&String::from_utf8(output.stdout).unwrap()).unwrap();
    let JsonValue::Object(fields) = &receipt else {
        panic!()
    };
    let field = |name: &str| &fields.iter().find(|(key, _)| key == name).unwrap().1;
    assert_eq!(
        field("graph_revision"),
        &JsonValue::String(GRAPH_REVISION.to_owned())
    );
    assert_eq!(
        field("program_stdout"),
        &JsonValue::String("Hello, World!\n".to_owned())
    );
    assert_eq!(
        field("outcome"),
        &parse_json(r#"{"code":0,"type":"process.status"}"#).unwrap()
    );
}

#[test]
fn an_unimplemented_edition_is_not_reinterpreted_as_0_1() {
    let root = std::env::temp_dir().join(format!("revia-wp62-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    for version in ["1.0", "9.9"] {
        let source = root.join(format!("edition-{version}.re"));
        fs::write(
            &source,
            HELLO.replacen("re 0.1 compact", &format!("re {version} compact"), 1),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_revia"))
            .arg("check")
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(65), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("unsupported-language-version"));
    }
    fs::remove_dir_all(root).unwrap();
}
