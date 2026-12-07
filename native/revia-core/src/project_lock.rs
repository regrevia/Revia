use crate::{
    canonical_json::{JsonValue, canonicalize},
    project::parse_json,
};

pub const PROJECT_LOCK_SCHEMA: &str = "re.project-toolchain-lock@0.1.0";
pub const PROJECT_LOCK_FILENAME: &str = "project.lock.json";
pub const NATIVE_TOOLCHAIN_IMPLEMENTATION: &str = "revia.native-cli";
const INVALID: &str = "project-toolchain-lock-invalid";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolchainIdentity {
    pub implementation: String,
    pub version: String,
    pub executable_sha256: String,
}

impl ToolchainIdentity {
    pub fn native(version: impl Into<String>, executable_sha256: impl Into<String>) -> Self {
        Self {
            implementation: NATIVE_TOOLCHAIN_IMPLEMENTATION.to_owned(),
            version: version.into(),
            executable_sha256: executable_sha256.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectLock {
    pub toolchain: ToolchainIdentity,
    pub schema_registry_sha256: Option<String>,
}

impl ProjectLock {
    pub fn new(toolchain: ToolchainIdentity, schema_registry_sha256: Option<String>) -> Self {
        Self {
            toolchain,
            schema_registry_sha256,
        }
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        if source.starts_with('\u{feff}') {
            return Err("byte-order-mark-not-allowed".to_owned());
        }
        let document = parse_json(source).map_err(|_| INVALID.to_owned())?;
        let fields = object(
            &document,
            &["schema", "toolchain", "schema_registry_sha256"],
        )?;
        if text(fields, "schema")? != PROJECT_LOCK_SCHEMA {
            return Err(INVALID.to_owned());
        }
        let toolchain_fields = object(
            field(fields, "toolchain")?,
            &["implementation", "version", "executable_sha256"],
        )?;
        let toolchain = ToolchainIdentity {
            implementation: text(toolchain_fields, "implementation")?,
            version: text(toolchain_fields, "version")?,
            executable_sha256: digest(toolchain_fields, "executable_sha256")?,
        };
        if toolchain.implementation.is_empty()
            || toolchain.version.is_empty()
            || toolchain.implementation != NATIVE_TOOLCHAIN_IMPLEMENTATION
        {
            return Err(INVALID.to_owned());
        }
        let schema_registry_sha256 = match field(fields, "schema_registry_sha256")? {
            JsonValue::Null => None,
            JsonValue::String(value) if valid_digest(value) => Some(value.clone()),
            _ => return Err(INVALID.to_owned()),
        };
        Ok(Self {
            toolchain,
            schema_registry_sha256,
        })
    }

    pub fn serialize(&self) -> String {
        let toolchain = JsonValue::Object(vec![
            (
                "executable_sha256".to_owned(),
                JsonValue::String(self.toolchain.executable_sha256.clone()),
            ),
            (
                "implementation".to_owned(),
                JsonValue::String(self.toolchain.implementation.clone()),
            ),
            (
                "version".to_owned(),
                JsonValue::String(self.toolchain.version.clone()),
            ),
        ]);
        let document = JsonValue::Object(vec![
            (
                "schema".to_owned(),
                JsonValue::String(PROJECT_LOCK_SCHEMA.to_owned()),
            ),
            (
                "schema_registry_sha256".to_owned(),
                self.schema_registry_sha256
                    .as_ref()
                    .map_or(JsonValue::Null, |digest| JsonValue::String(digest.clone())),
            ),
            ("toolchain".to_owned(), toolchain),
        ]);
        format!("{}\n", canonicalize(&document))
    }

    pub fn verify(
        &self,
        toolchain: &ToolchainIdentity,
        schema_registry_sha256: Option<&str>,
    ) -> Result<(), String> {
        if &self.toolchain != toolchain {
            return Err("project-toolchain-lock-toolchain-mismatch".to_owned());
        }
        if self.schema_registry_sha256.as_deref() != schema_registry_sha256 {
            return Err("project-toolchain-lock-registry-mismatch".to_owned());
        }
        Ok(())
    }
}

fn object<'a>(value: &'a JsonValue, names: &[&str]) -> Result<&'a [(String, JsonValue)], String> {
    let JsonValue::Object(fields) = value else {
        return Err(INVALID.to_owned());
    };
    if fields.len() != names.len()
        || names
            .iter()
            .any(|name| fields.iter().filter(|(key, _)| key == name).count() != 1)
    {
        return Err(INVALID.to_owned());
    }
    Ok(fields)
}

fn field<'a>(fields: &'a [(String, JsonValue)], name: &str) -> Result<&'a JsonValue, String> {
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .ok_or_else(|| INVALID.to_owned())
}

fn text(fields: &[(String, JsonValue)], name: &str) -> Result<String, String> {
    match field(fields, name)? {
        JsonValue::String(value) => Ok(value.clone()),
        _ => Err(INVALID.to_owned()),
    }
}

fn digest(fields: &[(String, JsonValue)], name: &str) -> Result<String, String> {
    let value = text(fields, name)?;
    if valid_digest(&value) {
        Ok(value)
    } else {
        Err(INVALID.to_owned())
    }
}

fn valid_digest(value: &str) -> bool {
    value.len() == 71
        && value.starts_with("sha256:")
        && value[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_round_trip_and_mismatch_vocabulary_are_stable() {
        let lock = ProjectLock::new(
            ToolchainIdentity::native("1.0.0", format!("sha256:{}", "a".repeat(64))),
            None,
        );
        let parsed = ProjectLock::parse(&lock.serialize()).unwrap();
        assert_eq!(parsed, lock);
        assert_eq!(parsed.verify(&lock.toolchain, None), Ok(()));
        assert_eq!(
            parsed.verify(
                &ToolchainIdentity::native("1.0.1", format!("sha256:{}", "a".repeat(64))),
                None
            ),
            Err("project-toolchain-lock-toolchain-mismatch".to_owned())
        );
        assert_eq!(
            parsed.verify(&lock.toolchain, Some(&format!("sha256:{}", "b".repeat(64)))),
            Err("project-toolchain-lock-registry-mismatch".to_owned())
        );
        assert!(
            ProjectLock::parse(&lock.serialize().replacen("\"schema\"", "\"unknown\"", 1)).is_err()
        );
        assert!(ProjectLock::parse("\u{feff}{}").is_err());
    }
}
