use std::collections::{BTreeMap, BTreeSet};

use crate::{
    canonical_json::{JsonValue, canonicalize},
    digest::sha256_hex,
    project::{
        ProjectError, array, exact_object, require_object_fields, string, valid_binding,
        valid_digest, valid_name,
    },
};

pub const FUNCTION_DECLARATION_SCHEMA: &str = "re.function-declaration@0.2.0";
pub const FUNCTION_EFFECT_INTERFACE_SCHEMA: &str = "re.function-effect-interface@0.1.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredCapability {
    pub member: String,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceSegment {
    pub canonical_hex: String,
    pub type_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectResource {
    pub domain_digest: String,
    pub segments: Option<Vec<ResourceSegment>>,
    pub segments_present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredEffect {
    pub access: String,
    pub resource: EffectResource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionRequirements {
    pub capabilities: Vec<RequiredCapability>,
    pub effects: Vec<RequiredEffect>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionEffectInterface {
    pub error_type: Option<JsonValue>,
    pub input_type: Option<JsonValue>,
    pub module: String,
    pub name: String,
    pub output_type: Option<JsonValue>,
    pub requires: FunctionRequirements,
    pub return_type: Option<String>,
}

/// Effect declarations projected from the same host-schema artifact used for
/// call checking. Call-shape and effect projections stay separate so existing
/// `DeclaredSchema` consumers do not acquire a new runtime contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredEffectRegistry {
    pub schemas: BTreeMap<String, DeclaredEffectSchema>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredEffectSchema {
    pub aliases: BTreeMap<String, String>,
    pub members: BTreeMap<String, DeclaredEffectMember>,
    pub parents: BTreeMap<String, String>,
    pub resources: BTreeMap<String, DeclaredEffectResource>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredEffectMember {
    pub accesses: Vec<DeclaredEffectAccess>,
    pub parameters: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredEffectAccess {
    pub constructor: String,
    pub mode: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredEffectResource {
    pub domain_digest: String,
    pub segments: Vec<DeclaredResourceSegment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredResourceSegment {
    pub parameter: String,
    pub type_digest: String,
}

impl DeclaredEffectRegistry {
    fn footprints(
        &self,
        reference: &str,
        member: &str,
        arguments: &BTreeMap<String, JsonValue>,
    ) -> Result<Vec<Footprint>, ProjectError> {
        let schema = self
            .schemas
            .get(reference)
            .ok_or_else(|| ProjectError::new("function-capability-not-declared"))?;
        let declaration = schema
            .members
            .get(member)
            .ok_or_else(|| ProjectError::new("function-capability-not-declared"))?;
        declaration
            .accesses
            .iter()
            .map(|access| {
                let constructor = schema
                    .aliases
                    .get(&access.constructor)
                    .unwrap_or(&access.constructor);
                let resource = schema
                    .resources
                    .get(constructor)
                    .ok_or_else(|| ProjectError::new("function-resource-schema-mismatch"))?;
                let mut segments = Some(Vec::new());
                for segment in &resource.segments {
                    let Some(JsonValue::String(value)) = arguments.get(&segment.parameter) else {
                        segments = None;
                        break;
                    };
                    segments.as_mut().unwrap().push(ResourceSegment {
                        canonical_hex: value
                            .as_bytes()
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect(),
                        type_digest: segment.type_digest.clone(),
                    });
                }
                Ok(Footprint {
                    mode: access.mode.clone(),
                    domain: resource.domain_digest.clone(),
                    constructors: BTreeSet::from([constructor.clone()]),
                    segments,
                })
            })
            .collect()
    }

    fn resource_domains(
        &self,
        reference: &str,
        constructor: &str,
    ) -> Result<BTreeSet<String>, ProjectError> {
        let schema = self
            .schemas
            .get(reference)
            .ok_or_else(|| ProjectError::new("function-resource-schema-mismatch"))?;
        let canonical = schema
            .aliases
            .get(constructor)
            .map_or(constructor, String::as_str);
        let mut current = Some(canonical);
        let mut domains = BTreeSet::new();
        let mut visited = BTreeSet::new();
        while let Some(constructor) = current {
            if !visited.insert(constructor) {
                return Err(ProjectError::new("function-resource-schema-mismatch"));
            }
            let resource = schema
                .resources
                .get(constructor)
                .ok_or_else(|| ProjectError::new("function-resource-schema-mismatch"))?;
            domains.insert(resource.domain_digest.clone());
            current = schema.parents.get(constructor).map(String::as_str);
        }
        Ok(domains)
    }
}

impl FunctionEffectInterface {
    pub fn digest(&self) -> String {
        format!(
            "sha256:{}",
            sha256_hex(canonicalize(&self.to_json()).as_bytes())
        )
    }

    pub fn to_json(&self) -> JsonValue {
        let mut fields = vec![
            ("module", JsonValue::String(self.module.clone())),
            ("name", JsonValue::String(self.name.clone())),
            ("requires", requirements_json(&self.requires)),
            (
                "schema",
                JsonValue::String(FUNCTION_EFFECT_INTERFACE_SCHEMA.to_owned()),
            ),
        ];
        for (name, value) in [
            ("error_type", &self.error_type),
            ("input_type", &self.input_type),
            ("output_type", &self.output_type),
        ] {
            if let Some(value) = value {
                fields.push((name, value.clone()));
            }
        }
        if let Some(return_type) = &self.return_type {
            fields.push(("return_type", JsonValue::String(return_type.clone())));
        }
        JsonValue::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }
}

pub fn parse_interface(value: &JsonValue) -> Result<FunctionEffectInterface, ProjectError> {
    parse_interface_with_registry(value, None)
}

pub fn parse_interface_with_registry(
    value: &JsonValue,
    registry: Option<&DeclaredEffectRegistry>,
) -> Result<FunctionEffectInterface, ProjectError> {
    let fields = exact_object(
        value,
        &[
            "error_type",
            "input_type",
            "module",
            "name",
            "output_type",
            "requires",
            "return_type",
            "schema",
        ],
    )?;
    require_object_fields(
        &fields,
        &["module", "name", "requires", "schema"],
        "invalid-function-effect-contract",
    )?;
    if string(&fields, "schema")? != FUNCTION_EFFECT_INTERFACE_SCHEMA {
        return Err(ProjectError::new("invalid-function-effect-contract"));
    }
    let module = string(&fields, "module")?.to_owned();
    let name = string(&fields, "name")?.to_owned();
    if !valid_name(&module) || !valid_binding(&name) {
        return Err(ProjectError::new("invalid-function-effect-interface"));
    }
    let return_type = match fields.get("return_type") {
        Some(JsonValue::String(value)) => Some(value.clone()),
        Some(_) => return Err(ProjectError::new("invalid-function-effect-interface")),
        None => None,
    };
    for field in ["error_type", "input_type", "output_type"] {
        if let Some(value) = fields.get(field) {
            validate_type_reference(value, 0)
                .map_err(|_| ProjectError::new("invalid-function-effect-interface"))?;
        }
    }
    Ok(FunctionEffectInterface {
        error_type: optional_json(&fields, "error_type"),
        input_type: optional_json(&fields, "input_type"),
        module,
        name,
        output_type: optional_json(&fields, "output_type"),
        requires: parse_requirements(fields["requires"], registry)?,
        return_type,
    })
}

pub fn validate_declaration(
    value: &JsonValue,
) -> Result<(FunctionEffectInterface, Vec<String>), ProjectError> {
    validate_declaration_with_registry(value, None)
}

pub fn validate_declaration_with_registry(
    value: &JsonValue,
    registry: Option<&DeclaredEffectRegistry>,
) -> Result<(FunctionEffectInterface, Vec<String>), ProjectError> {
    validate_declaration_with_registry_and_arguments(value, registry, &BTreeMap::new())
}

pub fn validate_declaration_with_registry_and_arguments(
    value: &JsonValue,
    registry: Option<&DeclaredEffectRegistry>,
    resource_arguments: &BTreeMap<String, BTreeMap<String, JsonValue>>,
) -> Result<(FunctionEffectInterface, Vec<String>), ProjectError> {
    let fields = exact_object(
        value,
        &[
            "body",
            "error_type",
            "input_type",
            "module",
            "name",
            "output_type",
            "requires",
            "schema",
        ],
    )?;
    require_object_fields(
        &fields,
        &[
            "body",
            "error_type",
            "input_type",
            "module",
            "name",
            "output_type",
            "requires",
            "schema",
        ],
        "invalid-function-effect-contract",
    )?;
    if string(&fields, "schema")? != FUNCTION_DECLARATION_SCHEMA {
        return Err(ProjectError::new("unsupported-function-declaration"));
    }
    let module = string(&fields, "module")?.to_owned();
    let name = string(&fields, "name")?.to_owned();
    if !valid_name(&module) || !valid_binding(&name) {
        return Err(ProjectError::new("invalid-function-identity"));
    }
    for field in ["error_type", "input_type", "output_type"] {
        validate_type_reference(fields[field], 0)
            .map_err(|_| ProjectError::new("invalid-function-effect-interface"))?;
    }
    let requires = parse_requirements(fields["requires"], registry)?;
    let body = exact_object(
        fields["body"],
        &["calls", "capability_calls", "control_flow", "effect_edges"],
    )?;
    require_object_fields(
        &body,
        &["calls", "capability_calls", "control_flow", "effect_edges"],
        "invalid-function-effect-contract",
    )?;
    let calls = array(&body, "calls")?
        .iter()
        .map(|value| match value {
            JsonValue::String(name) if valid_name(name) => Ok(name.clone()),
            _ => Err(ProjectError::new("invalid-function-call")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if calls.iter().collect::<BTreeSet<_>>().len() != calls.len() {
        return Err(ProjectError::new("duplicate-function-call"));
    }
    let capability_calls = array(&body, "capability_calls")?;
    if resource_arguments.keys().any(|wanted| {
        !capability_calls.iter().any(|call| {
            matches!(call, JsonValue::Object(fields) if fields.iter().any(|(key, value)|
                key == "id" && matches!(value, JsonValue::String(id) if id == wanted)))
        })
    }) {
        return Err(ProjectError::new("invalid-function-resource-arguments"));
    }
    for call in capability_calls {
        validate_body_call(call, &requires, registry, resource_arguments)
            .map_err(|error| call_details(call, &module, &name, error))?;
    }
    Ok((
        FunctionEffectInterface {
            error_type: optional_json(&fields, "error_type"),
            input_type: optional_json(&fields, "input_type"),
            module,
            name,
            output_type: optional_json(&fields, "output_type"),
            requires,
            return_type: None,
        },
        calls,
    ))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReviewCapability {
    pub instance: String,
    pub member: String,
    pub reference: String,
    pub uid: String,
}

pub fn validate_declaration_with_review(
    value: &JsonValue,
    review: &BTreeSet<ReviewCapability>,
) -> Result<(FunctionEffectInterface, Vec<String>), ProjectError> {
    validate_declaration_with_review_and_registry(value, review, None)
}

pub fn validate_declaration_with_review_and_registry(
    value: &JsonValue,
    review: &BTreeSet<ReviewCapability>,
    registry: Option<&DeclaredEffectRegistry>,
) -> Result<(FunctionEffectInterface, Vec<String>), ProjectError> {
    let validated = validate_declaration_with_registry(value, registry)?;
    let fields = exact_object(
        value,
        &[
            "body",
            "error_type",
            "input_type",
            "module",
            "name",
            "output_type",
            "requires",
            "schema",
        ],
    )?;
    let body = exact_object(
        fields["body"],
        &["calls", "capability_calls", "control_flow", "effect_edges"],
    )?;
    for call in array(&body, "capability_calls")? {
        let fields = exact_object(
            call,
            &[
                "capability",
                "error_type",
                "id",
                "input_type",
                "node_uid",
                "output_type",
                "resource",
            ],
        )?;
        let capability = exact_object(fields["capability"], &["instance", "member", "reference"])?;
        let uid = string(&fields, "node_uid")?;
        let instance = string(&capability, "instance")?;
        let member = string(&capability, "member")?;
        let reference = string(&capability, "reference")?;
        let candidates = review
            .iter()
            .filter(|entry| {
                entry.uid == uid && entry.member == member && entry.reference == reference
            })
            .collect::<Vec<_>>();
        if candidates.len() != 1
            || candidates[0]
                .instance
                .rsplit('.')
                .next()
                .map(|name| format!("@{name}"))
                != Some(instance.to_owned())
        {
            return Err(call_details(
                call,
                &validated.0.module,
                &validated.0.name,
                ProjectError::new("function-capability-review-mismatch")
                    .with_detail("node_uid", uid),
            ));
        }
    }
    Ok(validated)
}

pub fn requirements_contains(outer: &FunctionRequirements, inner: &FunctionRequirements) -> bool {
    inner.capabilities.iter().all(|capability| {
        outer.capabilities.iter().any(|allowed| {
            allowed.reference == capability.reference && allowed.member == capability.member
        })
    }) && inner.effects.iter().all(|required| {
        outer
            .effects
            .iter()
            .any(|allowed| effect_contains(allowed, &required.access, &required.resource))
    })
}

fn validate_body_call(
    call: &JsonValue,
    requires: &FunctionRequirements,
    registry: Option<&DeclaredEffectRegistry>,
    resource_arguments: &BTreeMap<String, BTreeMap<String, JsonValue>>,
) -> Result<(), ProjectError> {
    let fields = exact_object(
        call,
        &[
            "capability",
            "error_type",
            "id",
            "input_type",
            "node_uid",
            "output_type",
            "resource",
        ],
    )?;
    require_object_fields(
        &fields,
        &[
            "capability",
            "error_type",
            "id",
            "input_type",
            "node_uid",
            "output_type",
            "resource",
        ],
        "invalid-function-capability-call",
    )?;
    for (field, code) in [
        ("input_type", "invalid-function-capability-input-type"),
        ("output_type", "invalid-function-capability-output-type"),
        ("error_type", "invalid-function-capability-error-type"),
    ] {
        validate_type_reference(fields[field], 0).map_err(|_| ProjectError::new(code))?;
    }
    let capability = exact_object(fields["capability"], &["instance", "member", "reference"])?;
    require_object_fields(
        &capability,
        &["instance", "member", "reference"],
        "invalid-function-capability",
    )?;
    let reference = string(&capability, "reference")?;
    let member = string(&capability, "member")?;
    if !requires
        .capabilities
        .iter()
        .any(|allowed| allowed.reference == reference && allowed.member == member)
    {
        return Err(ProjectError::new("function-capability-not-declared"));
    }
    let resource = exact_object(fields["resource"], &["access", "constructor"])?;
    require_object_fields(
        &resource,
        &["access", "constructor"],
        "invalid-function-resource",
    )?;
    let constructor = string(&resource, "constructor")?;
    let access = string(&resource, "access")?;
    let call_id = string(&fields, "id")?;
    let empty = BTreeMap::new();
    let concrete = resource_arguments.get(call_id).unwrap_or(&empty);
    validate_resource_arguments(reference, member, registry, concrete)?;
    let footprints = catalog_footprints(reference, member, registry, concrete)?;
    let resource_matches =
        if registry.is_some_and(|registry| registry.schemas.contains_key(reference)) {
            let domains = registry.unwrap().resource_domains(reference, constructor)?;
            footprints
                .iter()
                .any(|footprint| domains.contains(&footprint.domain))
                && footprints.iter().all(|footprint| footprint.mode == access)
        } else {
            footprints.iter().any(|footprint| {
                footprint.mode == access && footprint.constructors.contains(constructor)
            })
        };
    if !resource_matches {
        return Err(ProjectError::new("function-resource-schema-mismatch"));
    }
    for footprint in footprints {
        let actual = EffectResource {
            domain_digest: footprint.domain,
            segments: footprint.segments,
            segments_present: true,
        };
        if !requires
            .effects
            .iter()
            .any(|allowed| effect_contains(allowed, &footprint.mode, &actual))
        {
            return Err(ProjectError::new("function-effect-not-declared")
                .with_detail("actual_access", &footprint.mode)
                .with_detail("actual_domain_digest", &actual.domain_digest));
        }
    }
    Ok(())
}

fn validate_resource_arguments(
    reference: &str,
    member: &str,
    registry: Option<&DeclaredEffectRegistry>,
    arguments: &BTreeMap<String, JsonValue>,
) -> Result<(), ProjectError> {
    if arguments.is_empty() {
        return Ok(());
    }
    if matches!(
        reference,
        "fs.read@0.1.0" | "fs.write@0.1.0" | "process.args@0.1.0" | "process.stdout@0.1.0"
    ) {
        return Err(ProjectError::new("invalid-function-resource-arguments"));
    }
    let declaration = registry
        .and_then(|registry| registry.schemas.get(reference))
        .and_then(|schema| schema.members.get(member))
        .ok_or_else(|| ProjectError::new("function-capability-not-declared"))?;
    for (name, value) in arguments {
        let Some(type_name) = declaration.parameters.get(name) else {
            return Err(ProjectError::new("invalid-function-resource-arguments"));
        };
        if !matches!(type_name.as_str(), "fs.path" | "text.utf8")
            || !matches!(value, JsonValue::String(_))
        {
            return Err(ProjectError::new("invalid-function-resource-argument-type"));
        }
    }
    Ok(())
}

struct Footprint {
    mode: String,
    domain: String,
    constructors: BTreeSet<String>,
    segments: Option<Vec<ResourceSegment>>,
}

fn catalog_footprints(
    reference: &str,
    member: &str,
    registry: Option<&DeclaredEffectRegistry>,
    arguments: &BTreeMap<String, JsonValue>,
) -> Result<Vec<Footprint>, ProjectError> {
    let (mode, domain, constructors, segments) = match (reference, member) {
        ("process.stdout@0.1.0", "write") => (
            "write",
            format!("sha256:{}", "2".repeat(64)),
            BTreeSet::from(["process.stdout".to_owned()]),
            Some(Vec::new()),
        ),
        ("process.args@0.1.0", "read") => (
            "read",
            format!("sha256:{}", "1".repeat(64)),
            BTreeSet::from(["process.argv".to_owned()]),
            Some(Vec::new()),
        ),
        ("fs.read@0.1.0", "read_file") | ("fs.write@0.1.0", "write_file") => (
            if reference.starts_with("fs.read") {
                "read"
            } else {
                "write"
            },
            format!("sha256:{}", "3".repeat(64)),
            BTreeSet::from(["fs.file".to_owned(), "fs.storage".to_owned()]),
            None,
        ),
        _ => {
            return registry.map_or_else(
                || Err(ProjectError::new("function-capability-not-declared")),
                |registry| registry.footprints(reference, member, arguments),
            );
        }
    };
    Ok(vec![Footprint {
        mode: mode.to_owned(),
        domain,
        constructors,
        segments,
    }])
}

fn parse_requirements(
    value: &JsonValue,
    registry: Option<&DeclaredEffectRegistry>,
) -> Result<FunctionRequirements, ProjectError> {
    let fields = exact_object(value, &["capabilities", "effects"])?;
    require_object_fields(
        &fields,
        &["capabilities", "effects"],
        "invalid-function-required-contract",
    )?;
    let mut capabilities = array(&fields, "capabilities")?
        .iter()
        .map(|value| parse_capability(value, registry))
        .collect::<Result<Vec<_>, _>>()?;
    let mut capability_keys = BTreeSet::new();
    if capabilities
        .iter()
        .any(|entry| !capability_keys.insert((entry.reference.clone(), entry.member.clone())))
    {
        return Err(ProjectError::new("duplicate-function-required-capability"));
    }
    capabilities.sort_by(|left, right| {
        left.reference
            .as_bytes()
            .cmp(right.reference.as_bytes())
            .then_with(|| left.member.as_bytes().cmp(right.member.as_bytes()))
    });
    let mut effects = array(&fields, "effects")?
        .iter()
        .map(parse_effect)
        .collect::<Result<Vec<_>, _>>()?;
    let mut effect_keys = BTreeSet::new();
    if effects
        .iter()
        .any(|entry| !effect_keys.insert(canonicalize(&effect_json(entry))))
    {
        return Err(ProjectError::new("duplicate-function-required-effect"));
    }
    effects.sort_by_key(|entry| canonicalize(&effect_json(entry)));
    Ok(FunctionRequirements {
        capabilities,
        effects,
    })
}

fn parse_capability(
    value: &JsonValue,
    registry: Option<&DeclaredEffectRegistry>,
) -> Result<RequiredCapability, ProjectError> {
    let fields = exact_object(value, &["member", "reference"])?;
    require_object_fields(
        &fields,
        &["member", "reference"],
        "invalid-function-required-capability",
    )?;
    let member = string(&fields, "member")?.to_owned();
    let reference = string(&fields, "reference")?.to_owned();
    if !valid_binding(&member) {
        return Err(ProjectError::new("invalid-function-required-capability"));
    }
    catalog_footprints(&reference, &member, registry, &BTreeMap::new())?;
    Ok(RequiredCapability { member, reference })
}

fn parse_effect(value: &JsonValue) -> Result<RequiredEffect, ProjectError> {
    let fields = exact_object(value, &["access", "resource"])?;
    require_object_fields(
        &fields,
        &["access", "resource"],
        "invalid-function-required-effect",
    )?;
    let access = string(&fields, "access")?.to_owned();
    if !matches!(access.as_str(), "read" | "write") {
        return Err(ProjectError::new("invalid-function-required-effect"));
    }
    let resource = exact_object(fields["resource"], &["domain_digest", "segments"])?;
    require_object_fields(
        &resource,
        &["domain_digest"],
        "invalid-function-required-effect",
    )?;
    let domain_digest = string(&resource, "domain_digest")?.to_owned();
    if !valid_digest(&domain_digest) {
        return Err(ProjectError::new("invalid-function-required-effect"));
    }
    let segments_present = resource.contains_key("segments");
    let segments = match resource.get("segments") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::Array(values)) => Some(
            values
                .iter()
                .map(|value| {
                    let fields = exact_object(value, &["canonical_hex", "type_digest"])?;
                    require_object_fields(
                        &fields,
                        &["canonical_hex", "type_digest"],
                        "invalid-function-required-effect",
                    )?;
                    let canonical_hex = string(&fields, "canonical_hex")?.to_owned();
                    let type_digest = string(&fields, "type_digest")?.to_owned();
                    if canonical_hex.len() % 2 != 0
                        || !canonical_hex
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                        || !valid_digest(&type_digest)
                    {
                        return Err(ProjectError::new("invalid-function-required-effect"));
                    }
                    Ok(ResourceSegment {
                        canonical_hex,
                        type_digest,
                    })
                })
                .collect::<Result<Vec<_>, ProjectError>>()?,
        ),
        Some(_) => return Err(ProjectError::new("invalid-function-required-effect")),
    };
    Ok(RequiredEffect {
        access,
        resource: EffectResource {
            domain_digest,
            segments,
            segments_present,
        },
    })
}

fn effect_contains(allowed: &RequiredEffect, access: &str, resource: &EffectResource) -> bool {
    if allowed.access != access || allowed.resource.domain_digest != resource.domain_digest {
        return false;
    }
    if !allowed.resource.segments_present || allowed.resource.segments.is_none() {
        return true;
    }
    resource.segments.as_ref() == allowed.resource.segments.as_ref()
}

fn requirements_json(requires: &FunctionRequirements) -> JsonValue {
    let mut capabilities = requires.capabilities.iter().collect::<Vec<_>>();
    capabilities.sort_by(|left, right| {
        left.reference
            .as_bytes()
            .cmp(right.reference.as_bytes())
            .then_with(|| left.member.as_bytes().cmp(right.member.as_bytes()))
    });
    let mut effects = requires.effects.iter().collect::<Vec<_>>();
    effects.sort_by_key(|effect| canonicalize(&effect_json(effect)));
    JsonValue::Object(vec![
        (
            "capabilities".to_owned(),
            JsonValue::Array(
                capabilities
                    .into_iter()
                    .map(|entry| {
                        JsonValue::Object(vec![
                            ("member".to_owned(), JsonValue::String(entry.member.clone())),
                            (
                                "reference".to_owned(),
                                JsonValue::String(entry.reference.clone()),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "effects".to_owned(),
            JsonValue::Array(effects.into_iter().map(effect_json).collect()),
        ),
    ])
}

fn effect_json(effect: &RequiredEffect) -> JsonValue {
    let mut resource = vec![(
        "domain_digest".to_owned(),
        JsonValue::String(effect.resource.domain_digest.clone()),
    )];
    if effect.resource.segments_present {
        resource.push((
            "segments".to_owned(),
            effect
                .resource
                .segments
                .as_ref()
                .map_or(JsonValue::Null, |segments| {
                    JsonValue::Array(
                        segments
                            .iter()
                            .map(|segment| {
                                JsonValue::Object(vec![
                                    (
                                        "canonical_hex".to_owned(),
                                        JsonValue::String(segment.canonical_hex.clone()),
                                    ),
                                    (
                                        "type_digest".to_owned(),
                                        JsonValue::String(segment.type_digest.clone()),
                                    ),
                                ])
                            })
                            .collect(),
                    )
                }),
        ));
    }
    JsonValue::Object(vec![
        (
            "access".to_owned(),
            JsonValue::String(effect.access.clone()),
        ),
        ("resource".to_owned(), JsonValue::Object(resource)),
    ])
}

fn validate_type_reference(value: &JsonValue, depth: usize) -> Result<(), ProjectError> {
    if depth > 128 {
        return Err(ProjectError::new("invalid-function-effect-interface"));
    }
    let JsonValue::Object(fields) = value else {
        return Err(ProjectError::new("invalid-function-effect-interface"));
    };
    let Some(JsonValue::String(kind)) = fields
        .iter()
        .find(|(key, _)| key == "kind")
        .map(|(_, value)| value)
    else {
        return Err(ProjectError::new("invalid-function-effect-interface"));
    };
    match kind.as_str() {
        "primitive" => {
            let entries = exact_object(value, &["kind", "name"])?;
            if !matches!(
                string(&entries, "name")?,
                "unit" | "bool" | "int" | "text.utf8" | "bytes"
            ) {
                return Err(ProjectError::new("invalid-function-effect-interface"));
            }
        }
        "decimal" => {
            let entries = exact_object(value, &["kind", "scale"])?;
            let JsonValue::Number(scale) = entries["scale"] else {
                return Err(ProjectError::new("invalid-function-effect-interface"));
            };
            if !matches!(scale.parse::<u16>(), Ok(value) if value <= 255) {
                return Err(ProjectError::new("invalid-function-effect-interface"));
            }
        }
        "list" | "set" => {
            exact_object(value, &["element", "kind"])?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "element")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
        }
        "option" => {
            exact_object(value, &["kind", "value"])?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "value")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
        }
        "map" => {
            exact_object(value, &["key", "kind", "value"])?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "key")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "value")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
        }
        "result" => {
            exact_object(value, &["error", "kind", "ok"])?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "error")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
            validate_type_reference(
                fields
                    .iter()
                    .find(|(key, _)| key == "ok")
                    .map(|(_, value)| value)
                    .unwrap(),
                depth + 1,
            )?;
        }
        "declared" => {
            let entries = exact_object(value, &["arguments", "declaration_digest", "kind"])?;
            if !valid_digest(string(&entries, "declaration_digest")?) {
                return Err(ProjectError::new("invalid-function-effect-interface"));
            }
            for argument in array(&entries, "arguments")? {
                validate_type_reference(argument, depth + 1)?;
            }
        }
        "resource" => {
            let entries = exact_object(value, &["contract_digest", "kind", "name"])?;
            if !valid_digest(string(&entries, "contract_digest")?)
                || !valid_binding(string(&entries, "name")?)
            {
                return Err(ProjectError::new("invalid-function-effect-interface"));
            }
        }
        _ => return Err(ProjectError::new("invalid-function-effect-interface")),
    }
    Ok(())
}

fn call_details(call: &JsonValue, module: &str, name: &str, error: ProjectError) -> ProjectError {
    let mut error = error.with_detail("export", format!("{module}.{name}"));
    let Ok(fields) = exact_object(
        call,
        &[
            "capability",
            "error_type",
            "id",
            "input_type",
            "node_uid",
            "output_type",
            "resource",
        ],
    ) else {
        return error;
    };
    if let Ok(id) = string(&fields, "id") {
        error = error.with_detail("call", id);
    }
    let Some(capability_value) = fields.get("capability") else {
        return error;
    };
    if let Ok(capability) = exact_object(capability_value, &["instance", "member", "reference"]) {
        if let Ok(member) = string(&capability, "member") {
            error = error.with_detail("member", member);
        }
        if let Ok(reference) = string(&capability, "reference") {
            error = error.with_detail("reference", reference);
        }
        if let Ok(instance) = string(&capability, "instance") {
            error = error.with_detail("instance", instance);
        }
    }
    error
}

fn optional_json(fields: &BTreeMap<String, &JsonValue>, name: &str) -> Option<JsonValue> {
    fields.get(name).map(|value| (*value).clone())
}
