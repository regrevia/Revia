use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{AssertUnwindSafe, catch_unwind},
};

use crate::{
    canonical_json::{JsonValue, canonicalize},
    digest::sha256_hex,
    project::{ProjectError, exact_object, parse_json, string},
};

pub const SUPERVISION_CONTRACT_SCHEMA: &str = "re.supervision-contract@0.1.0";
pub const SUPERVISION_RECEIPT_SCHEMA: &str = "re.supervision-receipt@0.1.0";
const MAX_UNITS: usize = 256;
const MAX_ATTEMPTS: u64 = 1024;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartKind {
    Permanent,
    Temporary,
    Transient,
}

impl RestartKind {
    fn parse(value: &str) -> Result<Self, ProjectError> {
        match value {
            "permanent" => Ok(Self::Permanent),
            "temporary" => Ok(Self::Temporary),
            "transient" => Ok(Self::Transient),
            _ => Err(ProjectError::new("invalid-supervision-child")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Permanent => "permanent",
            Self::Temporary => "temporary",
            Self::Transient => "transient",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisionChild {
    pub branch: String,
    pub entry: String,
    pub graph_revision: String,
    pub module: String,
    pub restart: RestartKind,
    pub scope_path: Vec<String>,
    pub task_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisionContract {
    pub children: Vec<SupervisionChild>,
    pub graph_revision: String,
    pub max_restarts: u64,
    pub window_ms: u64,
    pub supervisor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisionTask {
    pub branch: String,
    pub graph_revision: String,
    pub scope_path: Vec<String>,
    pub task_id: String,
}

impl SupervisionTask {
    pub fn new(
        graph_revision: impl Into<String>,
        scope_path: Vec<String>,
        branch: impl Into<String>,
    ) -> Self {
        let branch = branch.into();
        let graph_revision = graph_revision.into();
        let task_id = task_identity(&graph_revision, &scope_path, &branch);
        Self {
            branch,
            graph_revision,
            scope_path,
            task_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SupervisedUnitOutcome {
    Completed(JsonValue),
    Failed(JsonValue),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SupervisionRun {
    pub diagnostics: Vec<ProjectError>,
    pub receipt: JsonValue,
}

impl SupervisionRun {
    pub fn ok(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

pub fn validate_supervision_contract(
    graph_revision: &str,
    tasks: &[SupervisionTask],
    input: &JsonValue,
) -> Result<SupervisionContract, ProjectError> {
    validate_task_graph(graph_revision, tasks)?;
    let contract = parse_contract(input)?;
    if contract.graph_revision != graph_revision {
        return Err(ProjectError::new("supervision-graph-revision-mismatch"));
    }
    let mut remaining = tasks
        .iter()
        .map(|task| (task_key(&task.scope_path, &task.branch), task))
        .collect::<BTreeMap<_, _>>();
    for child in &contract.children {
        let key = task_key(&child.scope_path, &child.branch);
        let Some(task) = remaining.remove(&key) else {
            return Err(ProjectError::new("supervision-child-not-in-project")
                .with_detail("unit", &child.branch));
        };
        if task.task_id != child.task_id || task.graph_revision != child.graph_revision {
            return Err(ProjectError::new("supervision-child-not-in-project")
                .with_detail("unit", &child.branch));
        }
    }
    if let Some(unit) = remaining.keys().next() {
        return Err(ProjectError::new("supervision-child-missing").with_detail("unit", unit));
    }
    Ok(contract)
}

pub fn supervision_contract_digest(input: &JsonValue) -> Result<String, ProjectError> {
    let contract = parse_contract(input)?;
    Ok(contract.digest())
}

impl SupervisionContract {
    pub fn digest(&self) -> String {
        format!(
            "sha256:{}",
            sha256_hex(canonicalize(&self.to_json()).as_bytes())
        )
    }

    pub fn to_json(&self) -> JsonValue {
        let mut children = self.children.clone();
        children.sort_by(|left, right| {
            task_key(&left.scope_path, &left.branch)
                .cmp(&task_key(&right.scope_path, &right.branch))
        });
        JsonValue::Object(vec![
            (
                "children".to_owned(),
                JsonValue::Array(children.iter().map(child_json).collect()),
            ),
            (
                "graph_revision".to_owned(),
                JsonValue::String(self.graph_revision.clone()),
            ),
            (
                "restart".to_owned(),
                JsonValue::Object(vec![
                    (
                        "max_restarts".to_owned(),
                        JsonValue::Number(self.max_restarts.to_string()),
                    ),
                    (
                        "window_ms".to_owned(),
                        JsonValue::Number(self.window_ms.to_string()),
                    ),
                ]),
            ),
            (
                "schema".to_owned(),
                JsonValue::String(SUPERVISION_CONTRACT_SCHEMA.to_owned()),
            ),
            (
                "strategy".to_owned(),
                JsonValue::String("one_for_one".to_owned()),
            ),
            (
                "supervisor".to_owned(),
                JsonValue::String(self.supervisor.clone()),
            ),
        ])
    }
}

pub fn execute_supervision(
    graph_revision: &str,
    tasks: &[SupervisionTask],
    input: Option<&JsonValue>,
    mut perform: impl FnMut(&SupervisionChild, u64) -> Result<SupervisedUnitOutcome, ProjectError>,
    mut now: impl FnMut() -> u64,
) -> SupervisionRun {
    let contract = match input {
        Some(value) => match validate_supervision_contract(graph_revision, tasks, value) {
            Ok(contract) => Some(contract),
            Err(error) => {
                return SupervisionRun {
                    diagnostics: vec![error],
                    receipt: JsonValue::Null,
                };
            }
        },
        None => {
            if let Err(error) = validate_task_graph(graph_revision, tasks) {
                return SupervisionRun {
                    diagnostics: vec![error],
                    receipt: JsonValue::Null,
                };
            }
            None
        }
    };
    let mut children = contract.as_ref().map_or_else(
        || {
            tasks
                .iter()
                .map(|task| SupervisionChild {
                    branch: task.branch.clone(),
                    entry: String::new(),
                    graph_revision: task.graph_revision.clone(),
                    module: String::new(),
                    restart: RestartKind::Temporary,
                    scope_path: task.scope_path.clone(),
                    task_id: task.task_id.clone(),
                })
                .collect::<Vec<_>>()
        },
        |contract| contract.children.clone(),
    );
    children.sort_by(|left, right| {
        task_key(&left.scope_path, &left.branch).cmp(&task_key(&right.scope_path, &right.branch))
    });
    let mut budget = SupervisorBudget {
        elapsed_ms: 0,
        restarts: 0,
        started_at: None,
    };
    let mut units = Vec::new();
    for child in &children {
        units.push(run_unit(
            child,
            contract.as_ref(),
            &mut perform,
            &mut now,
            &mut budget,
        ));
    }
    let failure = units
        .iter()
        .find(|unit| unit.outcome == "host_fault")
        .or_else(|| units.iter().find(|unit| unit.outcome != "completed"));
    let host_fault = failure.is_some_and(|unit| unit.outcome == "host_fault");
    let mut fields = vec![
        (
            "contract_digest".to_owned(),
            contract.as_ref().map_or(JsonValue::Null, |contract| {
                JsonValue::String(contract.digest())
            }),
        ),
        (
            "graph_revision".to_owned(),
            JsonValue::String(graph_revision.to_owned()),
        ),
        (
            "schema".to_owned(),
            JsonValue::String(SUPERVISION_RECEIPT_SCHEMA.to_owned()),
        ),
        (
            "supervision".to_owned(),
            JsonValue::Object(vec![
                ("declared".to_owned(), JsonValue::Bool(contract.is_some())),
                (
                    "restart_window_ms".to_owned(),
                    JsonValue::Number(budget.elapsed_ms.to_string()),
                ),
                (
                    "restarts".to_owned(),
                    JsonValue::Number(budget.restarts.to_string()),
                ),
                (
                    "restart".to_owned(),
                    contract.as_ref().map_or(JsonValue::Null, |contract| {
                        JsonValue::Object(vec![
                            (
                                "max_restarts".to_owned(),
                                JsonValue::Number(contract.max_restarts.to_string()),
                            ),
                            (
                                "window_ms".to_owned(),
                                JsonValue::Number(contract.window_ms.to_string()),
                            ),
                        ])
                    }),
                ),
            ]),
        ),
        (
            "units".to_owned(),
            JsonValue::Array(units.iter().map(UnitRecord::to_json).collect()),
        ),
    ];
    if let Some(contract) = &contract {
        fields.push((
            "strategy".to_owned(),
            JsonValue::String("one_for_one".to_owned()),
        ));
        fields.push((
            "supervisor".to_owned(),
            JsonValue::String(contract.supervisor.clone()),
        ));
    }
    let diagnostics = failure.map_or_else(Vec::new, |unit| {
        let code = if host_fault {
            "supervision-host-fault"
        } else if contract.is_none() {
            "unsupervised-unit-failure"
        } else {
            match unit.outcome.as_str() {
                "restart_limit_exceeded" => "supervision-restart-limit-exceeded",
                "restart_window_exceeded" => "supervision-restart-window-exceeded",
                _ => "supervised-unit-failed",
            }
        };
        vec![
            ProjectError::new(code)
                .with_detail("unit", &unit.branch)
                .with_detail("task_id", &unit.task_id),
        ]
    });
    SupervisionRun {
        diagnostics,
        receipt: JsonValue::Object(fields),
    }
}

#[derive(Debug)]
struct SupervisorBudget {
    elapsed_ms: u64,
    restarts: u64,
    started_at: Option<u64>,
}

#[derive(Debug)]
struct UnitRecord {
    attempts: u64,
    branch: String,
    entry: Option<String>,
    failures: Vec<(u64, JsonValue)>,
    graph_revision: String,
    host_error: Option<String>,
    module: Option<String>,
    outcome: String,
    restart_window_ms: Option<u64>,
    restarts: u64,
    scope_path: Vec<String>,
    task_id: String,
    value: JsonValue,
}

impl UnitRecord {
    fn to_json(&self) -> JsonValue {
        let mut fields = vec![
            (
                "attempts".to_owned(),
                JsonValue::Number(self.attempts.to_string()),
            ),
            ("branch".to_owned(), JsonValue::String(self.branch.clone())),
            (
                "entry".to_owned(),
                self.entry
                    .as_ref()
                    .map_or(JsonValue::Null, |value| JsonValue::String(value.clone())),
            ),
            (
                "failures".to_owned(),
                JsonValue::Array(
                    self.failures
                        .iter()
                        .map(|(attempt, error)| {
                            JsonValue::Object(vec![
                                ("attempt".to_owned(), JsonValue::Number(attempt.to_string())),
                                ("error".to_owned(), error.clone()),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "graph_revision".to_owned(),
                JsonValue::String(self.graph_revision.clone()),
            ),
            (
                "module".to_owned(),
                self.module
                    .as_ref()
                    .map_or(JsonValue::Null, |value| JsonValue::String(value.clone())),
            ),
            (
                "outcome".to_owned(),
                JsonValue::String(self.outcome.clone()),
            ),
            (
                "restart_window_ms".to_owned(),
                self.restart_window_ms.map_or(JsonValue::Null, |value| {
                    JsonValue::Number(value.to_string())
                }),
            ),
            (
                "restarts".to_owned(),
                JsonValue::Number(self.restarts.to_string()),
            ),
            (
                "scope_path".to_owned(),
                JsonValue::Array(
                    self.scope_path
                        .iter()
                        .map(|part| JsonValue::String(part.clone()))
                        .collect(),
                ),
            ),
            (
                "task_id".to_owned(),
                JsonValue::String(self.task_id.clone()),
            ),
            ("unit".to_owned(), JsonValue::String(self.branch.clone())),
            ("value".to_owned(), self.value.clone()),
        ];
        if let Some(error) = &self.host_error {
            fields.push(("host_error".to_owned(), JsonValue::String(error.clone())));
        }
        JsonValue::Object(fields)
    }
}

fn run_unit(
    child: &SupervisionChild,
    contract: Option<&SupervisionContract>,
    perform: &mut impl FnMut(&SupervisionChild, u64) -> Result<SupervisedUnitOutcome, ProjectError>,
    now: &mut impl FnMut() -> u64,
    budget: &mut SupervisorBudget,
) -> UnitRecord {
    let mut unit = UnitRecord {
        attempts: 0,
        branch: child.branch.clone(),
        entry: (!child.entry.is_empty()).then(|| child.entry.clone()),
        failures: Vec::new(),
        graph_revision: child.graph_revision.clone(),
        host_error: None,
        module: (!child.module.is_empty()).then(|| child.module.clone()),
        outcome: "failed".to_owned(),
        restart_window_ms: None,
        restarts: 0,
        scope_path: child.scope_path.clone(),
        task_id: child.task_id.clone(),
        value: JsonValue::Null,
    };
    for attempt in 1..=MAX_ATTEMPTS {
        unit.attempts = attempt;
        let outcome = match catch_unwind(AssertUnwindSafe(|| perform(child, attempt))) {
            Ok(outcome) => outcome,
            Err(_) => {
                unit.outcome = "host_fault".to_owned();
                unit.host_error = Some("supervision-performer-panic".to_owned());
                return unit;
            }
        };
        match outcome {
            Ok(SupervisedUnitOutcome::Completed(value)) => {
                if !valid_json_value(&value, 0) {
                    unit.outcome = "host_fault".to_owned();
                    unit.host_error = Some("invalid-supervised-unit-value".to_owned());
                    return unit;
                }
                unit.outcome = "completed".to_owned();
                unit.value = value;
                return unit;
            }
            Ok(SupervisedUnitOutcome::Failed(error)) => {
                if let Err(error) = validate_failure(&error) {
                    unit.outcome = "host_fault".to_owned();
                    unit.host_error = Some(error.code);
                    return unit;
                }
                unit.failures.push((attempt, error));
            }
            Err(error) => {
                unit.outcome = "host_fault".to_owned();
                unit.host_error = Some(error.code);
                return unit;
            }
        }
        let Some(contract) = contract else {
            return unit;
        };
        if child.restart == RestartKind::Temporary {
            return unit;
        }
        let at = match catch_unwind(AssertUnwindSafe(&mut *now)) {
            Ok(at) => at,
            Err(_) => {
                unit.outcome = "host_fault".to_owned();
                unit.host_error = Some("supervision-clock-panic".to_owned());
                return unit;
            }
        };
        if at > MAX_SAFE_INTEGER {
            unit.outcome = "host_fault".to_owned();
            unit.host_error = Some("invalid-supervision-clock".to_owned());
            return unit;
        }
        let started = *budget.started_at.get_or_insert(at);
        let Some(elapsed) = at.checked_sub(started) else {
            unit.outcome = "host_fault".to_owned();
            unit.host_error = Some("non-monotonic-supervision-clock".to_owned());
            return unit;
        };
        unit.restart_window_ms = Some(elapsed);
        budget.elapsed_ms = elapsed;
        if budget.restarts >= contract.max_restarts {
            unit.outcome = "restart_limit_exceeded".to_owned();
            return unit;
        }
        if elapsed > contract.window_ms {
            unit.outcome = "restart_window_exceeded".to_owned();
            return unit;
        }
        budget.restarts += 1;
        unit.restarts += 1;
    }
    unit.outcome = "restart_limit_exceeded".to_owned();
    unit
}

fn parse_contract(input: &JsonValue) -> Result<SupervisionContract, ProjectError> {
    let fields = exact_object(
        input,
        &[
            "children",
            "graph_revision",
            "restart",
            "schema",
            "strategy",
            "supervisor",
        ],
    )
    .map_err(|_| ProjectError::new("invalid-supervision-contract"))?;
    if string(&fields, "schema")? != SUPERVISION_CONTRACT_SCHEMA
        || string(&fields, "strategy")? != "one_for_one"
    {
        return Err(ProjectError::new("invalid-supervision-contract"));
    }
    let supervisor = string(&fields, "supervisor")?.to_owned();
    let graph_revision = string(&fields, "graph_revision")?.to_owned();
    if !valid_name(&supervisor) || !valid_digest(&graph_revision) {
        return Err(ProjectError::new("invalid-supervision-contract"));
    }
    let restart = exact_object(fields["restart"], &["max_restarts", "window_ms"])
        .map_err(|_| ProjectError::new("invalid-supervision-restart-policy"))?;
    let max_restarts = integer(&restart, "max_restarts")?;
    let window_ms = integer(&restart, "window_ms")?;
    if max_restarts >= MAX_ATTEMPTS || window_ms == 0 || window_ms > MAX_SAFE_INTEGER {
        return Err(ProjectError::new("invalid-supervision-restart-policy"));
    }
    let JsonValue::Array(children) = fields["children"] else {
        return Err(ProjectError::new("invalid-supervision-children"));
    };
    if children.is_empty() || children.len() > MAX_UNITS {
        return Err(ProjectError::new("invalid-supervision-children"));
    }
    let mut children = children
        .iter()
        .map(parse_child)
        .collect::<Result<Vec<_>, _>>()?;
    children.sort_by(|left, right| {
        task_key(&left.scope_path, &left.branch).cmp(&task_key(&right.scope_path, &right.branch))
    });
    let keys = children
        .iter()
        .map(|child| task_key(&child.scope_path, &child.branch))
        .collect::<BTreeSet<_>>();
    if keys.len() != children.len() {
        return Err(ProjectError::new("duplicate-supervision-child"));
    }
    Ok(SupervisionContract {
        children,
        graph_revision,
        max_restarts,
        window_ms,
        supervisor,
    })
}

fn parse_child(input: &JsonValue) -> Result<SupervisionChild, ProjectError> {
    let fields = exact_object(
        input,
        &[
            "branch",
            "entry",
            "graph_revision",
            "module",
            "restart",
            "scope_path",
            "task_id",
        ],
    )
    .map_err(|_| ProjectError::new("invalid-supervision-child"))?;
    let branch = string(&fields, "branch")?.to_owned();
    let entry = string(&fields, "entry")?.to_owned();
    let module = string(&fields, "module")?.to_owned();
    let graph_revision = string(&fields, "graph_revision")?.to_owned();
    let task_id = string(&fields, "task_id")?.to_owned();
    let restart = RestartKind::parse(string(&fields, "restart")?)?;
    let JsonValue::Array(scope_path) = fields["scope_path"] else {
        return Err(ProjectError::new("invalid-supervision-child"));
    };
    let scope_path = scope_path
        .iter()
        .map(|part| match part {
            JsonValue::String(part) => Ok(part.clone()),
            _ => Err(ProjectError::new("invalid-supervision-child")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !valid_unit(&branch)
        || !valid_unit(&entry)
        || !valid_name(&module)
        || !valid_digest(&graph_revision)
        || !valid_digest(&task_id)
        || scope_path.is_empty()
        || scope_path.iter().any(|part| !valid_unit(part))
    {
        return Err(ProjectError::new("invalid-supervision-child"));
    }
    Ok(SupervisionChild {
        branch,
        entry,
        graph_revision,
        module,
        restart,
        scope_path,
        task_id,
    })
}

fn child_json(child: &SupervisionChild) -> JsonValue {
    JsonValue::Object(vec![
        ("branch".to_owned(), JsonValue::String(child.branch.clone())),
        ("entry".to_owned(), JsonValue::String(child.entry.clone())),
        (
            "graph_revision".to_owned(),
            JsonValue::String(child.graph_revision.clone()),
        ),
        ("module".to_owned(), JsonValue::String(child.module.clone())),
        (
            "restart".to_owned(),
            JsonValue::String(child.restart.as_str().to_owned()),
        ),
        (
            "scope_path".to_owned(),
            JsonValue::Array(
                child
                    .scope_path
                    .iter()
                    .map(|part| JsonValue::String(part.clone()))
                    .collect(),
            ),
        ),
        (
            "task_id".to_owned(),
            JsonValue::String(child.task_id.clone()),
        ),
    ])
}

fn validate_task_graph(
    graph_revision: &str,
    tasks: &[SupervisionTask],
) -> Result<(), ProjectError> {
    if tasks.is_empty() || !valid_digest(graph_revision) {
        return Err(ProjectError::new("invalid-supervision-project"));
    }
    let mut keys = BTreeSet::new();
    for task in tasks {
        if task.graph_revision != graph_revision
            || task.task_id != task_identity(graph_revision, &task.scope_path, &task.branch)
            || !valid_unit(&task.branch)
            || task.scope_path.is_empty()
            || task.scope_path.len() > 63
            || task.scope_path.iter().any(|part| !valid_unit(part))
            || !keys.insert(task_key(&task.scope_path, &task.branch))
        {
            return Err(ProjectError::new("invalid-supervision-project"));
        }
    }
    Ok(())
}

fn task_identity(graph_revision: &str, scope_path: &[String], branch: &str) -> String {
    let value = JsonValue::Object(vec![
        ("branch".to_owned(), JsonValue::String(branch.to_owned())),
        (
            "graph_revision".to_owned(),
            JsonValue::String(graph_revision.to_owned()),
        ),
        (
            "scope_path".to_owned(),
            JsonValue::Array(
                scope_path
                    .iter()
                    .map(|part| JsonValue::String(part.clone()))
                    .collect(),
            ),
        ),
    ]);
    format!("sha256:{}", sha256_hex(canonicalize(&value).as_bytes()))
}

fn task_key(scope_path: &[String], branch: &str) -> String {
    canonicalize(&JsonValue::Array(
        scope_path
            .iter()
            .map(|part| JsonValue::String(part.clone()))
            .chain(std::iter::once(JsonValue::String(branch.to_owned())))
            .collect(),
    ))
}

fn integer(fields: &BTreeMap<String, &JsonValue>, field: &str) -> Result<u64, ProjectError> {
    let JsonValue::Number(value) = fields[field] else {
        return Err(ProjectError::new("invalid-supervision-restart-policy"));
    };
    value
        .parse()
        .map_err(|_| ProjectError::new("invalid-supervision-restart-policy"))
}

fn validate_failure(error: &JsonValue) -> Result<(), ProjectError> {
    if !valid_json_value(error, 0) {
        return Err(ProjectError::new("invalid-supervised-unit-value"));
    }
    let JsonValue::Object(fields) = error else {
        return Err(ProjectError::new("invalid-supervised-unit-error"));
    };
    let Some(JsonValue::String(code)) = fields
        .iter()
        .find(|(key, _)| key == "code")
        .map(|(_, value)| value)
    else {
        return Err(ProjectError::new("invalid-supervised-unit-error"));
    };
    let mut parts = code.split('-');
    if !parts.all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    }) || !code.starts_with(|character: char| character.is_ascii_lowercase())
    {
        return Err(ProjectError::new("invalid-supervised-unit-error"));
    }
    Ok(())
}

fn valid_json_value(value: &JsonValue, depth: usize) -> bool {
    if depth > 128 {
        return false;
    }
    match value {
        JsonValue::Null | JsonValue::Bool(_) | JsonValue::String(_) => true,
        JsonValue::Number(number) => {
            matches!(parse_json(number), Ok(JsonValue::Number(parsed)) if parsed == *number)
        }
        JsonValue::Array(values) => values
            .iter()
            .all(|value| valid_json_value(value, depth + 1)),
        JsonValue::Object(fields) => {
            let keys = fields.iter().map(|(key, _)| key).collect::<BTreeSet<_>>();
            keys.len() == fields.len()
                && fields
                    .iter()
                    .all(|(_, value)| valid_json_value(value, depth + 1))
        }
    }
}

fn valid_digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|part| {
            part.starts_with(|character: char| character.is_ascii_lowercase())
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
}

fn valid_unit(value: &str) -> bool {
    value.starts_with(|character: char| character.is_ascii_lowercase())
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.' | b'-')
        })
}
