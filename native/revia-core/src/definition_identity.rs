//! Name-free, function-level content identity for checked `re 0.1` graphs.
//!
//! This is an inspection digest, not a replacement for graph UIDs, canonical
//! patch identity, execution, or a persistent definition store.

use std::collections::BTreeMap;

use crate::{
    canonical_json::{JsonValue, canonicalize},
    digest::sha256_hex,
    graph::{Call, FunctionNode, Graph, GraphError, Statement, Target},
    host_schema_registry::parse_registry,
    project::parse_json,
};

pub const DEFINITION_IDENTITY_SCHEMA: &str = "re.definition-identity@0.1.0";
pub const DEFINITION_SYNTAX_SCHEMA: &str = "re.definition-syntax@0.1.0";
pub const DEFINITION_CATALOG_SCHEMA: &str = "re.definition-catalog-result@0.1.0";
pub const DEFINITION_RESOLUTION_SCHEMA: &str = "re.definition-resolution-result@0.1.0";
pub type DefinitionRegistry = BTreeMap<String, JsonValue>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionIdentity {
    pub digest: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionLocation {
    pub column: usize,
    pub file: String,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefinitionLocations {
    pub arguments: BTreeMap<(String, String), DefinitionLocation>,
    pub inputs: BTreeMap<String, DefinitionLocation>,
    pub nodes: BTreeMap<String, DefinitionLocation>,
}

pub fn definition_locations(
    source: &str,
    file: &str,
    graph: &Graph,
) -> Result<DefinitionLocations, GraphError> {
    if source.starts_with("re 0.1 canonical\n") || source.starts_with("re 0.2 canonical\n") {
        let mut locations = DefinitionLocations::default();
        for (index, line) in source.lines().enumerate() {
            let mut offset = 0;
            while let Some(relative) = line[offset..].find("uid(\"") {
                let uid_start = offset + relative + 5;
                let uid_end = uid_start + 26;
                if line.len() < uid_end {
                    break;
                }
                locations.nodes.insert(
                    line[uid_start..uid_end].to_owned(),
                    DefinitionLocation {
                        column: 1,
                        file: file.to_owned(),
                        line: index + 1,
                    },
                );
                offset = uid_end;
            }
        }
        for function in &graph.functions {
            for statement in &function.statements {
                if let Statement::Return { value, .. } = statement
                    && let Some(location) = locations.nodes.get(&value.uid).cloned()
                {
                    locations.inputs.insert(value.uid.clone(), location);
                }
                let calls = match statement {
                    Statement::Let { value, .. } => vec![value],
                    Statement::Return { value, .. } => {
                        value.branches.iter().map(|branch| &branch.value).collect()
                    }
                };
                for call in calls {
                    let Some(location) = locations.nodes.get(&call.uid).cloned() else {
                        continue;
                    };
                    for argument in &call.arguments {
                        locations
                            .arguments
                            .insert((call.uid.clone(), argument.name.clone()), location.clone());
                    }
                }
            }
        }
        return Ok(locations);
    }
    compact_definition_locations(source, file, graph)
}

fn compact_definition_locations(
    source: &str,
    file: &str,
    graph: &Graph,
) -> Result<DefinitionLocations, GraphError> {
    let tokens = crate::parser::tokenize_source(source, file)
        .map_err(|diagnostic| GraphError::new(&diagnostic.code))?;
    let mut cursor = LocationCursor { tokens, index: 0 };
    let mut locations = DefinitionLocations::default();
    cursor.expect("unit")?;
    cursor.take()?;
    for capability in &graph.capabilities {
        let token = cursor.expect("cap")?;
        locations
            .nodes
            .insert(capability.uid.clone(), location(file, &token));
        cursor.take()?;
        cursor.expect(":")?;
        cursor.take()?;
    }
    for function in &graph.functions {
        cursor.expect("fn")?;
        let token = cursor.take()?;
        locations
            .nodes
            .insert(function.uid.clone(), location(file, &token));
        cursor.expect("(")?;
        cursor.expect(")")?;
        cursor.expect("->")?;
        cursor.take()?;
        cursor.expect("{")?;
        let mut literal_index = 0;
        for statement in &function.statements {
            match statement {
                Statement::Let { uid, value, .. } => {
                    let token = cursor.take()?;
                    locations.nodes.insert(uid.clone(), location(file, &token));
                    cursor.expect("=")?;
                    compact_call_locations(
                        &mut cursor,
                        value,
                        function,
                        &mut literal_index,
                        file,
                        &mut locations,
                    )?;
                }
                Statement::Return { uid, value, .. } => {
                    let token = cursor.expect("return")?;
                    locations.nodes.insert(uid.clone(), location(file, &token));
                    let token = cursor.expect("match")?;
                    locations
                        .nodes
                        .insert(value.uid.clone(), location(file, &token));
                    let input = cursor.take()?;
                    locations
                        .inputs
                        .insert(value.uid.clone(), location(file, &input));
                    cursor.expect("{")?;
                    for branch in &value.branches {
                        let token = cursor.take()?;
                        locations
                            .nodes
                            .insert(branch.uid.clone(), location(file, &token));
                        while cursor.peek()? != "=>" {
                            cursor.take()?;
                        }
                        cursor.expect("=>")?;
                        compact_call_locations(
                            &mut cursor,
                            &branch.value,
                            function,
                            &mut literal_index,
                            file,
                            &mut locations,
                        )?;
                    }
                    cursor.expect("}")?;
                }
            }
        }
        cursor.expect("}")?;
    }
    Ok(locations)
}

fn compact_call_locations(
    cursor: &mut LocationCursor,
    call: &Call,
    function: &FunctionNode,
    literal_index: &mut usize,
    file: &str,
    locations: &mut DefinitionLocations,
) -> Result<(), GraphError> {
    let token = cursor.take()?;
    locations
        .nodes
        .insert(call.uid.clone(), location(file, &token));
    cursor.expect("(")?;
    for argument in &call.arguments {
        if cursor.peek()? == argument.name {
            cursor.take()?;
            cursor.expect(":")?;
        }
        let token = cursor.take()?;
        locations.arguments.insert(
            (call.uid.clone(), argument.name.clone()),
            location(file, &token),
        );
        if let Some(literal) = function.literals.get(*literal_index)
            && literal.uid == argument.endpoint
        {
            locations
                .nodes
                .insert(literal.uid.clone(), location(file, &token));
            *literal_index += 1;
        }
        if cursor.peek()? == "," {
            cursor.take()?;
        }
    }
    cursor.expect(")")?;
    Ok(())
}

struct LocationCursor {
    tokens: Vec<crate::lexer::Token>,
    index: usize,
}

impl LocationCursor {
    fn peek(&self) -> Result<&str, GraphError> {
        self.tokens
            .get(self.index)
            .map(|token| token.text.as_str())
            .ok_or_else(|| GraphError::new("definition-location-unavailable"))
    }

    fn take(&mut self) -> Result<crate::lexer::Token, GraphError> {
        let token = self
            .tokens
            .get(self.index)
            .cloned()
            .ok_or_else(|| GraphError::new("definition-location-unavailable"))?;
        self.index += 1;
        Ok(token)
    }

    fn expect(&mut self, expected: &str) -> Result<crate::lexer::Token, GraphError> {
        let token = self.take()?;
        if token.text != expected {
            return Err(GraphError::new("definition-location-unavailable"));
        }
        Ok(token)
    }
}

fn location(file: &str, token: &crate::lexer::Token) -> DefinitionLocation {
    DefinitionLocation {
        column: token.column,
        file: file.to_owned(),
        line: token.line,
    }
}

pub fn builtin_definition_registry() -> Result<DefinitionRegistry, GraphError> {
    parse_definition_registry_document(include_str!("../data/builtin-host-schema.json"), true)
}

pub fn parse_definition_registry(source: &str) -> Result<DefinitionRegistry, GraphError> {
    parse_definition_registry_document(source, false)
}

fn parse_definition_registry_document(
    source: &str,
    allow_builtins: bool,
) -> Result<DefinitionRegistry, GraphError> {
    if !allow_builtins {
        parse_registry(source)?;
    }
    let value = parse_json(source).map_err(|error| GraphError::new(&error.code))?;
    let JsonValue::Object(root) = value else {
        return Err(GraphError::new("invalid-definition-registry"));
    };
    let Some((_, JsonValue::Array(definitions))) =
        root.iter().find(|(key, _)| key == "definitions")
    else {
        return Err(GraphError::new("invalid-definition-registry"));
    };
    let mut registry = BTreeMap::new();
    for definition in definitions {
        let JsonValue::Object(fields) = definition else {
            return Err(GraphError::new("invalid-definition-registry"));
        };
        let identity = string_field(fields, "identity")?;
        let revision = string_field(fields, "revision")?;
        registry.insert(format!("{identity}@{revision}"), definition.clone());
    }
    Ok(registry)
}

pub fn schema_definition_digest(definition: &JsonValue) -> Result<String, GraphError> {
    let JsonValue::Object(fields) = definition else {
        return Err(GraphError::new("invalid-definition-dependency"));
    };
    let syntax = fields
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "identity" | "revision"))
        .cloned()
        .collect::<Vec<_>>();
    Ok(digest_json(&JsonValue::Object(syntax)))
}

pub fn definition_catalog(
    graph: &Graph,
    registry: &DefinitionRegistry,
) -> Result<Vec<DefinitionIdentity>, GraphError> {
    let mut identities = graph
        .functions
        .iter()
        .map(|function| {
            Ok(DefinitionIdentity {
                digest: definition_digest(function, graph, registry)?,
                name: function.name.clone(),
            })
        })
        .collect::<Result<Vec<_>, GraphError>>()?;
    identities.sort_by(|left, right| left.name.as_bytes().cmp(right.name.as_bytes()));
    Ok(identities)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedDefinition<'a> {
    pub digest: String,
    pub function: &'a FunctionNode,
    pub name: &'a str,
}

pub fn resolve_definition_by_digest<'a>(
    graph: &'a Graph,
    wanted: &str,
    registry: &DefinitionRegistry,
) -> Result<Vec<ResolvedDefinition<'a>>, GraphError> {
    if wanted.len() != 71
        || !wanted.starts_with("sha256:")
        || !wanted[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(GraphError::new("invalid-definition-digest").with_actual(wanted));
    }
    let mut matches = graph
        .functions
        .iter()
        .map(|function| {
            Ok(ResolvedDefinition {
                digest: definition_digest(function, graph, registry)?,
                function,
                name: &function.name,
            })
        })
        .collect::<Result<Vec<_>, GraphError>>()?
        .into_iter()
        .filter(|definition| definition.digest == wanted)
        .collect::<Vec<_>>();
    matches.sort_by(|left, right| left.name.as_bytes().cmp(right.name.as_bytes()));
    if matches.is_empty() {
        return Err(GraphError::new("definition-not-found").with_actual(wanted));
    }
    Ok(matches)
}

pub fn definition_digest(
    function: &FunctionNode,
    graph: &Graph,
    registry: &DefinitionRegistry,
) -> Result<String, GraphError> {
    if graph.version != "0.1" && graph.version != "0.2" {
        return Err(GraphError::new("unsupported-definition-language-version"));
    }
    let literals = function
        .literals
        .iter()
        .map(|literal| {
            JsonValue::Object(vec![
                (
                    "type".to_owned(),
                    JsonValue::String(literal.type_name.clone()),
                ),
                ("value".to_owned(), JsonValue::String(literal.value.clone())),
            ])
        })
        .collect::<Vec<_>>();
    let mut sorted_literals = literals.clone();
    sorted_literals.sort_by_key(canonicalize);
    let literal_roles = function
        .literals
        .iter()
        .zip(literals)
        .map(|(literal, value)| (literal.uid.clone(), digest_json(&value)))
        .collect::<BTreeMap<_, _>>();

    let mut lets = Vec::new();
    for statement in &function.statements {
        if let Statement::Let { uid, value, .. } = statement {
            lets.push((uid, normalize_call(value, registry, &literal_roles)?));
        }
    }
    lets.sort_by_key(|(_, value)| canonicalize(value));
    let call_roles = lets
        .iter()
        .map(|(uid, value)| ((*uid).clone(), digest_json(value)))
        .collect::<BTreeMap<_, _>>();
    let call_result_types = lets
        .iter()
        .map(|(uid, value)| {
            let return_type = match object_field(value, "return_type") {
                JsonValue::String(value) => value.clone(),
                _ => return Err(GraphError::new("invalid-definition-call-return-type")),
            };
            Ok(((*uid).clone(), return_type))
        })
        .collect::<Result<BTreeMap<_, _>, GraphError>>()?;
    let mut statements = lets
        .into_iter()
        .map(|(_, value)| {
            JsonValue::Object(vec![
                ("kind".to_owned(), JsonValue::String("let".to_owned())),
                ("value".to_owned(), value),
            ])
        })
        .collect::<Vec<_>>();
    for statement in &function.statements {
        if let Statement::Return { value, .. } = statement {
            let mut value_roles = literal_roles.clone();
            for branch in &value.branches {
                if branch.binding.is_none() {
                    continue;
                }
                let Some(result_type) = call_result_types.get(&value.input_producer) else {
                    return Err(GraphError::new("invalid-definition-result-binding"));
                };
                let Some(projected) = result_type_part(result_type, &branch.variant) else {
                    return Err(GraphError::new("invalid-definition-result-binding"));
                };
                value_roles.insert(
                    branch.uid.clone(),
                    digest_json(&JsonValue::Object(vec![
                        (
                            "kind".to_owned(),
                            JsonValue::String("result-binding".to_owned()),
                        ),
                        (
                            "variant".to_owned(),
                            JsonValue::String(branch.variant.clone()),
                        ),
                        ("type".to_owned(), JsonValue::String(projected.to_owned())),
                    ])),
                );
            }
            let mut branches = value
                .branches
                .iter()
                .map(|branch| {
                    Ok(JsonValue::Object(vec![
                        (
                            "variant".to_owned(),
                            JsonValue::String(branch.variant.clone()),
                        ),
                        (
                            "value".to_owned(),
                            normalize_call(&branch.value, registry, &value_roles)?,
                        ),
                    ]))
                })
                .collect::<Result<Vec<_>, GraphError>>()?;
            branches.sort_by(|left, right| {
                let left_variant = object_field(left, "variant");
                let right_variant = object_field(right, "variant");
                canonicalize(left_variant).cmp(&canonicalize(right_variant))
            });
            let endpoint = call_roles.get(&value.input_producer).map_or_else(
                || {
                    JsonValue::Object(vec![(
                        "unresolved".to_owned(),
                        JsonValue::String(value.input_producer.clone()),
                    )])
                },
                |digest| JsonValue::String(digest.clone()),
            );
            statements.push(JsonValue::Object(vec![
                ("kind".to_owned(), JsonValue::String("return".to_owned())),
                (
                    "value".to_owned(),
                    JsonValue::Object(vec![
                        (
                            "input".to_owned(),
                            JsonValue::Object(vec![
                                (
                                    "kind".to_owned(),
                                    JsonValue::String("value-edge".to_owned()),
                                ),
                                ("endpoint".to_owned(), endpoint),
                            ]),
                        ),
                        ("branches".to_owned(), JsonValue::Array(branches)),
                    ]),
                ),
            ]));
        }
    }
    Ok(digest_json(&JsonValue::Object(vec![
        (
            "schema".to_owned(),
            JsonValue::String(DEFINITION_SYNTAX_SCHEMA.to_owned()),
        ),
        (
            "return_type".to_owned(),
            JsonValue::String(function.return_type.clone()),
        ),
        ("literals".to_owned(), JsonValue::Array(sorted_literals)),
        ("statements".to_owned(), JsonValue::Array(statements)),
    ])))
}

pub fn definition_function_json(
    function: &FunctionNode,
    registry: &DefinitionRegistry,
    locations: Option<&DefinitionLocations>,
) -> Result<JsonValue, GraphError> {
    let literals = function
        .literals
        .iter()
        .map(|literal| {
            JsonValue::Object(vec![
                ("kind".to_owned(), JsonValue::String(literal.kind.clone())),
                (
                    "type".to_owned(),
                    JsonValue::String(literal.type_name.clone()),
                ),
                ("uid".to_owned(), JsonValue::String(literal.uid.clone())),
                ("value".to_owned(), JsonValue::String(literal.value.clone())),
            ])
        })
        .collect::<Vec<_>>();
    let statements = function
        .statements
        .iter()
        .map(|statement| match statement {
            Statement::Let {
                kind,
                uid,
                binding,
                value,
            } => Ok(JsonValue::Object(vec![
                ("binding".to_owned(), JsonValue::String(binding.clone())),
                ("kind".to_owned(), JsonValue::String(kind.clone())),
                ("uid".to_owned(), JsonValue::String(uid.clone())),
                (
                    "value".to_owned(),
                    definition_call_json(value, registry, locations)?,
                ),
            ])),
            Statement::Return { kind, uid, value } => {
                let branches = value
                    .branches
                    .iter()
                    .map(|branch| {
                        let mut fields = vec![
                            ("kind".to_owned(), JsonValue::String(branch.kind.clone())),
                            ("uid".to_owned(), JsonValue::String(branch.uid.clone())),
                            (
                                "variant".to_owned(),
                                JsonValue::String(branch.variant.clone()),
                            ),
                            (
                                "value".to_owned(),
                                definition_call_json(&branch.value, registry, locations)?,
                            ),
                        ];
                        if let Some(binding) = &branch.binding {
                            fields.push(("binding".to_owned(), JsonValue::String(binding.clone())));
                        }
                        Ok(JsonValue::Object(fields))
                    })
                    .collect::<Result<Vec<_>, GraphError>>()?;
                let mut input_fields = vec![
                    (
                        "kind".to_owned(),
                        JsonValue::String("value-edge".to_owned()),
                    ),
                    (
                        "producer".to_owned(),
                        JsonValue::String(value.input_producer.clone()),
                    ),
                ];
                if let Some(location) =
                    locations.and_then(|locations| locations.inputs.get(&value.uid))
                {
                    input_fields.push(("location".to_owned(), location_json(location)));
                }
                Ok(JsonValue::Object(vec![
                    ("kind".to_owned(), JsonValue::String(kind.clone())),
                    ("uid".to_owned(), JsonValue::String(uid.clone())),
                    (
                        "value".to_owned(),
                        JsonValue::Object(vec![
                            ("kind".to_owned(), JsonValue::String(value.kind.clone())),
                            ("uid".to_owned(), JsonValue::String(value.uid.clone())),
                            ("input".to_owned(), JsonValue::Object(input_fields)),
                            ("branches".to_owned(), JsonValue::Array(branches)),
                        ]),
                    ),
                ]))
            }
        })
        .collect::<Result<Vec<_>, GraphError>>()?;
    let mut result = JsonValue::Object(vec![
        ("kind".to_owned(), JsonValue::String(function.kind.clone())),
        ("name".to_owned(), JsonValue::String(function.name.clone())),
        (
            "returnType".to_owned(),
            JsonValue::String(function.return_type.clone()),
        ),
        ("uid".to_owned(), JsonValue::String(function.uid.clone())),
        ("literals".to_owned(), JsonValue::Array(literals)),
        ("statements".to_owned(), JsonValue::Array(statements)),
    ]);
    if let Some(locations) = locations {
        attach_definition_locations(&mut result, locations);
    }
    Ok(result)
}

fn definition_call_json(
    call: &Call,
    registry: &DefinitionRegistry,
    locations: Option<&DefinitionLocations>,
) -> Result<JsonValue, GraphError> {
    let normalized = normalize_call(call, registry, &BTreeMap::new())?;
    let return_type = match object_field(&normalized, "return_type") {
        JsonValue::String(value) => value.clone(),
        _ => unreachable!(),
    };
    let JsonValue::Array(normalized_arguments) = object_field(&normalized, "arguments") else {
        unreachable!()
    };
    let types = normalized_arguments
        .iter()
        .map(|argument| {
            let name = match object_field(argument, "name") {
                JsonValue::String(value) => value.clone(),
                _ => unreachable!(),
            };
            let type_name = match object_field(argument, "type") {
                JsonValue::String(value) => value.clone(),
                _ => unreachable!(),
            };
            (name, type_name)
        })
        .collect::<BTreeMap<_, _>>();
    let target = match &call.target {
        Target::CapabilityMember {
            kind,
            instance,
            member,
            schema_reference,
        } => JsonValue::Object(vec![
            ("instance".to_owned(), JsonValue::String(instance.clone())),
            ("kind".to_owned(), JsonValue::String(kind.clone())),
            ("member".to_owned(), JsonValue::String(member.clone())),
            (
                "schemaReference".to_owned(),
                JsonValue::String(schema_reference.clone()),
            ),
        ]),
        Target::PureOperation {
            kind,
            operation,
            schema_reference,
        } => JsonValue::Object(vec![
            ("kind".to_owned(), JsonValue::String(kind.clone())),
            ("operation".to_owned(), JsonValue::String(operation.clone())),
            (
                "schemaReference".to_owned(),
                JsonValue::String(schema_reference.clone()),
            ),
        ]),
    };
    let arguments = call.arguments.iter().collect::<Vec<_>>();
    let argument_values = arguments
        .iter()
        .map(|argument| {
            let mut fields = vec![
                ("name".to_owned(), JsonValue::String(argument.name.clone())),
                (
                    "source".to_owned(),
                    JsonValue::Object(vec![
                        (
                            "kind".to_owned(),
                            JsonValue::String("value-edge".to_owned()),
                        ),
                        (
                            "endpoint".to_owned(),
                            JsonValue::String(argument.endpoint.clone()),
                        ),
                    ]),
                ),
            ];
            if let Some(location) = locations.and_then(|locations| {
                locations
                    .arguments
                    .get(&(call.uid.clone(), argument.name.clone()))
            }) {
                fields.push(("location".to_owned(), location_json(location)));
            }
            JsonValue::Object(fields)
        })
        .collect::<Vec<_>>();
    let typed_arguments = arguments
        .into_iter()
        .map(|argument| {
            (
                argument.name.clone(),
                JsonValue::Object(vec![
                    (
                        "endpoint".to_owned(),
                        JsonValue::String(argument.endpoint.clone()),
                    ),
                    (
                        "type".to_owned(),
                        JsonValue::String(types[&argument.name].clone()),
                    ),
                ]),
            )
        })
        .collect::<Vec<_>>();
    Ok(JsonValue::Object(vec![
        ("kind".to_owned(), JsonValue::String(call.kind.clone())),
        ("uid".to_owned(), JsonValue::String(call.uid.clone())),
        ("target".to_owned(), target),
        ("returnType".to_owned(), JsonValue::String(return_type)),
        ("arguments".to_owned(), JsonValue::Array(argument_values)),
        (
            "typedArguments".to_owned(),
            JsonValue::Object(typed_arguments),
        ),
    ]))
}

fn attach_definition_locations(value: &mut JsonValue, locations: &DefinitionLocations) {
    match value {
        JsonValue::Array(values) => {
            for value in values {
                attach_definition_locations(value, locations);
            }
        }
        JsonValue::Object(fields) => {
            if let Some(uid) = fields.iter().find_map(|(key, value)| {
                if key == "uid"
                    && let JsonValue::String(uid) = value
                {
                    return Some(uid.as_str());
                }
                None
            }) && let Some(location) = locations.nodes.get(uid)
            {
                fields.push(("location".to_owned(), location_json(location)));
            }
            for (_, value) in fields {
                attach_definition_locations(value, locations);
            }
        }
        _ => {}
    }
}

fn location_json(location: &DefinitionLocation) -> JsonValue {
    JsonValue::Object(vec![
        (
            "column".to_owned(),
            JsonValue::Number(location.column.to_string()),
        ),
        ("file".to_owned(), JsonValue::String(location.file.clone())),
        (
            "line".to_owned(),
            JsonValue::Number(location.line.to_string()),
        ),
    ])
}

fn result_type_part<'a>(result_type: &'a str, variant: &str) -> Option<&'a str> {
    let inner = result_type.strip_prefix("result<")?.strip_suffix('>')?;
    let mut depth = 0i32;
    for (index, character) in inner.char_indices() {
        match character {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ',' if depth == 0 => {
                let ok = inner[..index].trim();
                let error = inner[index + 1..].trim();
                if ok.is_empty() || error.is_empty() {
                    return None;
                }
                return match variant {
                    "ok" => Some(ok),
                    "err" => Some(error),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    None
}

fn normalize_call(
    call: &Call,
    registry: &DefinitionRegistry,
    literal_roles: &BTreeMap<String, String>,
) -> Result<JsonValue, GraphError> {
    if let Target::PureOperation {
        kind,
        operation,
        schema_reference,
    } = &call.target
        && operation == "std.bytes.decode_utf8"
    {
        let dependency = minimal_std_dependency(operation, schema_reference)?;
        let dependency_digest = schema_definition_digest(&dependency)?;
        let target = JsonValue::Object(vec![
            ("kind".to_owned(), JsonValue::String(kind.clone())),
            ("operation".to_owned(), JsonValue::String(operation.clone())),
            (
                "dependency_digest".to_owned(),
                JsonValue::String(dependency_digest),
            ),
        ]);
        return normalized_definition_call(
            target,
            "result<text.utf8, std.bytes.decode_error>",
            BTreeMap::from([("value".to_owned(), "bytes".to_owned())]),
            call,
            literal_roles,
        );
    }
    let (target, return_type, parameter_types): (JsonValue, String, BTreeMap<String, String>) =
        match &call.target {
            Target::CapabilityMember {
                kind,
                member,
                schema_reference,
                ..
            } => {
                let definition = registry.get(schema_reference).ok_or_else(|| {
                    GraphError::new("definition-dependency-not-found")
                        .with_actual(schema_reference.clone())
                })?;
                let member_definition = schema_member(definition, member)?;
                let returns = member_string(member_definition, "returns")?.to_owned();
                let dependency_digest = schema_definition_digest(definition)?;
                (
                    JsonValue::Object(vec![
                        ("kind".to_owned(), JsonValue::String(kind.clone())),
                        ("member".to_owned(), JsonValue::String(member.clone())),
                        (
                            "dependency_digest".to_owned(),
                            JsonValue::String(dependency_digest),
                        ),
                    ]),
                    returns,
                    member_parameters(member_definition)?,
                )
            }
            Target::PureOperation {
                kind,
                operation,
                schema_reference,
            } => {
                if operation != "process.exit" {
                    return Err(GraphError::new("definition-dependency-unsupported")
                        .with_actual(operation.clone()));
                }
                let contract = JsonValue::Object(vec![
                    ("module".to_owned(), JsonValue::String("process".to_owned())),
                    ("name".to_owned(), JsonValue::String("exit".to_owned())),
                    (
                        "parameters".to_owned(),
                        JsonValue::Array(vec![JsonValue::Object(vec![
                            ("name".to_owned(), JsonValue::String("code".to_owned())),
                            (
                                "type".to_owned(),
                                JsonValue::String("process.exit_code".to_owned()),
                            ),
                        ])]),
                    ),
                    (
                        "returns".to_owned(),
                        JsonValue::String("process.status".to_owned()),
                    ),
                ]);
                let dependency = JsonValue::Object(vec![
                    ("identity".to_owned(), JsonValue::String(operation.clone())),
                    (
                        "revision".to_owned(),
                        JsonValue::String(schema_reference.clone()),
                    ),
                    (
                        "members".to_owned(),
                        JsonValue::Object(vec![(operation.clone(), contract)]),
                    ),
                ]);
                (
                    JsonValue::Object(vec![
                        ("kind".to_owned(), JsonValue::String(kind.clone())),
                        ("operation".to_owned(), JsonValue::String(operation.clone())),
                        (
                            "dependency_digest".to_owned(),
                            JsonValue::String(schema_definition_digest(&dependency)?),
                        ),
                    ]),
                    "process.status".to_owned(),
                    BTreeMap::from([("code".to_owned(), "int".to_owned())]),
                )
            }
        };
    normalized_definition_call(target, &return_type, parameter_types, call, literal_roles)
}

fn normalized_definition_call(
    target: JsonValue,
    return_type: &str,
    parameter_types: BTreeMap<String, String>,
    call: &Call,
    literal_roles: &BTreeMap<String, String>,
) -> Result<JsonValue, GraphError> {
    let parameters = parameter_types;
    let mut arguments = call
        .arguments
        .iter()
        .map(|argument| {
            let type_name = parameters.get(&argument.name).ok_or_else(|| {
                GraphError::new("definition-argument-type-not-found")
                    .with_actual(argument.name.clone())
            })?;
            let endpoint = literal_roles.get(&argument.endpoint).map_or_else(
                || {
                    JsonValue::Object(vec![(
                        "unresolved".to_owned(),
                        JsonValue::String(argument.endpoint.clone()),
                    )])
                },
                |digest| JsonValue::String(digest.clone()),
            );
            Ok(JsonValue::Object(vec![
                ("name".to_owned(), JsonValue::String(argument.name.clone())),
                ("type".to_owned(), JsonValue::String(type_name.clone())),
                ("endpoint".to_owned(), endpoint),
            ]))
        })
        .collect::<Result<Vec<_>, GraphError>>()?;
    arguments.sort_by(|left, right| {
        canonicalize(object_field(left, "name")).cmp(&canonicalize(object_field(right, "name")))
    });
    Ok(JsonValue::Object(vec![
        ("target".to_owned(), target),
        (
            "return_type".to_owned(),
            JsonValue::String(return_type.to_owned()),
        ),
        ("arguments".to_owned(), JsonValue::Array(arguments)),
    ]))
}

fn minimal_std_dependency(operation: &str, revision: &str) -> Result<JsonValue, GraphError> {
    let contracts = parse_json(include_str!("../data/minimal-std-operation-contracts.json"))
        .map_err(|error| GraphError::new(&error.code))?;
    let JsonValue::Object(fields) = contracts else {
        return Err(GraphError::new("invalid-definition-dependency"));
    };
    let Some((_, contract)) = fields.iter().find(|(name, _)| name == operation) else {
        return Err(GraphError::new("definition-dependency-unsupported").with_actual(operation));
    };
    Ok(JsonValue::Object(vec![
        (
            "identity".to_owned(),
            JsonValue::String(operation.to_owned()),
        ),
        (
            "revision".to_owned(),
            JsonValue::String(revision.to_owned()),
        ),
        (
            "members".to_owned(),
            JsonValue::Object(vec![(operation.to_owned(), contract.clone())]),
        ),
    ]))
}

fn schema_member<'a>(definition: &'a JsonValue, member: &str) -> Result<&'a JsonValue, GraphError> {
    let members = object_field(definition, "members");
    let JsonValue::Object(members) = members else {
        return Err(GraphError::new("invalid-definition-dependency"));
    };
    members
        .iter()
        .find(|(name, _)| name == member)
        .map(|(_, value)| value)
        .ok_or_else(|| {
            GraphError::new("definition-dependency-member-not-found").with_actual(member)
        })
}

fn member_parameters(member: &JsonValue) -> Result<BTreeMap<String, String>, GraphError> {
    let JsonValue::Array(parameters) = object_field(member, "params") else {
        return Err(GraphError::new("invalid-definition-dependency"));
    };
    parameters
        .iter()
        .map(|parameter| {
            let JsonValue::Object(fields) = parameter else {
                return Err(GraphError::new("invalid-definition-dependency"));
            };
            Ok((
                string_field(fields, "name")?.to_owned(),
                string_field(fields, "type")?.to_owned(),
            ))
        })
        .collect()
}

fn member_string<'a>(member: &'a JsonValue, name: &str) -> Result<&'a str, GraphError> {
    let JsonValue::Object(fields) = member else {
        return Err(GraphError::new("invalid-definition-dependency"));
    };
    string_field(fields, name)
}

fn object_field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!("normalized definition object expected")
    };
    &fields
        .iter()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("missing normalized definition field: {name}"))
        .1
}

fn string_field<'a>(fields: &'a [(String, JsonValue)], name: &str) -> Result<&'a str, GraphError> {
    fields
        .iter()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| match value {
            JsonValue::String(value) => Some(value.as_str()),
            _ => None,
        })
        .ok_or_else(|| GraphError::new("invalid-definition-registry").with_actual(name))
}

fn digest_json(value: &JsonValue) -> String {
    format!("sha256:{}", sha256_hex(canonicalize(value).as_bytes()))
}
