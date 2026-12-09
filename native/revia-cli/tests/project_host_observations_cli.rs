use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use revia_core::{
    canonical_json::JsonValue,
    digest::sha256_hex,
    project::{
        NativeExport, NativeInterface, NativeModule, NativePackage, NativeProjectModule,
        parse_json, serialize_project_manifest,
    },
    project_receipt::parse_project_run_receipt,
};

const PROFILE: &str = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const TOOLCHAIN: &str = "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const INPUT: &str = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const CONTRACT: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MODULE: &str = "agent.host.write";
const SOURCE: &str = include_str!("../../../examples/write-check.re");
static TEMP_NONCE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    workspace: PathBuf,
    project: PathBuf,
    cache: PathBuf,
    build: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let nonce = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let workspace = std::env::temp_dir().join(format!(
            "revia-project-host-observations-{label}-{}-{timestamp}-{nonce}",
            std::process::id()
        ));
        let project = workspace.join("project");
        let cache = workspace.join("cache");
        let build = workspace.join("build");
        fs::create_dir_all(project.join("modules")).unwrap();

        let source_digest = format!("sha256:{}", sha256_hex(SOURCE.as_bytes()));
        fs::write(project.join("modules/write.re"), SOURCE).unwrap();
        let package = NativePackage::new(
            "agent.host",
            vec![NativeModule::new(
                MODULE,
                source_digest.clone(),
                NativeInterface::new(
                    MODULE,
                    vec![],
                    vec![NativeExport::function("main", CONTRACT)],
                ),
            )],
        );
        fs::write(
            project.join("project.json"),
            serialize_project_manifest(
                &[NativeProjectModule::new(
                    MODULE,
                    "modules/write.re",
                    source_digest,
                )],
                &package,
            )
            .unwrap(),
        )
        .unwrap();
        Self {
            workspace,
            project,
            cache,
            build,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.workspace.join(name)
    }

    fn project_run(&self, options: &[&str]) -> Output {
        let mut arguments = vec!["project-run"];
        arguments.extend_from_slice(options);
        for argument in [
            self.project.to_str().unwrap(),
            self.cache.to_str().unwrap(),
            self.build.to_str().unwrap(),
            PROFILE,
            TOOLCHAIN,
            MODULE,
            INPUT,
        ] {
            arguments.push(argument);
        }
        cli(&arguments)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

fn cli(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(arguments)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .unwrap()
}

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!("expected object: {value:?}");
    };
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("missing field {name}: {value:?}"))
}

fn string(value: &JsonValue) -> &str {
    let JsonValue::String(value) = value else {
        panic!("expected string: {value:?}");
    };
    value
}

fn digest(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "stderr={} ",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_usage_rejected(arguments: &[&str]) {
    let output = cli(arguments);
    assert_eq!(output.status.code(), Some(64), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Usage: revia"),
        "{output:?}"
    );
}

#[test]
fn host_observations_record_real_write_evidence_and_match_value_receipt() {
    let fixture = Fixture::new("write-evidence");
    let report_path = fixture.path("observations.json");
    let receipt_path = fixture.path("project-receipt.json");
    let run_path = fixture.path("project-run.json");
    let output = fixture.project_run(&[
        "--host-observations",
        report_path.to_str().unwrap(),
        "--print-values",
        "--project-receipt",
        receipt_path.to_str().unwrap(),
    ]);
    assert_success(&output);

    assert_eq!(
        fs::read(fixture.project.join("output.txt")).unwrap(),
        b"A\0B",
        "the real SystemHost must commit the fs.write effect"
    );
    let run = parse_json(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(string(field(&run, "schema")), "re.native-project-run@0.2.0");
    let JsonValue::Array(invocation_values) = field(&run, "invocation_values") else {
        panic!("--print-values must retain invocation_values: {run:?}");
    };
    assert_eq!(invocation_values.len(), 1, "{run:?}");
    assert_eq!(string(field(&invocation_values[0], "type")), "unit");
    assert_eq!(field(&invocation_values[0], "value"), &JsonValue::Null);

    let report_text = fs::read_to_string(&report_path).unwrap();
    let report = parse_json(&report_text).unwrap();
    assert_eq!(
        string(field(&report, "schema")),
        "revia.project-host-observation-report@0.1.0"
    );
    for name in [
        "artifact_digest",
        "graph_revision",
        "input_digest",
        "module",
        "project_digest",
        "project_graph_revision",
        "run_digest",
        "translation_digest",
        "vm_receipt_digest",
    ] {
        assert_eq!(field(&report, name), field(&run, name), "mismatched {name}");
    }
    assert_eq!(string(field(&report, "module")), MODULE);
    assert_eq!(string(field(&report, "input_digest")), INPUT);
    assert_eq!(
        field(&report, "observation_count"),
        &JsonValue::Number("1".into())
    );
    let JsonValue::Array(observations) = field(&report, "observations") else {
        panic!("expected one host observation report array: {report:?}");
    };
    assert_eq!(observations.len(), 1, "{report:?}");
    let observation = &observations[0];
    assert_eq!(
        field(observation, "sequence"),
        &JsonValue::Number("0".into())
    );
    assert_eq!(string(field(observation, "instance")), "@output");
    assert_eq!(string(field(observation, "member")), "write_file");
    assert_eq!(
        string(field(observation, "operation")),
        "fs.write.write_file"
    );
    assert_eq!(string(field(observation, "outcome")), "unit");
    assert_eq!(
        field(observation, "effect_committed"),
        &JsonValue::Bool(true)
    );
    assert_eq!(field(observation, "error"), &JsonValue::Null);
    assert!(!string(field(observation, "invocation_id")).is_empty());
    assert_eq!(
        string(field(observation, "argument_digest")),
        digest(b"output.txt")
    );
    assert_eq!(
        string(field(observation, "payload_digest")),
        digest(b"A\0B")
    );
    assert!(!report_text.contains("output.txt"), "{report_text}");
    assert!(!report_text.contains("hex:410042"), "{report_text}");

    let receipt = parse_project_run_receipt(&fs::read_to_string(&receipt_path).unwrap()).unwrap();
    for (name, receipt_value) in [
        ("project_digest", receipt.project_digest.as_str()),
        ("graph_revision", receipt.graph_revision.as_str()),
        ("input_digest", receipt.input_digest.as_str()),
        ("translation_digest", receipt.translation_digest.as_str()),
        ("vm_receipt_digest", receipt.vm_receipt_digest.as_str()),
        ("run_digest", receipt.run_digest.as_str()),
        ("module", receipt.module.as_str()),
    ] {
        assert_eq!(
            string(field(&report, name)),
            receipt_value,
            "receipt {name}"
        );
    }
    fs::write(&run_path, &output.stdout).unwrap();
    let verified = cli(&[
        "project-run-receipt-verify",
        receipt_path.to_str().unwrap(),
        run_path.to_str().unwrap(),
    ]);
    assert_success(&verified);
}

#[test]
fn host_observations_preserve_default_project_run_bytes() {
    let fixture = Fixture::new("default-envelope");
    let baseline = fixture.project_run(&[]);
    assert_success(&baseline);
    assert_eq!(
        fs::read(fixture.project.join("output.txt")).unwrap(),
        b"A\0B"
    );

    // This write-created file becomes unlisted input on a later project load.
    // Remove only this fixture's effect to obtain the same clean project again.
    fs::remove_file(fixture.project.join("output.txt")).unwrap();

    let report_path = fixture.path("default-observations.json");
    let observed = fixture.project_run(&["--host-observations", report_path.to_str().unwrap()]);
    assert_success(&observed);
    assert_eq!(observed.stdout, baseline.stdout);
    let run = parse_json(std::str::from_utf8(&observed.stdout).unwrap()).unwrap();
    assert_eq!(string(field(&run, "schema")), "re.native-project-run@0.1.0");
    let report = parse_json(&fs::read_to_string(report_path).unwrap()).unwrap();
    assert_eq!(
        string(field(&report, "schema")),
        "revia.project-host-observation-report@0.1.0"
    );
    for name in ["artifact_digest", "graph_revision", "run_digest"] {
        assert_eq!(field(&report, name), field(&run, name));
    }
    assert_eq!(
        fs::read(fixture.project.join("output.txt")).unwrap(),
        b"A\0B"
    );
}

#[test]
fn host_observations_refuse_to_replace_an_existing_report() {
    let fixture = Fixture::new("preserve-report");
    let report_path = fixture.path("preserved-observations.json");
    let arguments = ["--host-observations", report_path.to_str().unwrap()];
    let first = fixture.project_run(&arguments);
    assert_success(&first);
    let saved = fs::read(&report_path).unwrap();
    fs::remove_file(fixture.project.join("output.txt")).unwrap();

    let second = fixture.project_run(&arguments);
    assert_eq!(second.status.code(), Some(65), "{second:?}");
    assert!(second.stdout.is_empty(), "{second:?}");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("output-exists"),
        "{second:?}"
    );
    assert_eq!(fs::read(&report_path).unwrap(), saved);
    assert_eq!(
        fs::read(fixture.project.join("output.txt")).unwrap(),
        b"A\0B"
    );
}

#[test]
fn host_observations_and_receipt_require_distinct_paths_before_effects() {
    let fixture = Fixture::new("distinct-evidence-destinations");
    let shared = fixture.path("shared-evidence.json");
    let output = fixture.project_run(&[
        "--project-receipt",
        shared.to_str().unwrap(),
        "--host-observations",
        shared.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(65), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let failure = parse_json(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(field(&failure, "ok"), &JsonValue::Bool(false));
    assert_eq!(
        string(field(&failure, "schema")),
        "re.native-project-runtime-result@0.1.0"
    );
    let JsonValue::Array(diagnostics) = field(&failure, "diagnostics") else {
        panic!("expected structured project error diagnostics: {failure:?}");
    };
    assert_eq!(diagnostics.len(), 1, "{failure:?}");
    assert_eq!(
        string(field(&diagnostics[0], "code")),
        "native-host-observation-output-conflicts-receipt"
    );
    assert!(!shared.exists());
    assert!(!fixture.project.join("output.txt").exists());
}

#[test]
fn host_observations_usage_and_help_stay_on_project_run() {
    assert_usage_rejected(&["project-run", "--host-observations"]);
    for command in ["project-run-sandbox", "project-execute-plan"] {
        assert_usage_rejected(&[
            command,
            "--host-observations",
            Path::new("unsupported-observations.json").to_str().unwrap(),
        ]);
    }

    let help = cli(&["project-run", "--help"]);
    assert_success(&help);
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("--host-observations"),
        "{}",
        String::from_utf8_lossy(&help.stdout)
    );
}
