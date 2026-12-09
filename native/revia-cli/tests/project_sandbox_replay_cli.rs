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
