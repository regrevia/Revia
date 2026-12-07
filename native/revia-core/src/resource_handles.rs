//! Ownership validation for the handle subset of `re.concurrency-contract@0.1.0`.
//!
//! This is deliberately not a second concurrency-plan lowerer: scheduling,
//! effect ordering, and resource-overlap checks remain separate concerns.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    canonical_json::JsonValue,
    project::{ProjectError, array, exact_object, require_object_fields, string},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceHandleDiagnostic {
    pub code: String,
    pub details: Vec<(String, JsonValue)>,
}

impl ResourceHandleDiagnostic {
    fn new(code: &str) -> Self {
        Self {
            code: code.to_owned(),
            details: Vec::new(),
        }
    }

    fn with_detail(mut self, name: &str, value: JsonValue) -> Self {
        self.details.push((name.to_owned(), value));
        self
    }

    fn text(self, name: &str, value: &str) -> Self {
        self.with_detail(name, JsonValue::String(value.to_owned()))
    }

    pub fn to_json(&self) -> JsonValue {
        let mut fields = vec![("code".to_owned(), JsonValue::String(self.code.clone()))];
        fields.extend(self.details.clone());
        JsonValue::Object(fields)
    }
}

impl From<ProjectError> for ResourceHandleDiagnostic {
    fn from(error: ProjectError) -> Self {
        Self::new(&error.code)
    }
}

#[derive(Clone, Debug)]
struct Handle {
    id: String,
    owner: String,
    used_by: BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct Branch {
    id: String,
    effects: Vec<Effect>,
}

#[derive(Clone, Debug)]
struct Effect {
    after: BTreeSet<String>,
    handles: Vec<String>,
    id: String,
}

pub fn validate_resource_handle_ownership(
    input: &JsonValue,
) -> Result<(), ResourceHandleDiagnostic> {
    let root = exact_object(input, &["kind", "region", "schema"])?;
    if string(&root, "schema")? != "re.concurrency-contract@0.1.0" {
        return Err(ResourceHandleDiagnostic::new(
            "unsupported-concurrency-contract",
        ));
    }
    if string(&root, "kind")? != "par" {
        return Err(ResourceHandleDiagnostic::new(
            "unsupported-concurrency-kind",
        ));
    }
    let region = exact_object(
        root["region"],
        &[
            "branches",
            "cancel_reason_type",
            "deadline",
            "handles",
            "id",
            "join_type",
            "task_outcome_digest",
        ],
    )?;
    let owner_region = string(&region, "id")?.to_owned();
    if !valid_id(&owner_region) {
        return Err(ResourceHandleDiagnostic::new("invalid-par-region-id"));
    }
    let branch_values = array(&region, "branches")?;
    if branch_values.len() < 2 {
        return Err(ResourceHandleDiagnostic::new("par-requires-two-branches"));
    }
    let mut branches = branch_values
        .iter()
        .map(parse_branch)
        .collect::<Result<Vec<_>, ResourceHandleDiagnostic>>()?;
    branches.sort_by(|left, right| left.id.as_bytes().cmp(right.id.as_bytes()));
    let branch_ids = branches
        .iter()
        .map(|branch| branch.id.clone())
        .collect::<BTreeSet<_>>();
    if branch_ids.len() != branches.len() {
        return Err(ResourceHandleDiagnostic::new("duplicate-par-branch"));
    }
    if branch_ids.contains("parent") {
        return Err(ResourceHandleDiagnostic::new("reserved-par-branch-id"));
    }

    let mut handles = Vec::new();
    let mut handle_ids = BTreeSet::new();
    for value in array(&region, "handles")? {
        let fields = exact_object(value, &["closed_by", "escapes", "id", "owner", "used_by"])?;
        let id = string(&fields, "id")?.to_owned();
        if !valid_id(&id) {
            return Err(ResourceHandleDiagnostic::new("invalid-resource-handle-id"));
        }
        if !handle_ids.insert(id.clone()) {
            return Err(
                ResourceHandleDiagnostic::new("duplicate-resource-handle").text("handle", &id)
            );
        }
        let owner = string(&fields, "owner")?.to_owned();
        if owner != "parent" && !branch_ids.contains(&owner) {
            return Err(
                ResourceHandleDiagnostic::new("resource-handle-owner-not-found")
                    .text("handle", &id),
            );
        }
        let used_by = strings(&fields, "used_by")?;
        if used_by.iter().any(|branch| !branch_ids.contains(branch)) {
            return Err(
                ResourceHandleDiagnostic::new("resource-handle-user-not-found").text("handle", &id),
            );
        }
        if owner != "parent" && fields["escapes"] != &JsonValue::Bool(false) {
            return Err(ResourceHandleDiagnostic::new("child-resource-escape")
                .text("handle", &id)
                .text("owner", &owner)
                .text("owner_region", &owner_region)
                .with_detail(
                    "illegal_use",
                    JsonValue::Object(vec![
                        (
                            "kind".to_owned(),
                            JsonValue::String("region-exit".to_owned()),
                        ),
                        ("region".to_owned(), JsonValue::String(owner_region.clone())),
                    ]),
                ));
        }
        if owner == "parent" {
            if !matches!(fields["escapes"], JsonValue::Bool(_)) {
                return Err(
                    ResourceHandleDiagnostic::new("invalid-resource-handle").text("handle", &id)
                );
            }
            if fields["closed_by"] != &JsonValue::Null {
                return Err(
                    ResourceHandleDiagnostic::new("parent-resource-closed-by-child")
                        .text("handle", &id)
                        .text("owner", &owner)
                        .text("owner_region", &owner_region)
                        .with_detail("branch", fields["closed_by"].clone()),
                );
            }
        } else {
            let non_owners = used_by
                .iter()
                .filter(|branch| *branch != &owner)
                .cloned()
                .collect::<Vec<_>>();
            let close_mismatch = match &fields["closed_by"] {
                JsonValue::String(closed_by) => closed_by != &owner,
                _ => true,
            };
            if !non_owners.is_empty() || close_mismatch {
                return Err(
                    ResourceHandleDiagnostic::new("child-resource-lifetime-violation")
                        .text("handle", &id)
                        .text("owner", &owner)
                        .text("owner_region", &owner_region)
                        .with_detail(
                            "illegal_use",
                            JsonValue::Object(vec![
                                (
                                    "branches".to_owned(),
                                    JsonValue::Array(
                                        non_owners.into_iter().map(JsonValue::String).collect(),
                                    ),
                                ),
                                ("closed_by".to_owned(), fields["closed_by"].clone()),
                            ]),
                        ),
                );
            }
        }
        handles.push(Handle { id, owner, used_by });
    }

    let mut actual = handles
        .iter()
        .map(|handle| (handle.id.clone(), BTreeSet::new()))
        .collect::<BTreeMap<_, _>>();
    for branch in &branches {
        for effect in &branch.effects {
            for handle_id in &effect.handles {
                let Some(handle) = handles.iter().find(|handle| &handle.id == handle_id) else {
                    return Err(ResourceHandleDiagnostic::new("resource-handle-not-found")
                        .text("effect", &effect.id)
                        .text("handle", handle_id));
                };
                if !handle.used_by.contains(&branch.id) {
                    return Err(
                        ResourceHandleDiagnostic::new("undeclared-resource-handle-use")
                            .text("branch", &branch.id)
                            .text("effect", &effect.id)
                            .text("handle", handle_id)
                            .text("owner", &handle.owner)
                            .text("owner_region", &owner_region),
                    );
                }
                actual.get_mut(handle_id).unwrap().insert(branch.id.clone());
            }
        }
    }
    for handle in &handles {
        let actual = actual.get(&handle.id).unwrap();
        if actual != &handle.used_by {
            return Err(
                ResourceHandleDiagnostic::new("resource-handle-use-mismatch")
                    .text("handle", &handle.id)
                    .text("owner", &handle.owner)
                    .text("owner_region", &owner_region)
                    .with_detail(
                        "declared",
                        JsonValue::Array(
                            handle
                                .used_by
                                .iter()
                                .cloned()
                                .map(JsonValue::String)
                                .collect(),
                        ),
                    )
                    .with_detail(
                        "actual",
                        JsonValue::Array(actual.iter().cloned().map(JsonValue::String).collect()),
                    ),
            );
        }
    }
    Ok(())
}

fn parse_branch(value: &JsonValue) -> Result<Branch, ResourceHandleDiagnostic> {
    let fields = exact_object(
        value,
        &[
            "control_path",
            "effects",
            "id",
            "identity",
            "nested_regions",
            "output_type",
        ],
    )?;
    require_object_fields(
        &fields,
        &["effects", "id", "output_type"],
        "invalid-par-branch",
    )?;
    let id = string(&fields, "id")?.to_owned();
    if !valid_id(&id) {
        return Err(ResourceHandleDiagnostic::new("invalid-par-branch-id"));
    }
    let effects = array(&fields, "effects")?
        .iter()
        .map(|value| {
            let fields = exact_object(
                value,
                &[
                    "after",
                    "cancellation",
                    "control_path",
                    "footprint",
                    "id",
                    "operation_digest",
                ],
            )?;
            require_object_fields(
                &fields,
                &[
                    "after",
                    "cancellation",
                    "footprint",
                    "id",
                    "operation_digest",
                ],
                "invalid-branch-effect",
            )?;
            let id = string(&fields, "id")?.to_owned();
            if !valid_id(&id) {
                return Err(ResourceHandleDiagnostic::new("invalid-branch-effect-id"));
            }
            if !valid_digest(string(&fields, "operation_digest")?) {
                return Err(ResourceHandleDiagnostic::new(
                    "effect-requires-exact-operation",
                ));
            }
            if !matches!(
                string(&fields, "cancellation")?,
                "cooperative" | "complete-before-join"
            ) {
                return Err(
                    ResourceHandleDiagnostic::new("invalid-effect-cancellation-mode")
                        .text("effect", &id),
                );
            }
            if fields.contains_key("control_path") {
                return Err(
                    ResourceHandleDiagnostic::new("unprojected-match-effect-path")
                        .text("effect", &id),
                );
            }
            let after = unique_after(&fields)?;
            let accesses = array(&fields, "footprint")?;
            if accesses.is_empty() {
                return Err(
                    ResourceHandleDiagnostic::new("effect-requires-resource-footprint")
                        .text("effect", &id),
                );
            }
            let mut handles = Vec::new();
            for access in accesses {
                let fields = exact_object(access, &["handle", "mode", "resource"])?;
                if !matches!(string(&fields, "mode")?, "read" | "write") {
                    return Err(ResourceHandleDiagnostic::new(
                        "invalid-resource-access-mode",
                    ));
                }
                validate_resource(fields.get("resource").unwrap())?;
                match fields.get("handle") {
                    Some(JsonValue::String(handle)) => handles.push(handle.clone()),
                    Some(JsonValue::Null) => {}
                    _ => {
                        return Err(ResourceHandleDiagnostic::new(
                            "invalid-resource-handle-reference",
                        ));
                    }
                }
            }
            Ok(Effect { after, handles, id })
        })
        .collect::<Result<Vec<_>, ResourceHandleDiagnostic>>()?;
    validate_effect_order(&id, &effects)?;
    Ok(Branch { id, effects })
}

fn validate_effect_order(branch: &str, effects: &[Effect]) -> Result<(), ResourceHandleDiagnostic> {
    for effect in effects {
        for dependency in &effect.after {
            if !effects.iter().any(|candidate| candidate.id == *dependency) {
                return Err(
                    ResourceHandleDiagnostic::new("cross-branch-or-unknown-effect-order")
                        .text("branch", branch)
                        .text("dependency", dependency)
                        .text("effect", &effect.id),
                );
            }
        }
    }
    let by_id = effects
        .iter()
        .map(|effect| (effect.id.clone(), effect))
        .collect::<BTreeMap<_, _>>();
    if by_id.len() != effects.len() {
        let duplicate = effects
            .iter()
            .find(|effect| {
                effects
                    .iter()
                    .filter(|candidate| candidate.id == effect.id)
                    .count()
                    > 1
            })
            .unwrap();
        return Err(ResourceHandleDiagnostic::new("duplicate-branch-effect")
            .text("branch", branch)
            .text("effect", &duplicate.id));
    }
    let mut completed = BTreeSet::new();
    let mut remaining = by_id.keys().cloned().collect::<BTreeSet<_>>();
    while let Some(ready) = remaining
        .iter()
        .find(|id| {
            by_id[*id]
                .after
                .iter()
                .all(|dependency| completed.contains(dependency))
        })
        .cloned()
    {
        remaining.remove(&ready);
        completed.insert(ready);
    }
    if !remaining.is_empty() {
        return Err(ResourceHandleDiagnostic::new("effect-order-cycle").text("branch", branch));
    }
    Ok(())
}

fn unique_after(
    fields: &BTreeMap<String, &JsonValue>,
) -> Result<BTreeSet<String>, ResourceHandleDiagnostic> {
    let mut names = BTreeSet::new();
    for value in array(fields, "after")? {
        let JsonValue::String(name) = value else {
            return Err(ResourceHandleDiagnostic::new(
                "invalid-effect-order-dependency",
            ));
        };
        if !valid_id(name) {
            return Err(ResourceHandleDiagnostic::new(
                "invalid-effect-order-dependency",
            ));
        }
        if !names.insert(name.to_owned()) {
            return Err(ResourceHandleDiagnostic::new(
                "duplicate-effect-order-dependency",
            ));
        }
    }
    Ok(names)
}

fn validate_resource(value: &JsonValue) -> Result<(), ResourceHandleDiagnostic> {
    let fields = exact_object(value, &["domain_digest", "segments"])?;
    require_object_fields(
        &fields,
        &["domain_digest", "segments"],
        "invalid-resource-key",
    )?;
    if !valid_digest(string(&fields, "domain_digest")?) {
        return Err(ResourceHandleDiagnostic::new(
            "invalid-resource-domain-digest",
        ));
    }
    match fields.get("segments").unwrap() {
        JsonValue::Null => Ok(()),
        JsonValue::Array(segments) => {
            for segment in segments {
                let fields = exact_object(segment, &["canonical_hex", "type_digest"])?;
                require_object_fields(
                    &fields,
                    &["canonical_hex", "type_digest"],
                    "invalid-resource-key-segment",
                )?;
                let hex = string(&fields, "canonical_hex")?;
                if hex.len() % 2 != 0
                    || !hex
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                    || !valid_digest(string(&fields, "type_digest")?)
                {
                    return Err(ResourceHandleDiagnostic::new(
                        "invalid-resource-key-segment",
                    ));
                }
            }
            Ok(())
        }
        _ => Err(ResourceHandleDiagnostic::new(
            "invalid-resource-key-segments",
        )),
    }
}

fn valid_digest(value: &str) -> bool {
    value.len() == 71
        && value.starts_with("sha256:")
        && value[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn strings(
    fields: &BTreeMap<String, &JsonValue>,
    name: &str,
) -> Result<BTreeSet<String>, ResourceHandleDiagnostic> {
    let values = array(fields, name)?;
    let mut result = BTreeSet::new();
    for value in values {
        let JsonValue::String(value) = value else {
            return Err(ResourceHandleDiagnostic::new("resource-handle-user"));
        };
        if !valid_id(value) || !result.insert(value.clone()) {
            return Err(ResourceHandleDiagnostic::new("resource-handle-user"));
        }
    }
    Ok(result)
}

fn valid_id(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.' | b'-')
        })
}
