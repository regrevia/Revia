use std::{fs, path::Path};

use revia_core::{
    digest::sha256_hex,
    project_lock::{PROJECT_LOCK_FILENAME, ProjectLock, ToolchainIdentity},
};

pub fn check(
    project_path: &str,
    registry_path: Option<&str>,
    require_lock: bool,
) -> Result<(), i32> {
    let project =
        crate::load_project_directory_with_diagnostics(project_path).map_err(|error| {
            crate::print_project_load_error(&error, "re.native-project-result@0.1.0");
            65
        })?;
    verify_lock(project_path, registry_path, require_lock)?;
    let graph = crate::serialize_project_graph(&project).map_err(|error| {
        crate::print_project_error(&error.code);
        65
    })?;
    print!("{graph}");
    Ok(())
}

pub fn create(project_path: &str, registry_path: Option<&str>) -> Result<(), i32> {
    // A lock never makes an invalid project valid. Validate module and package
    // authority before writing any checker/registry metadata.
    crate::load_project_directory_with_diagnostics(project_path).map_err(|error| {
        crate::print_project_load_error(&error, "re.native-project-result@0.1.0");
        65
    })?;
    let registry = registry_digest(registry_path)?;
    let lock = ProjectLock::new(native_identity()?, registry);
    let path = Path::new(project_path).join(PROJECT_LOCK_FILENAME);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(fail("project-toolchain-lock-symlink-not-allowed"));
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err(fail("project-toolchain-lock-unreadable"));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(fail("project-toolchain-lock-unreadable")),
    }
    crate::replace_atomic(&path, lock.serialize().as_bytes()).map_err(|_| {
        crate::print_project_error("project-toolchain-lock-write-failure");
        74
    })?;
    print!("{}", lock.serialize());
    Ok(())
}

fn verify_lock(
    project_path: &str,
    registry_path: Option<&str>,
    require_lock: bool,
) -> Result<(), i32> {
    let registry = registry_digest(registry_path)?;
    let path = Path::new(project_path).join(PROJECT_LOCK_FILENAME);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if require_lock || registry_path.is_some() {
                return Err(fail("project-toolchain-lock-missing"));
            }
            return Ok(());
        }
        Err(_) => return Err(fail("project-toolchain-lock-unreadable")),
    };
    if metadata.file_type().is_symlink() {
        return Err(fail("project-toolchain-lock-symlink-not-allowed"));
    }
    if !metadata.is_file() {
        return Err(fail("project-toolchain-lock-unreadable"));
    }
    let bytes = fs::read(&path).map_err(|_| fail("project-toolchain-lock-unreadable"))?;
    let source =
        String::from_utf8(bytes).map_err(|_| fail("project-toolchain-lock-invalid-utf8"))?;
    let lock = ProjectLock::parse(&source).map_err(|code| fail(&code))?;
    lock.verify(&native_identity()?, registry.as_deref())
        .map_err(|code| fail(&code))
}

fn native_identity() -> Result<ToolchainIdentity, i32> {
    let executable =
        std::env::current_exe().map_err(|_| fail("project-toolchain-identity-unreadable"))?;
    let bytes = fs::read(executable).map_err(|_| fail("project-toolchain-identity-unreadable"))?;
    Ok(ToolchainIdentity::native(
        env!("CARGO_PKG_VERSION"),
        format!("sha256:{}", sha256_hex(&bytes)),
    ))
}

fn registry_digest(registry_path: Option<&str>) -> Result<Option<String>, i32> {
    let Some(path) = registry_path else {
        return Ok(None);
    };
    // Validate the registry as well as hashing its exact bytes. Project module
    // graph admission remains unchanged; this option binds the supplied input.
    let source = crate::read_text_input(path)?;
    revia_core::host_schema_registry::parse_registry(&source).map_err(|error| {
        crate::print_graph_error(&error);
        65
    })?;
    Ok(Some(format!("sha256:{}", sha256_hex(source.as_bytes()))))
}

fn fail(code: &str) -> i32 {
    crate::print_project_error(code);
    65
}
