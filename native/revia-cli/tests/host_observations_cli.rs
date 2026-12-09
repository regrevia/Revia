use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use revia_core::{canonical_json::JsonValue, project::parse_json};

const INPUT_DIGEST: &str =
    "sha256:0000000000000000000000000000000000000000000000000000000000000000";
static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(relative: &str, content: Option<&str>) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "revia-host-observations-{}-{timestamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir_all(&path).unwrap();
        if let Some(bytes) = content {
            fs::write(path.join(relative), bytes).unwrap();
        }
        let source = r###"re 0.1 compact
unit @main
cap @input: fs.read@0.1.0
fn @main() -> process.status {
  %report = @input.read_file(path: "in.txt", encoding: text.encoding.utf8)
  return match %report {
    ok(_) => process.exit(0)
    err(_) => process.exit(2)
  }
}
"###;
        fs::write(path.join("program.re"), source.replace("in.txt", relative)).unwrap();
        Self(path)
    }

    fn output(&self) -> PathBuf {
        self.0.join("observations.json")
    }

    fn execute(&self, observations: bool) -> std::process::Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_revia"));
        command.arg("execute");
        if observations {
            command.arg("--host-observations").arg(self.output());
        }
        command
            .arg(self.0.join("program.re"))
            .arg(INPUT_DIGEST)
            .current_dir(&self.0);
        command.output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct Measurement {
    output: std::process::Output,
    report: Option<JsonValue>,
    report_text: String,
}

fn run(relative: &str, content: Option<&str>, observe: bool) -> Measurement {
    let fixture = Fixture::new(relative, content);
    let output = fixture.execute(observe);
    let (report, report_text) = if observe {
        let path = fixture.output();
        let text = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!(
                "expected observation report at {}: {error}; process={output:?}",
                path.display()
            );
        });
        let report = parse_json(&text).unwrap();
        (Some(report), text)
    } else {
        (None, String::new())
    };
    Measurement {
        output,
        report,
        report_text,
    }
}

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!("expected object: {value:?}")
    };
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("missing field {name}: {value:?}"))
}

fn string(value: &JsonValue) -> &str {
    let JsonValue::String(value) = value else {
        panic!("expected string: {value:?}")
    };
    value
}

fn records(value: &JsonValue) -> &[JsonValue] {
    let JsonValue::Array(items) = field(value, "observations") else {
        panic!("expected observations array: {value:?}")
    };
    items
}

fn number(value: &JsonValue) -> &str {
    let JsonValue::Number(value) = value else {
        panic!("expected number: {value:?}")
    };
    value
}

fn invocations(value: &JsonValue) -> &[JsonValue] {
    let JsonValue::Array(items) = field(value, "invocations") else {
        panic!("expected invocations array: {value:?}")
    };
    items
}

fn assert_digest(value: &JsonValue) {
    let text = string(value);
    assert!(
        text.starts_with("sha256:"),
        "expected sha256 digest: {text}"
    );
    assert_eq!(text.len(), 71, "expected 64 hex characters: {text}");
    assert!(
        text[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
}

#[test]
fn observations_bind_the_same_call_and_keep_the_default_result_byte_identical() {
    let baseline = run("in.txt", Some("placeholder-payload\n"), false);
    let observed = run("in.txt", Some("placeholder-payload\n"), true);
    assert!(baseline.output.status.success(), "{baseline:?}");
    assert!(observed.output.status.success(), "{observed:?}");
    assert!(observed.output.stderr.is_empty(), "{observed:?}");
    assert_eq!(observed.output.stdout, baseline.output.stdout);
    let result = parse_json(std::str::from_utf8(&observed.output.stdout).unwrap()).unwrap();
    let report = observed.report.unwrap();
    assert_eq!(
        string(field(&report, "schema")),
        "revia.host-observation-report@0.1.0"
    );
    for name in ["artifact_digest", "input_digest", "graph_revision"] {
        assert_eq!(field(&report, name), field(&result, name));
    }
    let observations = records(&report);
    assert_eq!(observations.len(), 1);
    assert_eq!(number(field(&report, "observation_count")), "1");
    let observation = &observations[0];
    assert_eq!(number(field(observation, "sequence")), "0");
    assert_eq!(string(field(observation, "instance")), "@input");
    assert_eq!(string(field(observation, "member")), "read_file");
    assert_eq!(string(field(observation, "operation")), "fs.read.read_file");
    assert_eq!(string(field(observation, "outcome")), "text");
    assert_eq!(field(observation, "error"), &JsonValue::Null);
    assert_eq!(
        field(observation, "effect_committed"),
        &JsonValue::Bool(false)
    );
    assert_eq!(
        field(observation, "invocation_id"),
        field(&invocations(&result)[0], "invocation_id")
    );
    assert_digest(field(observation, "argument_digest"));
    assert_digest(field(observation, "payload_digest"));
    assert!(!observed.report_text.contains("placeholder-payload"));
    assert!(!observed.report_text.contains("in.txt"));
}

#[test]
fn compiled_run_preserves_observations_and_result_identity() {
    let fixture = Fixture::new("in.txt", Some("compiled-payload\n"));
    let program = fixture.0.join("program.re");
    let artifact = fixture.0.join("program.rbc");
    let compiled = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("compile")
        .arg(&program)
        .arg(&artifact)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");

    let baseline = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("run")
        .arg(&program)
        .arg(&artifact)
        .arg(INPUT_DIGEST)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert!(baseline.status.success(), "{baseline:?}");
    assert_eq!(baseline.stdout, fixture.execute(false).stdout);

    let execute_report = fixture.0.join("execute-report.json");
    let direct = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("execute")
        .arg("--host-observations")
        .arg(&execute_report)
        .arg(&program)
        .arg(INPUT_DIGEST)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert!(direct.status.success(), "{direct:?}");
    let default_run_report = fixture.0.join("run-default-report.json");
    let default_output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("run")
        .arg("--host-observations")
        .arg(&default_run_report)
        .arg(&program)
        .arg(&artifact)
        .arg(INPUT_DIGEST)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert!(default_output.status.success(), "{default_output:?}");
    assert_eq!(default_output.stdout, baseline.stdout);
    assert_eq!(
        fs::read(&execute_report).unwrap(),
        fs::read(default_run_report).unwrap()
    );
    let run_report = fixture.0.join("run-report.json");
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("run")
        .arg("--host-observations")
        .arg(&run_report)
        .arg("--print-values")
        .arg(&program)
        .arg(&artifact)
        .arg(INPUT_DIGEST)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let result = parse_json(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(
        string(field(&result, "schema")),
        "re.native-host-execution-result@0.2.0"
    );
    let JsonValue::Array(values) = field(&result, "invocation_values") else {
        panic!("--print-values must remain available with observations");
    };
    assert_eq!(values.len(), invocations(&result).len());
    assert_eq!(values.len(), 1);
    let observed = parse_json(&fs::read_to_string(&run_report).unwrap()).unwrap();
    let records = records(&observed);
    assert_eq!(records.len(), 1);
    assert_eq!(
        field(&observed, "observation_count"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(string(field(&records[0], "member")), "read_file");
    for (index, record) in records.iter().enumerate() {
        assert_eq!(
            field(record, "invocation_id"),
            field(&invocations(&result)[index], "invocation_id")
        );
        assert_digest(field(record, "argument_digest"));
        assert_digest(field(record, "payload_digest"));
        assert!(
            !fs::read_to_string(&run_report)
                .unwrap()
                .contains("compiled-payload")
        );
    }
    let plain_result = parse_json(std::str::from_utf8(&baseline.stdout).unwrap()).unwrap();
    assert_eq!(
        field(&plain_result, "receipt_digest"),
        field(&result, "receipt_digest")
    );
    assert_eq!(
        fs::read(execute_report).unwrap(),
        fs::read(&run_report).unwrap()
    );
    let original = fs::read(&run_report).unwrap();
    let overwrite = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("run")
        .arg("--host-observations")
        .arg(&run_report)
        .arg(&program)
        .arg(&artifact)
        .arg(INPUT_DIGEST)
        .current_dir(&fixture.0)
        .output()
        .unwrap();
    assert_eq!(overwrite.status.code(), Some(65), "{overwrite:?}");
    assert!(overwrite.stdout.is_empty(), "{overwrite:?}");
    assert!(String::from_utf8_lossy(&overwrite.stderr).contains("output-exists"));
    assert_eq!(fs::read(run_report).unwrap(), original);
}

#[test]
fn a_refused_file_is_recorded_without_claiming_an_effect_or_a_host_fault() {
    let observed = run("absent.txt", None, true);
    assert!(observed.output.status.success(), "{observed:?}");
    assert!(observed.output.stderr.is_empty(), "{observed:?}");
    let result = parse_json(std::str::from_utf8(&observed.output.stdout).unwrap()).unwrap();
    assert_eq!(
        string(field(&result, "schema")),
        "re.native-host-execution-result@0.1.0"
    );
    assert_eq!(number(field(field(&result, "outcome"), "code")), "2");
    let report = observed.report.unwrap();
    let observation = &records(&report)[0];
    assert_eq!(string(field(observation, "outcome")), "error");
    assert_eq!(string(field(observation, "error")), "file_not_found");
    assert_eq!(
        field(observation, "effect_committed"),
        &JsonValue::Bool(false)
    );
    assert!(observed.report_text.contains("file_not_found"));
    assert!(!observed.report_text.contains("absent.txt"));
    let present = run("in.txt", Some("payload\n"), true);
    assert!(present.output.status.success(), "{present:?}");
    let report = present.report.unwrap();
    let first = &records(&report)[0];
    assert_ne!(
        field(observation, "argument_digest"),
        field(first, "argument_digest")
    );
    assert_eq!(
        field(observation, "payload_digest"),
        field(first, "payload_digest")
    );
}

#[test]
fn sandboxed_runtime_run_preserves_observations_and_receipt_identity() {
    let fixture = Fixture::new("in.txt", Some("bundled-input\n"));
    let bundle = fixture.0.join("program.rebundle");
    let sandbox = fixture.0.join("sandbox");
    fs::create_dir(&sandbox).unwrap();
    fs::copy(fixture.0.join("in.txt"), sandbox.join("in.txt")).unwrap();
    let packaged = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("runtime-package")
        .arg(fixture.0.join("program.re"))
        .arg(&bundle)
        .output()
        .unwrap();
    assert!(packaged.status.success(), "{packaged:?}");

    let baseline = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("runtime-run")
        .arg(&bundle)
        .arg(INPUT_DIGEST)
        .arg(&sandbox)
        .output()
        .unwrap();
    assert!(baseline.status.success(), "{baseline:?}");
    let report_path = fixture.0.join("runtime-observations.json");
    let observed = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("runtime-run")
        .arg("--host-observations")
        .arg(&report_path)
        .arg("--print-values")
        .arg(&bundle)
        .arg(INPUT_DIGEST)
        .arg(&sandbox)
        .output()
        .unwrap();
    assert!(observed.status.success(), "{observed:?}");
    let plain_report = fixture.0.join("runtime-default-observations.json");
    let plain = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("runtime-run")
        .arg("--host-observations")
        .arg(&plain_report)
        .arg(&bundle)
        .arg(INPUT_DIGEST)
        .arg(&sandbox)
        .output()
        .unwrap();
    assert!(plain.status.success(), "{plain:?}");
    assert_eq!(baseline.stdout, plain.stdout);
    let direct = fixture.execute(true);
    assert_eq!(baseline.stdout, direct.stdout);
    assert!(direct.status.success(), "{direct:?}");
    let text = fs::read_to_string(&report_path).unwrap();
    assert!(!text.contains("bundled-input"));
    assert!(!text.contains("in.txt"));
    assert_eq!(text, fs::read_to_string(fixture.output()).unwrap());
    assert_eq!(text, fs::read_to_string(plain_report).unwrap());
    let report = parse_json(&text).unwrap();
    let result = parse_json(std::str::from_utf8(&observed.stdout).unwrap()).unwrap();
    assert_eq!(
        string(field(&result, "schema")),
        "re.native-host-execution-result@0.2.0"
    );
    let baseline_result = parse_json(std::str::from_utf8(&baseline.stdout).unwrap()).unwrap();
    assert_eq!(
        field(&result, "receipt_digest"),
        field(&baseline_result, "receipt_digest")
    );
    let observations = records(&report);
    assert_eq!(observations.len(), 1);
    assert_eq!(
        string(field(&observations[0], "operation")),
        "fs.read.read_file"
    );
    assert_eq!(
        field(&observations[0], "invocation_id"),
        field(&invocations(&result)[0], "invocation_id")
    );
    assert_digest(field(&observations[0], "argument_digest"));
    assert_digest(field(&observations[0], "payload_digest"));
    let original = fs::read(&report_path).unwrap();
    let clobber = Command::new(env!("CARGO_BIN_EXE_revia"))
        .arg("runtime-run")
        .arg("--host-observations")
        .arg(&report_path)
        .arg(&bundle)
        .arg(INPUT_DIGEST)
        .arg(&sandbox)
        .output()
        .unwrap();
    assert_eq!(clobber.status.code(), Some(65), "{clobber:?}");
    assert!(clobber.stdout.is_empty());
    assert_eq!(fs::read(report_path).unwrap(), original);
}

#[test]
fn observations_cannot_clobber_existing_evidence() {
    let fixture = Fixture::new("in.txt", Some("payload\n"));
    let path = fixture.output();
    fs::write(&path, "preserve-existing-record").unwrap();
    let output = fixture.execute(true);
    assert_eq!(output.status.code(), Some(65), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("output-exists"));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "preserve-existing-record"
    );
}

#[test]
fn usage_advertises_the_optional_file_and_rejects_invalid_invocations() {
    let help = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["execute", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success(), "{help:?}");
    assert!(String::from_utf8_lossy(&help.stdout).contains("--host-observations"));

    let missing = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["execute", "--host-observations"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(64), "{missing:?}");
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Usage: revia"));

    let run_help = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["run", "--help"])
        .output()
        .unwrap();
    assert!(run_help.status.success(), "{run_help:?}");
    assert!(String::from_utf8_lossy(&run_help.stdout).contains("--host-observations"));
    let malformed = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["run", "--host-observations"])
        .output()
        .unwrap();
    assert_eq!(malformed.status.code(), Some(64), "{malformed:?}");

    let runtime_help = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["runtime-run", "--help"])
        .output()
        .unwrap();
    assert!(runtime_help.status.success(), "{runtime_help:?}");
    assert!(String::from_utf8_lossy(&runtime_help.stdout).contains("--host-observations"));

    let unsupported = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["project-run", "--host-observations", "report.json"])
        .output()
        .unwrap();
    assert_eq!(unsupported.status.code(), Some(64), "{unsupported:?}");
    assert!(unsupported.stdout.is_empty());
}
