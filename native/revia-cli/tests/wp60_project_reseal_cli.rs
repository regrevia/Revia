//! Issue #60: an initialized project remains an authoring surface.
use revia_core::{canonical_json::JsonValue, project::parse_json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn root(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "revia-issue60-{label}-{}-{}",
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

fn init(path: &Path) {
    let output = run(&["project-init", path.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
}

fn field<'a>(document: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(entries) = document else {
        panic!("expected an object")
    };
    &entries
        .iter()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .1
}

fn first_entry(document: &JsonValue) -> &JsonValue {
    let JsonValue::Array(entries) = document else {
        panic!("expected an array")
    };
    &entries[0]
}

fn text(document: &JsonValue, name: &str) -> String {
    let JsonValue::String(value) = field(document, name) else {
        panic!("expected {name} to be text")
    };
    value.clone()
}

fn digest(path: &Path) -> String {
    let output = run(&["digest", path.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let start = stdout.find("sha256:").unwrap();
    stdout[start..start + 71].to_owned()
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

#[test]
fn an_edited_seed_can_be_resealed_and_checked_deterministically() {
    let root = root("seed");
    let first = root.join("first");
    let second = root.join("second");
    init(&first);
    init(&second);
    let initial = run(&["project-check", first.to_str().unwrap()]);
    assert!(initial.status.success());
    let original = fs::read_to_string(first.join("project.json")).unwrap();
    let before = parse_json(&original).unwrap();
    let old_source = text(first_entry(field(&before, "modules")), "source_sha256");
    let old_implementation = text(
        first_entry(field(field(&before, "package_manifest"), "modules")),
        "implementation_digest",
    );

    for directory in [&first, &second] {
        fs::write(
            directory.join("modules/main.re"),
            format!(
                "{}// authored change\n",
                fs::read_to_string(directory.join("modules/main.re")).unwrap()
            ),
        )
        .unwrap();
        let drift = run(&["project-check", directory.to_str().unwrap()]);
        assert_eq!(drift.status.code(), Some(65));
        assert!(
            String::from_utf8_lossy(&drift.stdout)
                .contains("project-module-source-digest-mismatch")
        );
    }
    let source = first.join("modules/main.re");
    let new_digest = digest(&source);
    let only_source_updated = original.replacen(
        &format!("\"source_sha256\":\"{old_source}\""),
        &format!("\"source_sha256\":\"{new_digest}\""),
        1,
    );
    fs::write(first.join("project.json"), only_source_updated).unwrap();
    let second_pin = run(&["project-check", first.to_str().unwrap()]);
    assert_eq!(second_pin.status.code(), Some(65));
    assert!(
        String::from_utf8_lossy(&second_pin.stdout)
            .contains("project-module-implementation-digest-mismatch")
    );
    fs::write(first.join("project.json"), original).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(first.join("project.json"))
            .unwrap()
            .permissions();
        permissions.set_mode(0o600);
        fs::set_permissions(first.join("project.json"), permissions).unwrap();
    }

    for directory in [&first, &second] {
        let resealed = run(&["project-reseal", directory.to_str().unwrap()]);
        assert!(resealed.status.success(), "{resealed:?}");
        let checked = run(&["project-check", directory.to_str().unwrap()]);
        assert!(checked.status.success(), "{checked:?}");
        assert_eq!(resealed.stdout, checked.stdout);
        assert_ne!(resealed.stdout, initial.stdout);
        let tested = run(&["project-test", directory.to_str().unwrap()]);
        assert!(tested.status.success(), "{tested:?}");
    }
    assert_eq!(
        fs::read(first.join("project.json")).unwrap(),
        fs::read(second.join("project.json")).unwrap()
    );
    let after = parse_json(&fs::read_to_string(first.join("project.json")).unwrap()).unwrap();
    assert_eq!(
        text(first_entry(field(&after, "modules")), "source_sha256"),
        new_digest
    );
    assert_eq!(
        text(
            first_entry(field(field(&after, "package_manifest"), "modules")),
            "implementation_digest",
        ),
        new_digest
    );
    assert_ne!(new_digest, old_source);
    assert_ne!(new_digest, old_implementation);
    assert_eq!(
        text(first_entry(field(&after, "modules")), "path"),
        text(first_entry(field(&before, "modules")), "path")
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(first.join("project.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    let before_noop = fs::read(first.join("project.json")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&first).unwrap().permissions();
        permissions.set_mode(0o555);
        fs::set_permissions(&first, permissions).unwrap();
    }
    let noop = run(&["project-reseal", first.to_str().unwrap()]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&first).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&first, permissions).unwrap();
    }
    assert!(noop.status.success(), "{noop:?}");
    assert_eq!(fs::read(first.join("project.json")).unwrap(), before_noop);
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn an_edited_seed_can_be_resealed_at_a_long_windows_path() {
    use std::io::Write;

    let root = root("long-path");
    let project = root.join("a".repeat(130)).join("b".repeat(130));
    let path = project.to_str().unwrap();
    assert!(project.join("project.json").as_os_str().len() > 260);
    init(&project);
    let initial = run(&["project-check", path]);
    assert!(initial.status.success(), "{initial:?}");

    fs::OpenOptions::new()
        .append(true)
        .open(project.join("modules/main.re"))
        .unwrap()
        .write_all(b"// authored change\n")
        .unwrap();
    let drift = run(&["project-check", path]);
    assert_eq!(drift.status.code(), Some(65));
    assert!(
        String::from_utf8_lossy(&drift.stdout).contains("project-module-source-digest-mismatch")
    );

    let resealed = run(&["project-reseal", path]);
    assert!(resealed.status.success(), "{resealed:?}");
    let checked = run(&["project-check", path]);
    assert!(checked.status.success(), "{checked:?}");
    assert_eq!(resealed.stdout, checked.stdout);
    assert_ne!(initial.stdout, checked.stdout);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reseal_receipt_discloses_authoring_writes_and_a_changed_program_result() {
    let root = root("receipt");
    let project = root.join("project");
    init(&project);
    let source = project.join("modules/main.re");
    let before = parse_json(&fs::read_to_string(project.join("project.json")).unwrap()).unwrap();
    let old_source = text(first_entry(field(&before, "modules")), "source_sha256");
    let old_implementation = text(
        first_entry(field(field(&before, "package_manifest"), "modules")),
        "implementation_digest",
    );
    let changed = fs::read_to_string(&source)
        .unwrap()
        .replace("process.exit(0)", "process.exit(7)");
    assert_ne!(changed, fs::read_to_string(&source).unwrap());
    fs::write(&source, changed).unwrap();
    let mismatch = run(&["project-check", project.to_str().unwrap()]);
    assert_eq!(mismatch.status.code(), Some(65));

    let receipt = run(&["project-reseal", "--receipt", project.to_str().unwrap()]);
    assert!(receipt.status.success(), "{receipt:?}");
    let body = parse_json(&String::from_utf8(receipt.stdout).unwrap()).unwrap();
    assert_eq!(text(&body, "schema"), "re.project-reseal-receipt@0.1.0");
    assert_eq!(text(&body, "transition"), "replaced");
    assert_eq!(text(&body, "lifecycle"), "authoring");
    assert_eq!(text(&body, "sanctioned_next"), "project-check");
    assert_eq!(
        field(&body, "producer_attestation"),
        &JsonValue::Bool(false)
    );
    assert_eq!(
        field(&body, "project_lock_unchanged"),
        &JsonValue::Bool(true)
    );
    let JsonValue::Array(writes) = field(&body, "writes") else {
        panic!()
    };
    assert_eq!(writes.len(), 1);
    assert_eq!(text(&writes[0], "previous_source_sha256"), old_source);
    assert_eq!(
        text(&writes[0], "previous_implementation_digest"),
        old_implementation,
    );
    let new_source = text(&writes[0], "new_source_sha256");
    let new_implementation = text(&writes[0], "new_implementation_digest");
    assert_eq!(new_source, digest(&source));
    assert_eq!(new_source, new_implementation);
    let checked = run(&["project-check", project.to_str().unwrap()]);
    assert!(checked.status.success(), "{checked:?}");
    let executed = run(&[
        "execute",
        source.to_str().unwrap(),
        "sha256:0000000000000000000000000000000000000000000000000000000000000000",
    ]);
    assert!(executed.status.success(), "{executed:?}");
    let execution = String::from_utf8(executed.stdout).unwrap();
    assert!(execution.contains("\"code\":7"), "{execution}");

    let before_noop = fs::read(project.join("project.json")).unwrap();
    let noop = run(&["project-reseal", "--receipt", project.to_str().unwrap()]);
    assert!(noop.status.success(), "{noop:?}");
    let body = parse_json(&String::from_utf8(noop.stdout).unwrap()).unwrap();
    assert_eq!(text(&body, "transition"), "unchanged");
    assert_eq!(field(&body, "writes"), &JsonValue::Array(Vec::new()));
    assert_eq!(fs::read(project.join("project.json")).unwrap(), before_noop);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reseal_preserves_project_metadata_and_never_writes_a_rejected_candidate() {
    let root = root("metadata");
    copy_tree(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/agent-expense-review")
            .as_path(),
        &root,
    );
    let manifest_path = root.join("project.json");
    let original_bytes = fs::read(&manifest_path).unwrap();
    let original = parse_json(&String::from_utf8(original_bytes.clone()).unwrap()).unwrap();
    fs::write(root.join("unlisted.re"), "re 0.1 compact\n").unwrap();
    let refused = run(&["project-reseal", root.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(65), "{refused:?}");
    assert_eq!(fs::read(&manifest_path).unwrap(), original_bytes);
    fs::remove_file(root.join("unlisted.re")).unwrap();

    let JsonValue::Array(module_entries) = field(&original, "modules") else {
        panic!("expected modules")
    };
    let module_path = text(&module_entries[0], "path");
    fs::write(
        root.join(&module_path),
        format!(
            "{}// reseal metadata\n",
            fs::read_to_string(root.join(&module_path)).unwrap()
        ),
    )
    .unwrap();
    let resealed = run(&["project-reseal", root.to_str().unwrap()]);
    assert!(resealed.status.success(), "{resealed:?}");
    let after = parse_json(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    for name in ["agents", "allowed_capabilities", "resources"] {
        assert_eq!(field(&after, name), field(&original, name), "{name}");
    }
    assert_eq!(
        field(field(&after, "package_manifest"), "package"),
        field(field(&original, "package_manifest"), "package")
    );
    let JsonValue::Array(before_modules) = field(field(&original, "package_manifest"), "modules")
    else {
        panic!("expected package modules")
    };
    let JsonValue::Array(after_modules) = field(field(&after, "package_manifest"), "modules")
    else {
        panic!("expected package modules")
    };
    for (before, after) in before_modules.iter().zip(after_modules) {
        assert_eq!(field(before, "name"), field(after, "name"));
        assert_eq!(field(before, "interface"), field(after, "interface"));
        assert_eq!(
            field(before, "interface_digest"),
            field(after, "interface_digest")
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_write_failure_keeps_the_original_manifest() {
    use std::os::unix::fs::PermissionsExt;

    let root = root("write-failure");
    init(&root);
    let source = root.join("modules/main.re");
    fs::write(
        &source,
        format!("// edited first\n{}", fs::read_to_string(&source).unwrap()),
    )
    .unwrap();
    let manifest = root.join("project.json");
    let original = fs::read(&manifest).unwrap();
    let mut read_only = fs::metadata(&root).unwrap().permissions();
    read_only.set_mode(0o555);
    fs::set_permissions(&root, read_only).unwrap();
    let output = run(&["project-reseal", root.to_str().unwrap()]);
    let mut writable = fs::metadata(&root).unwrap().permissions();
    writable.set_mode(0o755);
    fs::set_permissions(&root, writable).unwrap();

    assert_eq!(output.status.code(), Some(74), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("project-reseal-write-failure"));
    assert_eq!(fs::read(&manifest).unwrap(), original);
    assert!(fs::read_dir(&root).unwrap().all(|entry| {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        !name.starts_with("project.") || !name.ends_with(".tmp")
    }));
    fs::remove_dir_all(root).unwrap();
}
