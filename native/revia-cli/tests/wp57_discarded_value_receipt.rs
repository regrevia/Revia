//! Issue #57: successful checks disclose values the wildcard cannot carry.
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);
const INPUT: &str = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const CLOCK: &str = r#"re 0.1 compact
unit @agent_clock
cap @clock: revia.clock@0.1.0
fn @main() -> process.status {
  %report = @clock.monotonic_nanos()
  return match %report {
    ok(_) => process.exit(0)
    err(_) => process.exit(3)
  }
}
"#;
const REGISTRY: &str = r#"{"schema":"revia.host-schema-definitions@0.1.0","definitions":[{"identity":"revia.clock","revision":"0.1.0","members":{"monotonic_nanos":{"params":[],"returns":"number.i64"}}}]}"#;
const POLICY: &str = r#"{"grants":[{"reference":"revia.clock@0.1.0","members":["monotonic_nanos"]}],"schema":"revia.capability-policy@0.1.0"}"#;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(args: &[&str]) -> String {
    let output = run(args);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn root() -> PathBuf {
    std::env::temp_dir().join(format!(
        "revia-issue57-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ))
}

#[test]
fn compact_receipt_names_each_discarded_branch_value() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/agent-args-policy.re");
    let output = stdout(&["check", path.to_str().unwrap()]);
    assert!(
        output.contains("\"schema\":\"re.native-parser-result@0.2.0\""),
        "{output}"
    );
    assert!(output.contains("\"capability_count\":1"), "{output}");
    assert!(output.contains("\"statement_count\":2"), "{output}");
    assert!(output.contains("\"token_count\":43"), "{output}");
    assert!(output.contains("\"ok\":true"), "{output}");
    assert!(output.contains("{\"binding\":\"%arguments\",\"branch\":\"ok\",\"carried\":false,\"line\":11,\"statement\":2,\"value_type\":\"list<text.utf8>\"}"), "{output}");
    assert!(output.contains("{\"binding\":\"%arguments\",\"branch\":\"err\",\"carried\":false,\"line\":11,\"statement\":2,\"value_type\":\"process.args_error\"}"), "{output}");
}

#[test]
fn plain_number_is_explicit_without_inventing_an_error_value() {
    let root = root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("clock.re");
    let registry = root.join("registry.json");
    let policy = root.join("policy.json");
    let artifact = root.join("clock.rebc");
    fs::write(&source, CLOCK).unwrap();
    fs::write(&registry, REGISTRY).unwrap();
    fs::write(&policy, POLICY).unwrap();

    let output = stdout(&[
        "check",
        "--schema-registry",
        registry.to_str().unwrap(),
        source.to_str().unwrap(),
    ]);
    assert!(output.contains("\"branch\":\"ok\",\"carried\":false,\"line\":6,\"statement\":2,\"value_type\":\"number.i64\""), "{output}");
    assert!(!output.contains("\"branch\":\"err\""), "{output}");

    // The new check evidence does not turn the scheduled grammar into a value
    // binding or alter the existing compile/execute behavior.
    assert!(
        run(&[
            "compile",
            "--schema-registry",
            registry.to_str().unwrap(),
            source.to_str().unwrap(),
            artifact.to_str().unwrap(),
        ])
        .status
        .success()
    );
    let executed = run(&[
        "execute",
        "--schema-registry",
        registry.to_str().unwrap(),
        "--capability-policy",
        policy.to_str().unwrap(),
        source.to_str().unwrap(),
        INPUT,
    ]);
    assert_eq!(executed.status.code(), Some(0), "{executed:?}");
    assert!(
        String::from_utf8_lossy(&executed.stdout)
            .contains("\"outcome\":{\"code\":0,\"type\":\"process.status\"}")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn canonical_receipt_keeps_source_lines_and_empty_receipts_are_explicit() {
    let canonical =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/golden/canonical-args-check.re");
    let output = stdout(&["check", canonical.to_str().unwrap()]);
    assert!(output.contains("\"branch\":\"ok\",\"carried\":false,\"line\":8,\"statement\":2,\"value_type\":\"list<text.utf8>\""), "{output}");
    assert!(output.contains("\"branch\":\"err\",\"carried\":false,\"line\":8,\"statement\":2,\"value_type\":\"process.args_error\""), "{output}");

    let root = root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("empty.re");
    fs::write(
        &source,
        "re 0.1 compact\nunit @empty\nfn @main() -> process.status {\n}\n",
    )
    .unwrap();
    let empty = stdout(&["check", source.to_str().unwrap()]);
    assert!(empty.contains("\"discarded_values\":[]"), "{empty}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn duplicate_instances_cannot_reassign_the_return_type() {
    let root = root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("duplicate.re");
    fs::write(
        &source,
        r#"re 0.1 compact
unit @duplicate
cap @x: process.stdout@0.1.0
cap @x: process.args@0.1.0
fn @main() -> process.status {
  %result = @x.read()
  return match %result {
    ok(_) => process.exit(0)
    err(_) => process.exit(3)
  }
}
"#,
    )
    .unwrap();
    let output = stdout(&["check", source.to_str().unwrap()]);
    assert!(output.contains("\"value_type\":\"unresolved\""), "{output}");
    assert!(!output.contains("list<text.utf8>"), "{output}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wildcard_rejection_stays_on_the_old_diagnostic_envelope() {
    let root = root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("binding.re");
    let hello = include_str!("../../../examples/hello.re").replace("ok(_)", "ok(%data)");
    fs::write(&source, hello).unwrap();
    let output = run(&["check", source.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(65));
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.contains("\"schema\":\"re.native-parser-result@0.1.0\""),
        "{output}"
    );
    assert!(output.contains("\"expected\":\"_\""), "{output}");
    fs::remove_dir_all(root).unwrap();
}
