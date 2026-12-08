//! Issue #63: precise bridge causes are opt-in failure evidence.
//!
//! The default `native-vm-capability-failed` result stays byte-identical.
//! `--failure-details` adds the already-known bridge kind and code without
//! inventing a replacement for the stable coarse diagnostic.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const INPUT: &str = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const SOURCE: &str = r#"re 0.1 compact
unit @declared
cap @strings: revia.strings@0.1.0
fn @main() -> process.status {
  %r = @strings.concat(left: "ab", right: "cd")
  return match %r {
    ok(_) => process.exit(0)
    err(_) => process.exit(1)
  }
}
"#;
const POLICY: &str = r#"{"grants":[{"members":["scalar_count"],"reference":"revia.strings@0.1.0"}],"schema":"revia.capability-policy@0.1.0"}"#;
const REGISTRY: &str = r#"{"definitions":[{"identity":"revia.strings","members":{"concat":{"errors":["output_limit"],"params":[{"name":"left","type":"text.utf8"},{"name":"right","type":"text.utf8"}],"returns":"result<text.utf8, text.error>"},"scalar_count":{"params":[{"name":"value","type":"text.utf8"}],"returns":"number.i64"}},"revision":"0.1.0"}],"schema":"revia.host-schema-definitions@0.1.0"}"#;

fn fixture(registry: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "revia-issue63-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        TEMP_COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("declared.re"), SOURCE).unwrap();
    fs::write(root.join("registry.json"), registry).unwrap();
    fs::write(root.join("policy.json"), POLICY).unwrap();
    root
}

fn execute(root: &Path, details: bool) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_revia"));
    command
        .arg("execute")
        .arg("--schema-registry")
        .arg(root.join("registry.json"))
        .arg("--capability-policy")
        .arg(root.join("policy.json"));
    if details {
        command.arg("--failure-details");
    }
    command
        .arg(root.join("declared.re"))
        .arg(INPUT)
        .output()
        .unwrap()
}

#[test]
fn policy_denial_is_precise_only_when_requested() {
    let root = fixture(REGISTRY);
    let legacy = execute(&root, false);
    assert_eq!(legacy.status.code(), Some(65));
    assert!(legacy.stdout.is_empty());
    assert_eq!(
        String::from_utf8(legacy.stderr).unwrap(),
        "{\"diagnostics\":[{\"code\":\"native-vm-capability-failed\"}],\"ok\":false,\"schema\":\"re.native-host-execution-result@0.1.0\"}\n"
    );

    let detailed = execute(&root, true);
    assert_eq!(detailed.status.code(), Some(65));
    assert!(detailed.stdout.is_empty());
    let stderr = String::from_utf8(detailed.stderr).unwrap();
    assert!(
        stderr.contains("\"code\":\"native-vm-capability-failed\""),
        "{stderr}"
    );
    assert!(
        stderr.contains("\"schema\":\"re.native-host-execution-result@0.3.0\""),
        "{stderr}"
    );
    assert!(stderr.contains("\"kind\":\"check-failure\""), "{stderr}");
    assert!(
        stderr.contains("native-host-bridge-capability-denied:@strings.concat"),
        "{stderr}"
    );
    assert!(!stderr.contains("receipt_digest"), "{stderr}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_host_shape_fault_has_a_different_kind_and_code() {
    // The registry says concat returns an integer; the real adapter returns
    // text. This is a reachable host fault, not a policy denial.
    let root = fixture(
        &REGISTRY
            .replace("result<text.utf8, text.error>", "number.i64")
            .replace("\"errors\":[\"output_limit\"],", ""),
    );
    fs::write(
        root.join("policy.json"),
        POLICY.replace("scalar_count", "concat"),
    )
    .unwrap();
    let detailed = execute(&root, true);
    assert_eq!(detailed.status.code(), Some(65));
    assert!(detailed.stdout.is_empty());
    let stderr = String::from_utf8(detailed.stderr).unwrap();
    assert!(stderr.contains("\"kind\":\"host-fault\""), "{stderr}");
    assert!(
        stderr.contains("native-host-return-type-mismatch"),
        "{stderr}"
    );
    assert!(!stderr.contains("capability-denied"), "{stderr}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_unknown_declared_member_is_distinguished_from_adapters_and_host_faults() {
    let registry = r#"{"definitions":[{"identity":"demo.echo","members":{"say":{"params":[],"returns":"result<text.utf8, text.error>"}},"revision":"0.1.0"}],"schema":"revia.host-schema-definitions@0.1.0"}"#;
    let source = SOURCE
        .replace("revia.strings", "demo.echo")
        .replace("@strings", "@echo")
        .replace("@echo.concat(left: \"ab\", right: \"cd\")", "@echo.say()");
    let root = fixture(registry);
    fs::write(root.join("declared.re"), source).unwrap();
    fs::write(
        root.join("policy.json"),
        POLICY
            .replace("revia.strings", "demo.echo")
            .replace("scalar_count", "say"),
    )
    .unwrap();
    let expected = "native-host-capability-policy-not-served:demo.echo@0.1.0.say";

    let legacy = execute(&root, false);
    assert_eq!(legacy.status.code(), Some(65));
    assert!(legacy.stdout.is_empty());
    assert_eq!(
        String::from_utf8(legacy.stderr).unwrap(),
        format!(
            "{{\"diagnostics\":[{{\"code\":\"{expected}\"}}],\"ok\":false,\"schema\":\"re.native-host-execution-result@0.1.0\"}}\n"
        ),
    );
    let detailed = execute(&root, true);
    assert_eq!(detailed.status.code(), Some(65));
    assert!(detailed.stdout.is_empty());
    let stderr = String::from_utf8(detailed.stderr).unwrap();
    assert!(
        stderr.contains("\"schema\":\"re.native-host-execution-result@0.3.0\""),
        "{stderr}"
    );
    assert!(stderr.contains("\"kind\":\"check-failure\""), "{stderr}");
    assert!(stderr.contains(expected), "{stderr}");
    assert!(
        !stderr.contains("native-host-bridge-capability-denied"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("native-host-return-type-mismatch"),
        "{stderr}"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn compiled_run_has_the_same_detailed_failure_and_success_is_unchanged() {
    let root = fixture(REGISTRY);
    let binary = env!("CARGO_BIN_EXE_revia");
    let artifact = root.join("declared.rebc");
    let compiled = Command::new(binary)
        .args(["compile", "--schema-registry"])
        .arg(root.join("registry.json"))
        .arg(root.join("declared.re"))
        .arg(&artifact)
        .output()
        .unwrap();
    assert_eq!(compiled.status.code(), Some(0));
    let executed = execute(&root, true);
    let run = Command::new(binary)
        .args(["run", "--failure-details", "--schema-registry"])
        .arg(root.join("registry.json"))
        .args(["--capability-policy"])
        .arg(root.join("policy.json"))
        .arg(root.join("declared.re"))
        .arg(&artifact)
        .arg(INPUT)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(65));
    assert!(run.stdout.is_empty());
    assert_eq!(run.stderr, executed.stderr);

    fs::write(
        root.join("policy.json"),
        POLICY.replace("scalar_count", "concat"),
    )
    .unwrap();
    let mut success_outputs = Vec::new();
    for details in [false, true] {
        let succeeded = execute(&root, details);
        assert_eq!(succeeded.status.code(), Some(0));
        assert!(succeeded.stderr.is_empty());
        let output = String::from_utf8(succeeded.stdout).unwrap();
        assert!(output.contains("re.native-host-execution-result@0.1.0"));
        assert!(output.contains("receipt_digest"));
        assert!(!output.contains("failure"));
        success_outputs.push(output);
    }
    assert_eq!(success_outputs[0], success_outputs[1]);
    fs::remove_dir_all(root).unwrap();
}
