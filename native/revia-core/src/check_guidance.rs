use std::collections::BTreeMap;

use crate::{
    canonical_json::quote,
    graph::{DeclaredSchema, Graph, Statement, Target, split_result_halves},
    lexer::{Token, TokenKind},
    parser::ParsedProgram,
};

/// One value that a wildcard branch cannot name. This is observation metadata,
/// not a second graph and not a claim that `re 0.2` binding is implemented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscardedValue {
    pub binding: String,
    pub branch: String,
    pub line: usize,
    pub statement: usize,
    pub value_type: String,
}

impl DiscardedValue {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"binding\":{},\"branch\":{},\"carried\":false,\"line\":{},\"statement\":{},\"value_type\":{}}}",
            quote(&self.binding),
            quote(&self.branch),
            self.line,
            self.statement,
            quote(&self.value_type),
        )
    }
}

pub fn compact_discarded_values(
    program: &ParsedProgram,
    declared: &[DeclaredSchema],
) -> Vec<DiscardedValue> {
    let tokens = &program.tokens;
    let mut capabilities = BTreeMap::new();
    for capability in &program.capabilities {
        // Duplicate instances resolve to the first declaration, exactly as
        // compact_target and parse_call resolve them. A later duplicate must
        // not manufacture a different return type for the receipt.
        capabilities
            .entry(capability.instance.as_str())
            .or_insert(capability.reference.as_str());
    }
    let mut producers = BTreeMap::new();
    let mut discarded = Vec::new();
    let mut statement = 0usize;
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token.text.starts_with('%') && text_at(tokens, index + 1) == "=" {
            statement += 1;
            producers.insert(token.text.clone(), text_at(tokens, index + 2).to_owned());
            index += 3;
            continue;
        }
        if token.text != "return" || text_at(tokens, index + 1) != "match" {
            index += 1;
            continue;
        }
        statement += 1;
        let binding = text_at(tokens, index + 2).to_owned();
        let return_type = producers
            .get(&binding)
            .and_then(|operation| operation_return_type(operation, &capabilities, declared));
        let mut cursor = index + 3;
        if text_at(tokens, cursor) != "{" {
            index += 1;
            continue;
        }
        cursor += 1;
        while cursor < tokens.len() && text_at(tokens, cursor) != "}" {
            let branch = text_at(tokens, cursor).to_owned();
            if text_at(tokens, cursor + 2) == "_" {
                discarded.extend(value_records(
                    return_type.as_deref(),
                    &binding,
                    &branch,
                    statement,
                    token.line,
                ));
            }
            cursor = skip_branch_call(tokens, cursor);
        }
        index = cursor.saturating_add(1);
    }
    discarded
}

pub fn canonical_discarded_values(
    source: &str,
    graph: &Graph,
    declared: &[DeclaredSchema],
) -> Vec<DiscardedValue> {
    let return_lines = source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.trim_start().starts_with("return "))
        .map(|(index, _)| index + 1)
        .collect::<Vec<_>>();
    let mut return_index = 0usize;
    let mut discarded = Vec::new();
    for function in &graph.functions {
        for (statement_index, statement) in function.statements.iter().enumerate() {
            let Statement::Return { value, .. } = statement else {
                continue;
            };
            let producer = function.statements.iter().find_map(|statement| {
                let Statement::Let {
                    uid,
                    binding,
                    value: call,
                    ..
                } = statement
                else {
                    return None;
                };
                (uid == &value.input_producer).then_some((binding, call))
            });
            let return_type = producer.and_then(|(_, call)| match &call.target {
                Target::CapabilityMember {
                    schema_reference,
                    member,
                    ..
                } => call_return_type(schema_reference, member, declared),
                Target::PureOperation { .. } => None,
            });
            let binding = producer
                .map(|(binding, _)| binding.clone())
                .unwrap_or_else(|| value.input_producer.clone());
            let line = return_lines.get(return_index).copied().unwrap_or(0);
            return_index += 1;
            for branch in &value.branches {
                discarded.extend(value_records(
                    return_type.as_deref(),
                    &binding,
                    &branch.variant,
                    statement_index + 1,
                    line,
                ));
            }
        }
    }
    discarded
}

fn operation_return_type(
    operation: &str,
    capabilities: &BTreeMap<&str, &str>,
    declared: &[DeclaredSchema],
) -> Option<String> {
    let separator = operation.rfind('.')?;
    let instance = &operation[..separator];
    let member = &operation[separator + 1..];
    call_return_type(capabilities.get(instance)?, member, declared)
}

fn call_return_type(schema: &str, member: &str, declared: &[DeclaredSchema]) -> Option<String> {
    if let Some(member) = declared
        .iter()
        .find(|schema_definition| schema_definition.reference == schema)
        .and_then(|schema_definition| {
            schema_definition
                .members
                .iter()
                .find(|candidate| candidate.name == member)
        })
    {
        return Some(member.returns.clone().unwrap_or_else(|| "unit".to_owned()));
    }
    match (schema, member) {
        ("process.stdout@0.1.0", "write") => Some("result<unit, io.write_error>".to_owned()),
        ("process.args@0.1.0", "read") => {
            Some("result<list<text.utf8>, process.args_error>".to_owned())
        }
        ("fs.read@0.1.0", "read_file") => Some("result<text.utf8, fs.read_error>".to_owned()),
        ("fs.write@0.1.0", "write_file") => Some("result<unit, fs.write_error>".to_owned()),
        _ => None,
    }
}

fn value_records(
    return_type: Option<&str>,
    binding: &str,
    branch: &str,
    statement: usize,
    line: usize,
) -> Vec<DiscardedValue> {
    let Some(return_type) = return_type else {
        return vec![record(binding, branch, statement, line, "unresolved")];
    };
    let halves = return_type
        .strip_prefix("result<")
        .and_then(|rest| rest.strip_suffix('>'))
        .and_then(split_result_halves);
    if let Some((ok, error)) = halves {
        let value_type = match branch {
            "ok" => ok.trim(),
            "err" => error.trim(),
            _ => return Vec::new(),
        };
        return vec![record(binding, branch, statement, line, value_type)];
    }
    // A plain response has no error variant to invent. Its ok branch still
    // drops the actual payload, which is precisely the fact the receipt names.
    if branch == "ok" {
        vec![record(binding, branch, statement, line, return_type)]
    } else {
        Vec::new()
    }
}

fn record(
    binding: &str,
    branch: &str,
    statement: usize,
    line: usize,
    value_type: &str,
) -> DiscardedValue {
    DiscardedValue {
        binding: binding.to_owned(),
        branch: branch.to_owned(),
        line,
        statement,
        value_type: value_type.to_owned(),
    }
}

fn text_at(tokens: &[Token], index: usize) -> &str {
    tokens.get(index).map_or("", |token| token.text.as_str())
}

fn skip_branch_call(tokens: &[Token], branch: usize) -> usize {
    let mut cursor = branch + 5;
    if text_at(tokens, cursor + 1) != "(" {
        return cursor;
    }
    cursor += 1;
    let mut depth = 0usize;
    while cursor < tokens.len() {
        if tokens[cursor].kind != TokenKind::String {
            match tokens[cursor].text.as_str() {
                "(" => depth += 1,
                ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return cursor + 1;
                    }
                }
                _ => {}
            }
        }
        cursor += 1;
    }
    cursor
}
