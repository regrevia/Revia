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
};

const PROFILE: &str = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const TOOLCHAIN: &str = "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const INPUT: &str = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const CONTRACT: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MODULE: &str = "project.sandbox.replay";
const SOURCE: &str = include_str!("../../../examples/write-check.re");
const READ_SOURCE: &str = include_str!("../../../examples/read-check.re");
const RUN_IDENTITIES: [&str; 13] = [
    "artifact_digest",
    "build_key",
    "build_manifest_digest",
    "graph_revision",
    "input_digest",
    "module",
    "module_artifact_digest",
    "project_digest",
    "project_graph_revision",
    "run_digest",
    "toolchain_digest",
    "translation_digest",
    "vm_receipt_digest",
];
static TEMP_NONCE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    workspace: PathBuf,
    project: PathBuf,
    cache: PathBuf,
    build: PathBuf,
    sandbox: PathBuf,
}

impl Fixture {
    fn new(label: &str, source: &str) -> Self {
        let workspace = temp_root(label);
        let project = workspace.join("project");
        let cache = workspace.join("cache");
        let build = workspace.join("build");
        let sandbox = workspace.join("sandbox");
        fs::create_dir_all(project.join("modules")).unwrap();
        fs::create_dir(&sandbox).unwrap();

        let source_digest = format!("sha256:{}", sha256_hex(source.as_bytes()));
        fs::write(project.join("modules/replay.re"), source).unwrap();
        let package = NativePackage::new(
            "project.sandbox",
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
                    "modules/replay.re",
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
            sandbox,
        }
    }

    fn run(&self) -> Output {
        self.run_with_sandbox(&self.sandbox)
    }

    fn run_with_sandbox(&self, sandbox: &Path) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_revia"))
            .current_dir(&self.workspace)
            .args([
                "project-run-sandbox",
                self.project.to_str().unwrap(),
                self.cache.to_str().unwrap(),
                self.build.to_str().unwrap(),
                PROFILE,
                TOOLCHAIN,
                MODULE,
                INPUT,
                sandbox.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            self.workspace.is_absolute(),
            "the fixture must execute outside the source tree"
        );
        output
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

#[test]
fn sandbox_project_run_replays_source_authority_and_file_effects() {
    let fixture = Fixture::new("replay", SOURCE);

    let first = fixture.run();
    let second = fixture.run();

    for output in [&first, &second] {
        assert_success(output);
        assert_eq!(
            fs::read(fixture.sandbox.join("output.txt")).unwrap(),
            b"A\0B"
        );
        assert!(!fixture.project.join("output.txt").exists());
    }
    assert_eq!(first.stdout, second.stdout, "{}", text(&first.stdout));
    assert_eq!(first.stderr, second.stderr);

    let observation = parse_output(&first, "re.native-project-run-observation@0.1.0");
    assert_eq!(string(field(&observation, "program_stdout")), "");
    let run = field(&observation, "run");
    assert_eq!(string(field(run, "schema")), "re.native-project-run@0.1.0");
    assert_eq!(
        field(run, "outcome_code"),
        &JsonValue::Number("0".to_owned())
    );
    assert_eq!(string(field(run, "module")), MODULE);
    assert_eq!(string(field(run, "input_digest")), INPUT);
    assert_eq!(string(field(run, "toolchain_digest")), TOOLCHAIN);
    let second_observation = parse_output(&second, "re.native-project-run-observation@0.1.0");
    let second_run = field(&second_observation, "run");
    for identity in RUN_IDENTITIES {
        let JsonValue::String(value) = field(run, identity) else {
            panic!("{identity} must be a string: {run:?}");
        };
        assert!(!value.is_empty(), "{identity} must carry source authority");
        assert_eq!(
            field(run, identity),
            field(second_run, identity),
            "{identity}"
        );
    }
}

#[test]
fn sandbox_project_run_rejects_parent_output_without_leaving_an_artifact() {
    let source = SOURCE.replacen("output.txt", "../outside.txt", 1);
    assert_ne!(
        source, SOURCE,
        "the write path replacement must be positive"
    );
    let fixture = Fixture::new("escape", &source);

    let output = fixture.run();

    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        text(&output.stdout),
        text(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let observation = parse_output(&output, "re.native-project-run-observation@0.1.0");
    assert_eq!(string(field(&observation, "program_stdout")), "");
    let run = field(&observation, "run");
    assert_eq!(string(field(run, "schema")), "re.native-project-run@0.1.0");
    assert_eq!(
        field(run, "outcome_code"),
        &JsonValue::Number("2".to_owned())
    );
    assert_eq!(string(field(run, "outcome_type")), "process.status");
    assert!(!fixture.workspace.join("outside.txt").exists());
    assert!(!fixture.sandbox.join("outside.txt").exists());
    assert_eq!(fs::read_dir(&fixture.sandbox).unwrap().count(), 0);
    assert!(!fixture.project.join("output.txt").exists());
}

#[test]
fn sandbox_project_run_rejects_a_non_directory_sandbox() {
    let fixture = Fixture::new("invalid-sandbox", SOURCE);
    let valid = fixture.run();
    assert_success(&valid);
    fs::remove_file(fixture.sandbox.join("output.txt")).unwrap();
    fs::remove_dir(&fixture.sandbox).unwrap();
    let invalid_sandbox = fixture.workspace.join("sandbox-file");
    fs::write(&invalid_sandbox, b"not a directory").unwrap();

    let rejected = fixture.run_with_sandbox(&invalid_sandbox);

    assert_invalid_sandbox(&rejected);
    assert_eq!(fs::read(&invalid_sandbox).unwrap(), b"not a directory");
    assert_invalid_sandbox(&fixture.run_with_sandbox(&fixture.workspace.join("missing")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = fixture.workspace.join("sandbox-link");
        symlink(&fixture.workspace, &link).unwrap();
        assert_invalid_sandbox(&fixture.run_with_sandbox(&link));
    }
    assert!(!fixture.project.join("output.txt").exists());
}

fn assert_invalid_sandbox(rejected: &Output) {
    assert_eq!(rejected.status.code(), Some(65), "{rejected:?}");
    assert!(rejected.stderr.is_empty(), "{}", text(&rejected.stderr));
    let result = parse_output(rejected, "re.native-project-runtime-result@0.1.0");
    assert_eq!(field(&result, "ok"), &JsonValue::Bool(false));
    let JsonValue::Array(diagnostics) = field(&result, "diagnostics") else {
        panic!("expected structured diagnostics: {result:?}");
    };
    assert_eq!(diagnostics.len(), 1, "{result:?}");
    assert_eq!(
        string(field(&diagnostics[0], "code")),
        "native-project-sandbox-invalid"
    );
    assert!(!rejected.stdout.is_empty());
}

fn temp_root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "revia-project-sandbox-replay-{label}-{}-{}-{}",
        std::process::id(),
        TEMP_NONCE.fetch_add(1, Ordering::Relaxed),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn parse_output(output: &Output, schema: &str) -> JsonValue {
    let value = parse_json(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(string(field(&value, "schema")), schema);
    value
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

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        text(&output.stdout),
        text(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn run_with_observations(fixture: &Fixture, report: &Path) -> Output {
    run_with_options(fixture, Some(report), false)
}

fn run_with_options(fixture: &Fixture, report: Option<&Path>, print_values: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_revia"));
    command
        .current_dir(&fixture.workspace)
        .arg("project-run-sandbox");
    if print_values {
        command.arg("--print-values");
    }
    if let Some(report) = report {
        command.arg("--host-observations").arg(report);
    }
    command
        .args([
            fixture.project.to_str().unwrap(),
            fixture.cache.to_str().unwrap(),
            fixture.build.to_str().unwrap(),
            PROFILE,
            TOOLCHAIN,
            MODULE,
            INPUT,
            fixture.sandbox.to_str().unwrap(),
        ])
        .output()
        .unwrap()
}

#[test]
fn sandbox_observations_bind_real_write_and_preserve_normal_result() {
    let fixture = Fixture::new("observations", SOURCE);
    let report = fixture.workspace.join("observations.json");
    let baseline = fixture.run();
    assert_success(&baseline);
    assert!(!report.exists());
    let observed = run_with_observations(&fixture, &report);
    assert_success(&observed);
    assert_eq!(baseline.stdout, observed.stdout);

    let normal = parse_output(&baseline, "re.native-project-run-observation@0.1.0");
    let run = field(&normal, "run");
    let document = fs::read_to_string(&report).unwrap();
    let report = parse_json(&document).unwrap();
    assert_eq!(
        string(field(&report, "schema")),
        "revia.project-sandbox-host-observation-report@0.1.0"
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
        assert_eq!(field(&report, name), field(run, name), "mismatched {name}");
    }
    let JsonValue::Array(observations) = field(&report, "observations") else {
        panic!("expected observations: {report:?}");
    };
    assert_eq!(observations.len(), 1);
    assert_eq!(
        *field(&report, "observation_count"),
        JsonValue::Number("1".to_owned())
    );
    let record = &observations[0];
    assert_eq!(string(field(record, "instance")), "@output");
    assert_eq!(string(field(record, "member")), "write_file");
    assert_eq!(string(field(record, "operation")), "fs.write.write_file");
    assert_eq!(string(field(record, "outcome")), "unit");
    assert_eq!(field(record, "error"), &JsonValue::Null);
    assert_eq!(field(record, "effect_committed"), &JsonValue::Bool(true));
    assert_eq!(
        field(record, "sequence"),
        &JsonValue::Number("0".to_owned())
    );
    assert!(!string(field(record, "invocation_id")).is_empty());
    let expected_argument = format!("sha256:{}", sha256_hex(b"output.txt"));
    let expected_payload = format!("sha256:{}", sha256_hex(&[65, 0, 66]));
    assert_eq!(string(field(record, "argument_digest")), expected_argument);
    assert_eq!(string(field(record, "payload_digest")), expected_payload);
    assert_eq!(
        fs::read(fixture.sandbox.join("output.txt")).unwrap(),
        [65, 0, 66]
    );
    assert!(!fixture.project.join("output.txt").exists());
    assert!(!document.contains("output.txt"));
    assert!(!document.contains("hex:410042"));
    assert!(!document.contains(fixture.workspace.to_str().unwrap()));
}

#[test]
fn sandbox_observations_never_replace_existing_report_or_guest_effect() {
    let fixture = Fixture::new("observation-collision", SOURCE);
    let report = fixture.workspace.join("existing-report.json");
    fs::write(&report, b"keep existing evidence").unwrap();
    let rejected = run_with_observations(&fixture, &report);
    assert_eq!(rejected.status.code(), Some(65));
    assert!(rejected.stdout.is_empty());
    assert_eq!(
        text(&rejected.stderr),
        "native-host-observation-output-exists\n"
    );
    assert_eq!(fs::read(&report).unwrap(), b"keep existing evidence");
    assert_eq!(
        fs::read(fixture.sandbox.join("output.txt")).unwrap(),
        [65, 0, 66]
    );
    assert!(!fixture.project.join("output.txt").exists());
}

#[test]
fn sandbox_observations_help_and_refusals_remain_bounded() {
    let help = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["help", "project-run-sandbox"])
        .output()
        .unwrap();
    assert!(help.status.success());
    let help = text(&help.stdout);
    assert!(help.contains("--host-observations <path>"));
    assert!(help.contains("never overwrites"));
    let usage = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "project-run-sandbox",
            "--host-observations",
            "--print-values",
        ])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(64));
    assert!(text(&usage.stderr).contains("project-run-sandbox"));
    let unsupported = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "project-execute-plan",
            "--host-observations",
            "not-an-observation.json",
        ])
        .output()
        .unwrap();
    assert_eq!(unsupported.status.code(), Some(64));
    assert!(!Path::new("not-an-observation.json").exists());

    let unsupported_values = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["project-execute-plan", "--print-values"])
        .output()
        .unwrap();
    assert_eq!(unsupported_values.status.code(), Some(64));
    assert!(unsupported_values.stdout.is_empty());
}

#[test]
fn sandbox_print_values_binds_real_unit_and_composes_with_observations() {
    let fixture = Fixture::new("value-evidence", SOURCE);
    let default = fixture.run();
    assert_success(&default);
    assert!(!text(&default.stdout).contains("invocation_values"));

    let valued = run_with_options(&fixture, None, true);
    assert_success(&valued);
    let value_envelope = parse_output(&valued, "re.native-project-run-observation@0.1.0");
    let value_run = field(&value_envelope, "run");
    assert_eq!(
        string(field(value_run, "schema")),
        "re.native-project-run@0.2.0"
    );
    let JsonValue::Array(values) = field(value_run, "invocation_values") else {
        panic!("expected typed values: {value_run:?}");
    };
    assert_eq!(values.len(), 1, "{value_run:?}");
    assert_eq!(string(field(&values[0], "type")), "unit");
    assert_eq!(field(&values[0], "value"), &JsonValue::Null);
    assert_eq!(
        fs::read(fixture.sandbox.join("output.txt")).unwrap(),
        [65, 0, 66]
    );

    let report_path = fixture.workspace.join("value-observations.json");
    let observed = run_with_options(&fixture, Some(&report_path), true);
    assert_success(&observed);
    assert_eq!(observed.stdout, valued.stdout);
    let report = parse_json(&fs::read_to_string(&report_path).unwrap()).unwrap();
    assert_eq!(
        string(field(&report, "schema")),
        "revia.project-sandbox-host-observation-report@0.1.0"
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
        assert_eq!(
            field(&report, name),
            field(value_run, name),
            "mismatched {name}"
        );
    }
}

#[test]
fn sandbox_print_values_help_stays_on_the_selected_command() {
    let help = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["help", "project-run-sandbox"])
        .output()
        .unwrap();
    assert_success(&help);
    let help = text(&help.stdout);
    assert!(help.contains("--print-values"));
    assert!(help.contains("re.native-project-run@0.2.0"));
}

#[test]
fn sandbox_read_binds_real_utf8_value_and_no_effect_observation() {
    let fixture = Fixture::new("read-utf8", READ_SOURCE);
    let expected_text = "sandbox-read\n";
    fs::write(fixture.sandbox.join("input.txt"), expected_text).unwrap();
    assert!(!fixture.project.join("input.txt").exists());

    let normal = fixture.run();
    assert_success(&normal);
    let normal_envelope = parse_output(&normal, "re.native-project-run-observation@0.1.0");
    let normal_run = field(&normal_envelope, "run");
    assert_eq!(
        string(field(normal_run, "schema")),
        "re.native-project-run@0.1.0"
    );
    assert_eq!(
        field(normal_run, "outcome_code"),
        &JsonValue::Number("0".to_owned())
    );
    assert!(!text(&normal.stdout).contains("invocation_values"));

    let valued = run_with_options(&fixture, None, true);
    assert_success(&valued);
    let valued_envelope = parse_output(&valued, "re.native-project-run-observation@0.1.0");
    let valued_run = field(&valued_envelope, "run");
    assert_eq!(
        string(field(valued_run, "schema")),
        "re.native-project-run@0.2.0"
    );
    let JsonValue::Array(values) = field(valued_run, "invocation_values") else {
        panic!("expected text value: {valued_run:?}");
    };
    assert_eq!(values.len(), 1);
    assert_eq!(string(field(&values[0], "type")), "text.utf8");
    assert_eq!(
        field(&values[0], "value"),
        &JsonValue::String(expected_text.to_owned())
    );

    let report_path = fixture.workspace.join("read-observations.json");
    let observed = run_with_options(&fixture, Some(&report_path), true);
    assert_success(&observed);
    assert_eq!(observed.stdout, valued.stdout);
    let document = fs::read_to_string(&report_path).unwrap();
    let report = parse_json(&document).unwrap();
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
        assert_eq!(
            field(&report, name),
            field(valued_run, name),
            "mismatched {name}"
        );
    }
    let JsonValue::Array(records) = field(&report, "observations") else {
        panic!("expected bridge observations: {report:?}");
    };
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(string(field(record, "instance")), "@input");
    assert_eq!(string(field(record, "member")), "read_file");
    assert_eq!(string(field(record, "operation")), "fs.read.read_file");
    assert_eq!(string(field(record, "outcome")), "text");
    assert_eq!(field(record, "error"), &JsonValue::Null);
    assert_eq!(field(record, "effect_committed"), &JsonValue::Bool(false));
    assert!(!string(field(record, "invocation_id")).is_empty());
    let expected_argument = format!("sha256:{}", sha256_hex(b"input.txt"));
    let expected_payload = format!("sha256:{}", sha256_hex(b""));
    assert_eq!(string(field(record, "argument_digest")), expected_argument);
    assert_eq!(string(field(record, "payload_digest")), expected_payload);
    assert!(!document.contains(expected_text));
    assert!(!document.contains("input.txt"));
    assert!(!document.contains(fixture.workspace.to_str().unwrap()));
}

#[test]
fn sandbox_read_rejects_parent_escape_with_classified_error() {
    let source = READ_SOURCE.replace("input.txt", "../outside.txt");
    let fixture = Fixture::new("read-escape", &source);
    let outside = fixture.workspace.join("outside.txt");
    fs::write(&outside, b"outside-only\n").unwrap();
    let report_path = fixture.workspace.join("escape-observations.json");
    let rejected = run_with_options(&fixture, Some(&report_path), true);
    assert_success(&rejected);
    let parsed = parse_output(&rejected, "re.native-project-run-observation@0.1.0");
    let run = field(&parsed, "run");
    assert_eq!(
        field(run, "outcome_code"),
        &JsonValue::Number("2".to_owned())
    );
    let JsonValue::Array(values) = field(run, "invocation_values") else {
        panic!("expected typed read error: {run:?}");
    };
    assert_eq!(values.len(), 1);
    assert_eq!(string(field(&values[0], "type")), "fs.read_error");
    assert_eq!(string(field(&values[0], "value")), "outside_sandbox");

    let document = fs::read_to_string(&report_path).unwrap();
    let report = parse_json(&document).unwrap();
    let JsonValue::Array(records) = field(&report, "observations") else {
        panic!("expected negative bridge observation: {report:?}");
    };
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(string(field(record, "outcome")), "error");
    assert_eq!(string(field(record, "error")), "path_outside_sandbox");
    assert_eq!(field(record, "effect_committed"), &JsonValue::Bool(false));
    let expected_argument = format!("sha256:{}", sha256_hex(b"../outside.txt"));
    let expected_payload = format!("sha256:{}", sha256_hex(b""));
    assert_eq!(string(field(record, "argument_digest")), expected_argument);
    assert_eq!(string(field(record, "payload_digest")), expected_payload);
    assert_eq!(fs::read(&outside).unwrap(), b"outside-only\n");
    assert!(!document.contains("outside-only"));
    assert!(!document.contains("../outside.txt"));
}
