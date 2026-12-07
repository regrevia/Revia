use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use revia_core::{
    bytecode::{BytecodeInstruction, bytecode_artifact_digest, load_bytecode_artifact},
    canonical_json::JsonValue,
    project::parse_json,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const INPUT: &str = "sha256:0000000000000000000000000000000000000000000000000000000000000000";
const SOURCE: &str = include_str!("../../../test/fixtures/result-binding-echo.re");
const EXPECTED_CANONICAL: &str =
    include_str!("../../../test/fixtures/result-binding-echo-canonical.re");

fn fixture() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "revia-wp69-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::SeqCst),
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("echo.re"), SOURCE).unwrap();
    fs::write(root.join("in.txt"), "hello-value\n").unwrap();
    root
}

fn run(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(arguments)
        .output()
        .unwrap()
}

#[test]
fn result_payload_reaches_the_branch_call_and_process_status() {
    let root = fixture();
    let source = root.join("echo.re");
    let output = run(&["execute", source.to_str().unwrap(), INPUT]);
    assert!(output.status.success(), "{output:?}");
    let receipt = String::from_utf8(output.stdout).unwrap();
    assert!(
        receipt.contains("\"program_stdout\":\"hello-value\\n\""),
        "{receipt}"
    );
    assert!(receipt.contains("\"code\":0"), "{receipt}");
    assert!(receipt.contains("\"member\":\"read_file\""), "{receipt}");
    assert!(receipt.contains("\"member\":\"write\""), "{receipt}");

    let checked = run(&["check", source.to_str().unwrap()]);
    assert!(checked.status.success(), "{checked:?}");
    let checked = String::from_utf8(checked.stdout).unwrap();
    assert!(
        checked.contains("re.native-parser-result@0.2.0"),
        "{checked}"
    );
    assert!(checked.contains("\"discarded_values\""), "{checked}");
    assert!(!checked.contains("%text"), "{checked}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn bytecode_02_and_canonical_02_round_trip_preserve_binding_execution() {
    let root = fixture();
    let source = root.join("echo.re");
    let artifact = root.join("echo.rbc");
    let compiled = run(&[
        "compile",
        source.to_str().unwrap(),
        artifact.to_str().unwrap(),
    ]);
    assert!(compiled.status.success(), "{compiled:?}");
    let bytecode = fs::read_to_string(&artifact).unwrap();
    assert!(bytecode.starts_with("re 0.2 bytecode\n"), "{bytecode}");
    assert!(
        bytecode.contains("re.native-bytecode-artifact@0.2.0"),
        "{bytecode}"
    );
    assert!(bytecode.contains("result:ok:%text"), "{bytecode}");
    let mut forged = load_bytecode_artifact(&bytecode).unwrap();
    for instruction in &mut forged.instructions {
        if let BytecodeInstruction::InvokeCapability { arguments, .. } = instruction {
            for argument in arguments {
                if let Some(binding) = &mut argument.result {
                    binding.variant = "err".to_owned();
                }
            }
        }
    }
    assert_eq!(
        bytecode_artifact_digest(&forged).unwrap_err().code,
        "bytecode-result-binding-mismatch"
    );
    let mut wrong_jump = load_bytecode_artifact(&bytecode).unwrap();
    for instruction in &mut wrong_jump.instructions {
        if let BytecodeInstruction::BranchResult { ok, err, .. } = instruction {
            *ok = 4;
            *err = 2;
        }
    }
    assert_eq!(
        bytecode_artifact_digest(&wrong_jump).unwrap_err().code,
        "bytecode-jump-invalid"
    );
    let mut unused_error = load_bytecode_artifact(&bytecode).unwrap();
    for instruction in &mut unused_error.instructions {
        if let BytecodeInstruction::BranchResult { err_binding, .. } = instruction {
            *err_binding = Some("%error".to_owned());
        }
    }
    assert_eq!(
        bytecode_artifact_digest(&unused_error).unwrap_err().code,
        "bytecode-result-binding-unused"
    );

    let canonical = run(&["canonical", source.to_str().unwrap()]);
    assert!(canonical.status.success(), "{canonical:?}");
    let canonical = String::from_utf8(canonical.stdout).unwrap();
    assert_eq!(canonical, EXPECTED_CANONICAL);
    assert!(canonical.starts_with("re 0.2 canonical\n"), "{canonical}");
    assert!(canonical.contains("ok(%text)"), "{canonical}");
    let canonical_path = root.join("canonical.re");
    fs::write(&canonical_path, canonical).unwrap();
    let verified = run(&[
        "verify",
        canonical_path.to_str().unwrap(),
        artifact.to_str().unwrap(),
    ]);
    assert!(verified.status.success(), "{verified:?}");
    let checked = run(&["check", canonical_path.to_str().unwrap()]);
    assert!(checked.status.success(), "{checked:?}");
    let executed = run(&[
        "run",
        canonical_path.to_str().unwrap(),
        artifact.to_str().unwrap(),
        INPUT,
    ]);
    assert!(executed.status.success(), "{executed:?}");
    assert!(
        String::from_utf8(executed.stdout)
            .unwrap()
            .contains("\"program_stdout\":\"hello-value\\n\"")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn binding_type_scope_and_non_result_subjects_fail_closed() {
    let root = fixture();
    let typed = root.join("wrong-type.re");
    fs::write(
        &typed,
        SOURCE
            .replace(
                "ok(%text) => @stdout.write(%text)",
                "ok(_) => process.exit(0)",
            )
            .replace(
                "err(_) => process.exit(1)",
                "err(%error) => @stdout.write(%error)",
            ),
    )
    .unwrap();
    let checked = run(&["execute", typed.to_str().unwrap(), INPUT]);
    assert_eq!(checked.status.code(), Some(65));
    assert!(String::from_utf8_lossy(&checked.stdout).contains("result-binding-type-mismatch"));

    let scoped = root.join("wrong-scope.re");
    fs::write(
        &scoped,
        SOURCE.replace(
            "err(_) => process.exit(1)",
            "err(_) => @stdout.write(%text)",
        ),
    )
    .unwrap();
    let checked = run(&["execute", scoped.to_str().unwrap(), INPUT]);
    assert_eq!(checked.status.code(), Some(65));
    assert!(String::from_utf8_lossy(&checked.stdout).contains("unknown-edge-endpoint"));

    let legacy = SOURCE.replacen("re 0.2 compact", "re 0.1 compact", 1);
    let legacy_path = root.join("legacy-binding.re");
    fs::write(&legacy_path, legacy).unwrap();
    let checked = run(&["execute", legacy_path.to_str().unwrap(), INPUT]);
    assert_eq!(checked.status.code(), Some(65), "{checked:?}");
    assert!(String::from_utf8_lossy(&checked.stdout).contains("unexpected-token"));
    assert!(String::from_utf8_lossy(&checked.stdout).contains("expected\":\"_\""));

    let reserved = root.join("reserved.re");
    fs::write(&reserved, SOURCE.replace("%text", "%uaaaaaa")).unwrap();
    let checked = run(&["execute", reserved.to_str().unwrap(), INPUT]);
    assert_eq!(checked.status.code(), Some(65), "{checked:?}");
    assert!(String::from_utf8_lossy(&checked.stdout).contains("reserved-canonical-label"));

    let plain = root.join("plain.re");
    let registry = root.join("registry.json");
    let policy = root.join("policy.json");
    fs::write(
        &plain,
        r#"re 0.2 compact
unit @plain
cap @strings: revia.strings@0.1.0
fn @main() -> process.status {
  %number = @strings.scalar_count(value: "abc")
  return match %number {
    ok(_) => process.exit(0)
    err(_) => process.exit(1)
  }
}
"#,
    )
    .unwrap();
    fs::write(&registry, r#"{"definitions":[{"identity":"revia.strings","members":{"scalar_count":{"params":[{"name":"value","type":"text.utf8"}],"returns":"number.i64"}},"revision":"0.1.0"}],"schema":"revia.host-schema-definitions@0.1.0"}"#).unwrap();
    fs::write(&policy, r#"{"grants":[{"members":["scalar_count"],"reference":"revia.strings@0.1.0"}],"schema":"revia.capability-policy@0.1.0"}"#).unwrap();
    let checked = run(&[
        "execute",
        "--schema-registry",
        registry.to_str().unwrap(),
        "--capability-policy",
        policy.to_str().unwrap(),
        plain.to_str().unwrap(),
        INPUT,
    ]);
    assert_eq!(checked.status.code(), Some(65));
    assert!(
        String::from_utf8_lossy(&checked.stdout).contains("result-match-subject-not-result"),
        "{checked:?}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn shared_refusal_corpus_has_matching_diagnostics() {
    let corpus = parse_json(include_str!(
        "../../../test/fixtures/result-binding-refusals.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&corpus, "cases") else {
        panic!()
    };
    for case in cases {
        let root = fixture();
        let source = root.join("refusal.re");
        fs::write(&source, text(field(case, "source"))).unwrap();
        let expected = text(field(case, "expected_code"));
        let mut arguments = vec!["execute".to_owned()];
        if let JsonValue::Object(_) = field(case, "registry") {
            let registry = root.join("registry.json");
            let policy = root.join("policy.json");
            fs::write(
                &registry,
                revia_core::canonical_json::canonicalize(field(case, "registry")),
            )
            .unwrap();
            fs::write(
                &policy,
                revia_core::canonical_json::canonicalize(field(case, "policy")),
            )
            .unwrap();
            arguments.extend([
                "--schema-registry".to_owned(),
                registry.to_str().unwrap().to_owned(),
                "--capability-policy".to_owned(),
                policy.to_str().unwrap().to_owned(),
            ]);
        }
        arguments.push(source.to_str().unwrap().to_owned());
        arguments.push(INPUT.to_owned());
        let checked = run(&arguments.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(checked.status.code(), Some(65), "{checked:?}");
        assert!(
            String::from_utf8_lossy(&checked.stdout).contains(expected),
            "{}: {checked:?}",
            text(field(case, "id")),
        );
        fs::remove_dir_all(root).unwrap();
    }
}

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
