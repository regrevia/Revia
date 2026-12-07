//! The check-time half of the host schema registry.
//!
//! A registry artifact is a JSON document that carries host schema
//! definitions in the shape `src/host/schema-registry.js` already validates
//! and `src/host/demo-schema.js` already ships:
//!
//! ```json
//! {
//!   "schema": "revia.host-schema-definitions@0.1.0",
//!   "definitions": [
//!     {
//!       "identity": "echo",
//!       "revision": "0.1.0",
//!       "members": {"say": {"params": [{"name": "text", "type": "text.utf8"}]}}
//!     }
//!   ]
//! }
//! ```
//!
//! This module projects that document onto
//! [`DeclaredSchema`](crate::graph::DeclaredSchema): the reference is
//! `identity@revision`, each member keeps its name, its positional argument
//! names and types, and — since WP-348 — its declared `returns` type plus the
//! variants of that type's error family from the definition's `types` table.
//! Everything else a real definition carries (`access`, `resource_catalog`,
//! parameter `default` and `primary` flags) is deliberately ignored by this
//! call-shape projection, so an out-of-tree library definition can be loaded
//! without being rewritten. `parse_effect_registry` reads the access and
//! resource fields into a separate effect-contract projection.
//!
//! Parsing produces only the declaration list: this module never touches the
//! graph or the runtime. Since WP-351 a host bridge constructed with the same
//! list (`HostBackedBridge::new_with_declarations`) dispatches a declared
//! `(instance, member)` to its adapter, and still fails closed when the
//! adapter answers `UnknownOperation`. `SystemHost` and `MemoryHost` do not
//! answer declared members yet, so a declared graph admitted by
//! `--schema-registry` reaches the host boundary and fails closed there.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    canonical_json::{JsonValue, canonicalize},
    function_effect::{
        DeclaredEffectAccess, DeclaredEffectMember, DeclaredEffectRegistry, DeclaredEffectResource,
        DeclaredEffectSchema, DeclaredResourceSegment,
    },
    graph::{
        DeclaredMember, DeclaredSchema, GraphError, result_error_type_name, validate_declarations,
    },
    project::parse_json,
};

/// Artifact schema identifier written into and required from a registry file.
pub const REGISTRY_SCHEMA: &str = "revia.host-schema-definitions@0.1.0";

const INVALID: &str = "declared-schema-registry-invalid";

/// Reads a registry artifact into check-time declarations.
///
/// The document must be an object with this module's `schema` identifier and a
/// `definitions` array. Definition objects must carry a non-empty `identity`,
/// a non-empty `revision` and a non-empty `members` object; each member must
/// carry `params`, an array of objects with string `name` and `type` fields.
/// Additional definition, member and parameter fields are ignored. The result
/// is validated exactly as `check_graph_with_declared_schemas` validates
/// programmatic declarations, so duplicate references, members, parameters and
/// built-in shadowing are rejected here as `declared-schema-invalid`.
pub fn parse_registry(source: &str) -> Result<Vec<DeclaredSchema>, GraphError> {
    if source.starts_with('\u{feff}') {
        return Err(invalid("byte-order-mark-not-allowed"));
    }
    let value = parse_json(source).map_err(|_| invalid("json"))?;
    let registry = object(&value, "registry")?;
    reject_unknown_keys(registry, &["definitions", "schema"], "registry")?;
    if string_field(registry, "schema", "registry")? != REGISTRY_SCHEMA {
        return Err(invalid("schema"));
    }
    let definitions = field(registry, "definitions", "registry")?;
    let definitions = match definitions {
        JsonValue::Array(items) => items,
        _ => return Err(invalid("definitions")),
    };
    let mut declared = Vec::with_capacity(definitions.len());
    for (index, definition) in definitions.iter().enumerate() {
        declared.push(parse_definition(definition, index)?);
    }
    validate_declarations(&declared)?;
    Ok(declared)
}

/// Reads the effect half of a registry without changing the call-shape
/// projection returned by `parse_registry`. Both projections validate the same
/// artifact and use identical `identity@revision` keys.
pub fn parse_effect_registry(source: &str) -> Result<DeclaredEffectRegistry, GraphError> {
    let declarations = parse_registry(source)?;
    let value = parse_json(source).map_err(|_| invalid("json"))?;
    let registry = object(&value, "registry")?;
    let JsonValue::Array(definitions) = field(registry, "definitions", "registry")? else {
        return Err(invalid("definitions"));
    };
    let mut schemas = BTreeMap::new();
    for (index, definition) in definitions.iter().enumerate() {
        let declaration = &declarations[index];
        let path = format!("definitions[{index}]");
        let definition_fields = object(definition, &path)?;
        let resources = parse_resource_catalog(definition_fields, declaration, &path)?;
        let aliases =
            parse_resource_names(definition_fields, "resource_aliases", &resources, &path)?;
        let parents =
            parse_resource_names(definition_fields, "resource_parents", &resources, &path)?;
        for (alias, target) in &aliases {
            if alias == target || aliases.contains_key(target) {
                return Err(invalid(&format!("{path}.resource_aliases.{alias}")));
            }
        }
        for (child, parent) in &parents {
            if !resources.contains_key(child)
                || child == parent
                || aliases.contains_key(child)
                || aliases.contains_key(parent)
            {
                return Err(invalid(&format!("{path}.resource_parents.{child}")));
            }
        }
        for child in parents.keys() {
            let mut seen = BTreeSet::new();
            let mut current = Some(child.as_str());
            while let Some(constructor) = current {
                if !seen.insert(constructor) {
                    return Err(invalid(&format!("{path}.resource_parents.{child}")));
                }
                current = parents.get(constructor).map(String::as_str);
            }
        }

        let member_values = object(
            field(definition_fields, "members", &path)?,
            &format!("{path}.members"),
        )?;
        let mut members = BTreeMap::new();
        for member in &declaration.members {
            let member_path = format!("{path}.members.{}", member.name);
            let member_fields = object(
                field(member_values, &member.name, &member_path)?,
                &member_path,
            )?;
            let access_values = match field(member_fields, "access", &member_path)? {
                JsonValue::Array(values) => values,
                _ => return Err(invalid(&format!("{member_path}.access"))),
            };
            let mut accesses = Vec::with_capacity(access_values.len());
            for access in access_values {
                let JsonValue::String(access) = access else {
                    return Err(invalid(&format!("{member_path}.access")));
                };
                accesses.push(parse_effect_access(
                    access,
                    member,
                    &resources,
                    &aliases,
                    &member_path,
                )?);
            }
            members.insert(
                member.name.clone(),
                DeclaredEffectMember {
                    accesses,
                    parameters: member.parameters.iter().cloned().collect(),
                },
            );
        }
        schemas.insert(
            declaration.reference.clone(),
            DeclaredEffectSchema {
                aliases,
                members,
                parents,
                resources,
            },
        );
    }
    Ok(DeclaredEffectRegistry { schemas })
}

fn parse_resource_catalog(
    definition: &[(String, JsonValue)],
    declaration: &DeclaredSchema,
    path: &str,
) -> Result<BTreeMap<String, DeclaredEffectResource>, GraphError> {
    let mut resources = BTreeMap::new();
    let Some((_, value)) = definition.iter().find(|(key, _)| key == "resource_catalog") else {
        return Ok(resources);
    };
    for (constructor, value) in object(value, &format!("{path}.resource_catalog"))? {
        if !valid_resource_name(constructor) {
            return Err(invalid(&format!("{path}.resource_catalog.{constructor}")));
        }
        let entry_path = format!("{path}.resource_catalog.{constructor}");
        let entry = object(value, &entry_path)?;
        reject_unknown_keys(entry, &["domain_digest", "segments"], &entry_path)?;
        let domain_digest = string_field(entry, "domain_digest", &entry_path)?.to_owned();
        if !valid_digest(&domain_digest) {
            return Err(invalid(&format!("{entry_path}.domain_digest")));
        }
        let JsonValue::Array(segments) = field(entry, "segments", &entry_path)? else {
            return Err(invalid(&format!("{entry_path}.segments")));
        };
        let mut parameters = BTreeSet::new();
        let mut parsed_segments = Vec::with_capacity(segments.len());
        for segment in segments {
            let segment = object(segment, &format!("{entry_path}.segments"))?;
            reject_unknown_keys(segment, &["parameter", "type_digest"], &entry_path)?;
            let parameter = string_field(segment, "parameter", &entry_path)?;
            let type_digest = string_field(segment, "type_digest", &entry_path)?;
            if !valid_resource_name(parameter)
                || !valid_digest(type_digest)
                || !parameters.insert(parameter.to_owned())
                || !declaration
                    .members
                    .iter()
                    .any(|member| member.parameters.iter().any(|(name, _)| name == parameter))
            {
                return Err(invalid(&format!("{entry_path}.segments.{parameter}")));
            }
            parsed_segments.push(DeclaredResourceSegment {
                parameter: parameter.to_owned(),
                type_digest: type_digest.to_owned(),
            });
        }
        resources.insert(
            constructor.clone(),
            DeclaredEffectResource {
                domain_digest,
                segments: parsed_segments,
            },
        );
    }
    Ok(resources)
}

fn parse_resource_names(
    definition: &[(String, JsonValue)],
    name: &str,
    resources: &BTreeMap<String, DeclaredEffectResource>,
    path: &str,
) -> Result<BTreeMap<String, String>, GraphError> {
    let mut names = BTreeMap::new();
    let Some((_, value)) = definition.iter().find(|(key, _)| key == name) else {
        return Ok(names);
    };
    for (from, value) in object(value, &format!("{path}.{name}"))? {
        let JsonValue::String(to) = value else {
            return Err(invalid(&format!("{path}.{name}.{from}")));
        };
        if !valid_resource_name(from) || !valid_resource_name(to) || !resources.contains_key(to) {
            return Err(invalid(&format!("{path}.{name}.{from}")));
        }
        names.insert(from.clone(), to.clone());
    }
    Ok(names)
}

fn parse_effect_access(
    access: &str,
    member: &crate::graph::DeclaredMember,
    resources: &BTreeMap<String, DeclaredEffectResource>,
    aliases: &BTreeMap<String, String>,
    path: &str,
) -> Result<DeclaredEffectAccess, GraphError> {
    let Some((mode, resource)) = access.split_once(' ') else {
        return Err(invalid(&format!("{path}.access")));
    };
    if !matches!(mode, "read" | "write") {
        return Err(invalid(&format!("{path}.access")));
    }
    let (constructor, parameters) = match resource.split_once('(') {
        Some((constructor, parameters)) if parameters.ends_with(')') => (
            constructor,
            parameters[..parameters.len() - 1]
                .split(',')
                .map(str::trim)
                .filter(|parameter| !parameter.is_empty())
                .collect::<Vec<_>>(),
        ),
        Some(_) => return Err(invalid(&format!("{path}.access"))),
        None => (resource, Vec::new()),
    };
    if !valid_resource_name(constructor)
        || parameters
            .iter()
            .any(|parameter| !member.parameters.iter().any(|(name, _)| name == parameter))
    {
        return Err(invalid(&format!("{path}.access")));
    }
    let canonical = aliases.get(constructor).map_or(constructor, String::as_str);
    let Some(resource) = resources.get(canonical) else {
        return Err(invalid(&format!("{path}.access")));
    };
    let declared_parameters = parameters.iter().copied().collect::<BTreeSet<_>>();
    let catalog_parameters = resource
        .segments
        .iter()
        .map(|segment| segment.parameter.as_str())
        .collect::<BTreeSet<_>>();
    if declared_parameters != catalog_parameters || declared_parameters.len() != parameters.len() {
        return Err(invalid(&format!("{path}.access")));
    }
    Ok(DeclaredEffectAccess {
        constructor: constructor.to_owned(),
        mode: mode.to_owned(),
    })
}

fn valid_resource_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.' | b'-')
        })
}

fn valid_digest(value: &str) -> bool {
    value.len() == 71
        && value.starts_with("sha256:")
        && value[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Renders check-time declarations back into a canonical registry artifact.
///
/// The output is byte-stable for the same declarations (object keys are
/// sorted, members keep their order) and `parse_registry` reads it back to the
/// same value.
pub fn render_registry(declared: &[DeclaredSchema]) -> Result<String, GraphError> {
    let mut definitions = Vec::with_capacity(declared.len());
    for schema in declared {
        definitions.push(render_definition(schema)?);
    }
    Ok(canonicalize(&JsonValue::Object(vec![
        ("definitions".to_owned(), JsonValue::Array(definitions)),
        (
            "schema".to_owned(),
            JsonValue::String(REGISTRY_SCHEMA.to_owned()),
        ),
    ])))
}

fn parse_definition(value: &JsonValue, index: usize) -> Result<DeclaredSchema, GraphError> {
    let path = format!("definitions[{index}]");
    let definition = object(value, &path)?;
    let identity = string_field(definition, "identity", &path)?;
    let revision = string_field(definition, "revision", &path)?;
    if identity.contains('@') || identity.chars().any(char::is_whitespace) {
        return Err(invalid(&format!("{path}.identity")));
    }
    if revision.contains('@') || revision.chars().any(char::is_whitespace) {
        return Err(invalid(&format!("{path}.revision")));
    }
    let types_path = format!("{path}.types");
    let types = match definition.iter().find(|(key, _)| key == "types") {
        Some((_, value)) => Some(object(value, &types_path)?),
        None => None,
    };
    let members = object(
        field(definition, "members", &path)?,
        &format!("{path}.members"),
    )?;
    if members.is_empty() {
        return Err(invalid(&format!("{path}.members")));
    }
    let mut declared_members = Vec::with_capacity(members.len());
    for (name, member) in members {
        declared_members.push(parse_member(
            name,
            member,
            types,
            &types_path,
            &format!("{path}.members.{name}"),
        )?);
    }
    // Every `types` entry must be named by some member's result type: an entry
    // nothing names would be dropped by `render_definition`, so the artifact
    // would not round-trip through the reader unchanged.
    if let Some(types) = types {
        for (family, _) in types {
            let referenced = declared_members.iter().any(|member| {
                member.returns.as_deref().and_then(result_error_type_name) == Some(family.as_str())
            });
            if !referenced {
                return Err(invalid(&format!("{types_path}[{family}]")));
            }
        }
    }
    Ok(DeclaredSchema {
        reference: format!("{identity}@{revision}"),
        members: declared_members,
    })
}

fn parse_member(
    name: &str,
    member: &JsonValue,
    types: Option<&[(String, JsonValue)]>,
    types_path: &str,
    path: &str,
) -> Result<DeclaredMember, GraphError> {
    let entry = object(member, path)?;
    let parameters = parse_parameters(entry, path)?;
    let returns = match entry.iter().find(|(key, _)| key == "returns") {
        Some((_, JsonValue::String(value))) if !value.is_empty() => Some(value.clone()),
        Some((_, _)) => return Err(invalid(&format!("{path}.returns"))),
        None => None,
    };
    // The error family is whatever `returns` names in its second half; its
    // variants come from the definition's `types` table when that table
    // declares the family. Without a `types` entry the family is carried but
    // its variant list stays empty, which later runtime slices map to their
    // own "unknown family" error rather than guessing.
    let errors = match (returns.as_deref(), types) {
        (Some(returns), Some(types)) => match result_error_type_name(returns) {
            Some(family) => match types.iter().find(|(key, _)| key == family) {
                Some((_, declared_type)) => {
                    parse_error_variants(declared_type, &format!("{types_path}[{family}]"))?
                }
                None => Vec::new(),
            },
            None => Vec::new(),
        },
        _ => Vec::new(),
    };
    Ok(DeclaredMember {
        name: name.to_owned(),
        parameters,
        returns,
        errors,
    })
}

fn parse_error_variants(value: &JsonValue, path: &str) -> Result<Vec<String>, GraphError> {
    let entry = object(value, path)?;
    if string_field(entry, "kind", path)? != "error-sum" {
        return Err(invalid(&format!("{path}.kind")));
    }
    let variants = match field(entry, "variants", path)? {
        JsonValue::Array(items) => items,
        _ => return Err(invalid(&format!("{path}.variants"))),
    };
    let mut parsed = Vec::with_capacity(variants.len());
    for (index, variant) in variants.iter().enumerate() {
        match variant {
            JsonValue::String(value) if !value.is_empty() => parsed.push(value.clone()),
            _ => return Err(invalid(&format!("{path}.variants[{index}]"))),
        }
    }
    // An error sum with no variants could never be named by a failure; an empty
    // list would also disappear through `render_definition`, so reject it.
    if parsed.is_empty() {
        return Err(invalid(&format!("{path}.variants")));
    }
    Ok(parsed)
}

fn parse_parameters(
    member: &[(String, JsonValue)],
    path: &str,
) -> Result<Vec<(String, String)>, GraphError> {
    let parameters = field(member, "params", path)?;
    let parameters = match parameters {
        JsonValue::Array(items) => items,
        _ => return Err(invalid(&format!("{path}.params"))),
    };
    let mut parsed = Vec::with_capacity(parameters.len());
    for (index, parameter) in parameters.iter().enumerate() {
        let parameter_path = format!("{path}.params[{index}]");
        let parameter = object(parameter, &parameter_path)?;
        parsed.push((
            string_field(parameter, "name", &parameter_path)?.to_owned(),
            string_field(parameter, "type", &parameter_path)?.to_owned(),
        ));
    }
    Ok(parsed)
}

fn render_definition(schema: &DeclaredSchema) -> Result<JsonValue, GraphError> {
    let Some((identity, revision)) = schema.reference.rsplit_once('@') else {
        return Err(invalid(&schema.reference));
    };
    let mut members = Vec::with_capacity(schema.members.len());
    let mut types: Vec<(String, JsonValue)> = Vec::new();
    for member in &schema.members {
        let mut entries = vec![(
            "params".to_owned(),
            JsonValue::Array(
                member
                    .parameters
                    .iter()
                    .map(|(name, type_name)| {
                        JsonValue::Object(vec![
                            ("name".to_owned(), JsonValue::String(name.clone())),
                            ("type".to_owned(), JsonValue::String(type_name.clone())),
                        ])
                    })
                    .collect(),
            ),
        )];
        if let Some(returns) = &member.returns {
            entries.push(("returns".to_owned(), JsonValue::String(returns.clone())));
        }
        members.push((member.name.clone(), JsonValue::Object(entries)));
        // A family shared by several members is written once; validation has
        // already rejected members that disagree about its variants.
        if !member.errors.is_empty()
            && let Some(family) = member.returns.as_deref().and_then(result_error_type_name)
            && !types.iter().any(|(key, _)| key == family)
        {
            types.push((
                family.to_owned(),
                JsonValue::Object(vec![
                    ("kind".to_owned(), JsonValue::String("error-sum".to_owned())),
                    (
                        "variants".to_owned(),
                        JsonValue::Array(
                            member
                                .errors
                                .iter()
                                .map(|variant| JsonValue::String(variant.clone()))
                                .collect(),
                        ),
                    ),
                ]),
            ));
        }
    }
    let mut definition = vec![
        (
            "identity".to_owned(),
            JsonValue::String(identity.to_owned()),
        ),
        ("members".to_owned(), JsonValue::Object(members)),
        (
            "revision".to_owned(),
            JsonValue::String(revision.to_owned()),
        ),
    ];
    if !types.is_empty() {
        definition.push(("types".to_owned(), JsonValue::Object(types)));
    }
    Ok(JsonValue::Object(definition))
}

fn object<'a>(value: &'a JsonValue, path: &str) -> Result<&'a [(String, JsonValue)], GraphError> {
    match value {
        JsonValue::Object(entries) => {
            let mut seen = std::collections::BTreeSet::new();
            for (key, _) in entries {
                if !seen.insert(key.as_str()) {
                    return Err(invalid(&format!("{path}.{key}")));
                }
            }
            Ok(entries)
        }
        _ => Err(invalid(path)),
    }
}

fn reject_unknown_keys(
    entries: &[(String, JsonValue)],
    known: &[&str],
    path: &str,
) -> Result<(), GraphError> {
    for (key, _) in entries {
        if !known.contains(&key.as_str()) {
            return Err(invalid(&format!("{path}.{key}")));
        }
    }
    Ok(())
}

fn field<'a>(
    entries: &'a [(String, JsonValue)],
    name: &str,
    path: &str,
) -> Result<&'a JsonValue, GraphError> {
    entries
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .ok_or_else(|| invalid(&format!("{path}.{name}")))
}

fn string_field<'a>(
    entries: &'a [(String, JsonValue)],
    name: &str,
    path: &str,
) -> Result<&'a str, GraphError> {
    match field(entries, name, path)? {
        JsonValue::String(value) if !value.is_empty() => Ok(value),
        _ => Err(invalid(&format!("{path}.{name}"))),
    }
}

fn invalid(path: &str) -> GraphError {
    GraphError::new(INVALID).with_actual(path.to_owned())
}
