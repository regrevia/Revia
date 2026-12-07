//! Issue #65: project checks can bind the checker and registry bytes.
use revia_core::{
    digest::sha256_hex,
    project_lock::{PROJECT_LOCK_FILENAME, PROJECT_LOCK_SCHEMA, ProjectLock, ToolchainIdentity},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);
const REGISTRY: &str = r#"{"definitions":[{"identity":"revia.strings","members":{"scalar_count":{"params":[{"name":"value","type":"text.utf8"}],"returns":"number.i64"}},"revision":"0.1.0"}],"schema":"revia.host-schema-definitions@0.1.0"}"#;

fn root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "revia-issue65-{label}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ))
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(args)
        .output()
        .unwrap()
}

fn project(root: &Path) -> PathBuf {
    let project = root.join("project");
    let output = run(&["project-init", project.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    project
}

fn lock_path(project: &Path) -> PathBuf {
    project.join(PROJECT_LOCK_FILENAME)
}

fn assert_failure(output: &std::process::Output, code: &str) {
    assert_eq!(output.status.code(), Some(65), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(code),
        "{output:?}"
    );
}

fn identity() -> ToolchainIdentity {
    ToolchainIdentity::native(
        env!("CARGO_PKG_VERSION"),
        format!(
            "sha256:{}",
            sha256_hex(&fs::read(env!("CARGO_BIN_EXE_revia")).unwrap())
        ),
    )
}

#[test]
fn a_lock_binds_the_running_toolchain_without_changing_the_graph() {
    let root = root("toolchain");
    let project = project(&root);
    let legacy = run(&["project-check", project.to_str().unwrap()]);
    assert!(legacy.status.success(), "{legacy:?}");
    let missing = run(&["project-check", "--require-lock", project.to_str().unwrap()]);
    assert_failure(&missing, "project-toolchain-lock-missing");

    let created = run(&["project-lock", project.to_str().unwrap()]);
    assert!(created.status.success(), "{created:?}");
    assert_eq!(created.stdout, fs::read(lock_path(&project)).unwrap());
    let lock = ProjectLock::parse(&String::from_utf8(created.stdout).unwrap()).unwrap();
    assert_eq!(lock.toolchain, identity());
    assert_eq!(lock.schema_registry_sha256, None);
    assert!(lock.serialize().contains(PROJECT_LOCK_SCHEMA));

    let checked = run(&["project-check", "--require-lock", project.to_str().unwrap()]);
    assert!(checked.status.success(), "{checked:?}");
    assert_eq!(checked.stdout, legacy.stdout);
    let again = run(&["project-check", project.to_str().unwrap()]);
    assert_eq!(again.stdout, legacy.stdout);

    let drifted = fs::read_to_string(lock_path(&project))
        .unwrap()
        .replace(env!("CARGO_PKG_VERSION"), "0.0.0");
    fs::write(lock_path(&project), drifted).unwrap();
    let before = fs::read(lock_path(&project)).unwrap();
    let mismatch = run(&["project-check", project.to_str().unwrap()]);
    assert_failure(&mismatch, "project-toolchain-lock-toolchain-mismatch");
    assert_eq!(fs::read(lock_path(&project)).unwrap(), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registry_bytes_are_pinned_even_when_their_meaning_is_unchanged() {
    let root = root("registry");
    let project = project(&root);
    let registry = root.join("registry.json");
    fs::write(&registry, REGISTRY).unwrap();
    let missing = run(&[
        "project-check",
        "--schema-registry",
        registry.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert_failure(&missing, "project-toolchain-lock-missing");

    let created = run(&[
        "project-lock",
        "--schema-registry",
        registry.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert!(created.status.success(), "{created:?}");
    let lock = ProjectLock::parse(&String::from_utf8(created.stdout).unwrap()).unwrap();
    assert_eq!(
        lock.schema_registry_sha256,
        Some(format!("sha256:{}", sha256_hex(REGISTRY.as_bytes())))
    );
    let checked = run(&[
        "project-check",
        "--schema-registry",
        registry.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert!(checked.status.success(), "{checked:?}");
    let repeat = run(&[
        "project-check",
        "--require-lock",
        "--schema-registry",
        registry.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert_eq!(repeat.stdout, checked.stdout);

    fs::write(&registry, format!("{REGISTRY}\n")).unwrap();
    let mismatch = run(&[
        "project-check",
        "--schema-registry",
        registry.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert_failure(&mismatch, "project-toolchain-lock-registry-mismatch");
    let implicit = run(&["project-check", project.to_str().unwrap()]);
    assert_failure(&implicit, "project-toolchain-lock-registry-mismatch");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_locks_and_invalid_projects_are_refused_before_any_write() {
    let root = root("invalid");
    let project = project(&root);
    fs::write(lock_path(&project), "{}\n").unwrap();
    let invalid = run(&["project-check", project.to_str().unwrap()]);
    assert_failure(&invalid, "project-toolchain-lock-invalid");

    fs::remove_file(lock_path(&project)).unwrap();
    let source = project.join("modules/main.re");
    fs::write(
        &source,
        format!("// drift\n{}", fs::read_to_string(&source).unwrap()),
    )
    .unwrap();
    let rejected = run(&["project-lock", project.to_str().unwrap()]);
    assert_failure(&rejected, "project-module-source-digest-mismatch");
    assert!(!lock_path(&project).exists());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_lock_write_failure_leaves_no_partial_file() {
    use std::os::unix::fs::PermissionsExt;

    let root = root("write-failure");
    let project = project(&root);
    let mut permissions = fs::metadata(&project).unwrap().permissions();
    permissions.set_mode(0o555);
    fs::set_permissions(&project, permissions).unwrap();
    let output = run(&["project-lock", project.to_str().unwrap()]);
    let mut permissions = fs::metadata(&project).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&project, permissions).unwrap();

    assert_eq!(output.status.code(), Some(74), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("project-toolchain-lock-write-failure")
    );
    assert!(!lock_path(&project).exists());
    assert!(fs::read_dir(&project).unwrap().all(|entry| {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        !name.starts_with("project.") || !name.ends_with(".tmp")
    }));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn registry_validation_and_digest_use_one_read() {
    let root = root("fifo");
    let project = project(&root);
    let fifo = root.join("registry.fifo");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let writer_path = fifo.clone();
    let writer = std::thread::spawn(move || {
        let _ = fs::write(&writer_path, REGISTRY);
        // The second open blocks until a reader requests different bytes. A
        // single-read implementation never accepts this unvalidated content;
        // its closed reader may instead give this writer a broken pipe.
        let _ = fs::write(&writer_path, b"not-json-after-validation\n");
    });
    let created = run(&[
        "project-lock",
        "--schema-registry",
        fifo.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    // A FIFO opened read/write does not wait for another writer; this releases
    // the second writer when the implementation performed only one read.
    let release = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&fifo)
        .unwrap();
    writer.join().unwrap();
    drop(release);

    if created.status.success() {
        let lock = ProjectLock::parse(&String::from_utf8(created.stdout).unwrap()).unwrap();
        assert_eq!(
            lock.schema_registry_sha256,
            Some(format!("sha256:{}", sha256_hex(REGISTRY.as_bytes())))
        );
    } else {
        // A single read can also observe both writes before EOF. That combined
        // byte string must be rejected, not hashed as if it were validated.
        assert_failure(&created, "declared-schema-registry-invalid");
        assert!(!lock_path(&project).exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_lock_symlink_is_not_followed() {
    let root = root("symlink");
    let project = project(&root);
    let target = root.join("target.json");
    let lock = ProjectLock::new(identity(), None);
    fs::write(&target, lock.serialize()).unwrap();
    std::os::unix::fs::symlink(&target, lock_path(&project)).unwrap();
    let output = run(&["project-check", project.to_str().unwrap()]);
    assert_failure(&output, "project-toolchain-lock-symlink-not-allowed");
    assert_eq!(fs::read_to_string(target).unwrap(), lock.serialize());
    fs::remove_dir_all(root).unwrap();
}
