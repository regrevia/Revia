use std::{cell::Cell, collections::BTreeMap};

use revia_core::{
    canonical_json::{JsonValue, canonicalize},
    project::{ProjectError, parse_json},
    supervision::{
        SupervisedUnitOutcome, SupervisionRun, SupervisionTask, execute_supervision,
        supervision_contract_digest, validate_supervision_contract,
    },
};

fn corpus() -> JsonValue {
    parse_json(include_str!(
        "../../../test/fixtures/supervision-contract-corpus.json"
    ))
    .unwrap()
}

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

fn graph() -> (String, Vec<SupervisionTask>) {
    let corpus = corpus();
    let revision = match field(&corpus, "graph_revision") {
        JsonValue::String(value) => value.clone(),
        _ => panic!(),
    };
    let JsonValue::Array(tasks) = field(&corpus, "tasks") else {
        panic!()
    };
    let tasks = tasks
        .iter()
        .map(|task| {
            let branch = match field(task, "branch") {
                JsonValue::String(value) => value.clone(),
                _ => panic!(),
            };
            let JsonValue::Array(parts) = field(task, "scope_path") else {
                panic!()
            };
            let scope_path = parts
                .iter()
                .map(|part| match part {
                    JsonValue::String(value) => value.clone(),
                    _ => panic!(),
                })
                .collect();
            SupervisionTask::new(&revision, scope_path, branch)
        })
        .collect();
    (revision, tasks)
}

fn contract() -> JsonValue {
    field(&corpus(), "contract").clone()
}

fn run(input: Option<&JsonValue>, failures: u64, initial_clock: u64) -> SupervisionRun {
    let (revision, tasks) = graph();
    let clock = Cell::new(initial_clock);
    let mut worker_calls = Vec::new();
    let mut sibling_calls = 0;
    let result = execute_supervision(
        &revision,
        &tasks,
        input,
        |child, attempt| {
            if child.branch == "worker" {
                worker_calls.push(attempt);
                if attempt <= failures {
                    if attempt == 2 {
                        clock.set(101);
                    }
                    return Ok(SupervisedUnitOutcome::Failed(
                        parse_json(r#"{"code":"worker-failed","detail":"contained"}"#).unwrap(),
                    ));
                }
                Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                    "worker-finished".to_owned(),
                )))
            } else {
                sibling_calls += 1;
                Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                    "sibling-finished".to_owned(),
                )))
            }
        },
        || clock.get(),
    );
    let _ = (worker_calls, sibling_calls);
    result
}

fn unit<'a>(run: &'a SupervisionRun, branch: &str) -> &'a JsonValue {
    let JsonValue::Array(units) = field(&run.receipt, "units") else {
        panic!()
    };
    units
        .iter()
        .find(|unit| field(unit, "unit") == &JsonValue::String(branch.to_owned()))
        .unwrap()
}

#[test]
fn node_and_native_share_identity_and_restart_only_the_failed_child() {
    let (revision, tasks) = graph();
    let input = contract();
    let digest = supervision_contract_digest(&input).unwrap();
    assert_eq!(
        digest,
        match field(&corpus(), "expected_contract_digest") {
            JsonValue::String(value) => value.as_str(),
            _ => panic!(),
        }
    );
    validate_supervision_contract(&revision, &tasks, &input).unwrap();
    let result = run(Some(&input), 1, 10);
    assert!(result.ok(), "{:?}", result.diagnostics);
    assert_eq!(
        canonicalize(&result.receipt),
        canonicalize(field(&corpus(), "expected_receipt")),
    );
    assert_eq!(
        field(&result.receipt, "supervisor"),
        &JsonValue::String("agent.runtime.supervisor".to_owned())
    );
    assert_eq!(
        field(&result.receipt, "strategy"),
        &JsonValue::String("one_for_one".to_owned())
    );
    assert_eq!(
        field(&result.receipt, "contract_digest"),
        &JsonValue::String(digest)
    );
    assert_eq!(
        field(unit(&result, "worker"), "attempts"),
        &JsonValue::Number("2".to_owned())
    );
    assert_eq!(
        field(unit(&result, "worker"), "restarts"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(unit(&result, "worker"), "outcome"),
        &JsonValue::String("completed".to_owned())
    );
    assert_eq!(
        field(unit(&result, "sibling"), "attempts"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(unit(&result, "sibling"), "value"),
        &JsonValue::String("sibling-finished".to_owned())
    );
    assert!(canonicalize(field(unit(&result, "worker"), "failures")).contains("worker-failed"));
}

#[test]
fn bounds_and_windows_fail_closed_while_siblings_finish() {
    let input = contract();
    let result = run(Some(&input), 2, 10);
    assert_eq!(
        result.diagnostics[0].code,
        "supervision-restart-limit-exceeded"
    );
    assert_eq!(
        field(unit(&result, "worker"), "outcome"),
        &JsonValue::String("restart_limit_exceeded".to_owned())
    );
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned())
    );

    let JsonValue::Object(mut fields) = input.clone() else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "restart")
        .unwrap()
        .1 = parse_json(r#"{"max_restarts":2,"window_ms":100}"#).unwrap();
    let input = JsonValue::Object(fields);
    let result = run(Some(&input), 3, 0);
    assert_eq!(
        result.diagnostics[0].code,
        "supervision-restart-window-exceeded"
    );
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned())
    );
}

#[test]
fn temporary_permanent_and_unsupervised_failures_remain_explicit() {
    let mut temporary = contract();
    let JsonValue::Array(children) = field_mut(&mut temporary, "children") else {
        panic!()
    };
    set_child_restart(children, "worker", "temporary");
    let result = run(Some(&temporary), 1, 0);
    assert_eq!(result.diagnostics[0].code, "supervised-unit-failed");
    assert_eq!(
        field(unit(&result, "worker"), "attempts"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned())
    );

    let mut permanent = contract();
    let JsonValue::Array(children) = field_mut(&mut permanent, "children") else {
        panic!()
    };
    set_child_restart(children, "worker", "permanent");
    assert!(run(Some(&permanent), 1, 0).ok());

    let result = run(None, 1, 0);
    assert_eq!(result.diagnostics[0].code, "unsupervised-unit-failure");
    assert_eq!(
        field(field(&result.receipt, "supervision"), "declared"),
        &JsonValue::Bool(false)
    );
    assert_eq!(field(&result.receipt, "contract_digest"), &JsonValue::Null);
    assert!(run(None, 0, 0).ok());
}

#[test]
fn host_faults_remain_host_faults_after_siblings_settle() {
    let (revision, tasks) = graph();
    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&contract()),
        |child, _| {
            if child.branch == "worker" {
                Err(ProjectError {
                    code: "host-panic".to_owned(),
                    details: BTreeMap::new(),
                })
            } else {
                Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                    "sibling-finished".to_owned(),
                )))
            }
        },
        || 0,
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(
        field(unit(&result, "worker"), "attempts"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned())
    );

    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&contract()),
        |child, _| {
            Ok(SupervisedUnitOutcome::Completed(
                if child.branch == "worker" {
                    JsonValue::Number("not-json".to_owned())
                } else {
                    JsonValue::String("sibling-finished".to_owned())
                },
            ))
        },
        || 0,
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(
        field(unit(&result, "worker"), "host_error"),
        &JsonValue::String("invalid-supervised-unit-value".to_owned())
    );

    let clock = Cell::new(10);
    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&contract()),
        |child, attempt| {
            if child.branch == "worker" && attempt <= 2 {
                if attempt == 2 {
                    clock.set(9);
                }
                Ok(SupervisedUnitOutcome::Failed(
                    parse_json(r#"{"code":"worker-failed"}"#).unwrap(),
                ))
            } else {
                Ok(SupervisedUnitOutcome::Completed(JsonValue::Null))
            }
        },
        || clock.get(),
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(
        field(unit(&result, "worker"), "host_error"),
        &JsonValue::String("non-monotonic-supervision-clock".to_owned())
    );
}

#[test]
fn supervisor_budget_is_shared_and_revision_and_host_identity_are_exact() {
    let (revision, tasks) = graph();
    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&contract()),
        |child, attempt| {
            if attempt == 1 {
                Ok(SupervisedUnitOutcome::Failed(
                    parse_json(&format!(r#"{{"code":"{}-failed"}}"#, child.branch)).unwrap(),
                ))
            } else {
                Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                    child.branch.clone(),
                )))
            }
        },
        || 0,
    );
    assert_eq!(
        result.diagnostics[0].code,
        "supervision-restart-limit-exceeded"
    );
    assert_eq!(result.diagnostics[0].details["unit"], "worker");
    assert_eq!(
        field(field(&result.receipt, "supervision"), "restarts"),
        &JsonValue::Number("1".to_owned())
    );
    assert_eq!(
        field(unit(&result, "worker"), "attempts"),
        &JsonValue::Number("1".to_owned())
    );

    let mut stale = contract();
    let JsonValue::Array(children) = field_mut(&mut stale, "children") else {
        panic!()
    };
    *field_mut(&mut children[0], "graph_revision") =
        JsonValue::String(format!("sha256:{}", "f".repeat(64)));
    assert_eq!(
        validate_supervision_contract(&revision, &tasks, &stale)
            .unwrap_err()
            .code,
        "supervision-child-not-in-project"
    );

    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&contract()),
        |child, _| {
            if child.branch == "worker" {
                Err(ProjectError {
                    code: "host-panic".to_owned(),
                    details: BTreeMap::new(),
                })
            } else {
                Ok(SupervisedUnitOutcome::Failed(
                    parse_json(r#"{"code":"typed-sibling-failure"}"#).unwrap(),
                ))
            }
        },
        || 0,
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(result.diagnostics[0].details["unit"], "worker");
}

#[test]
fn invalid_contracts_do_not_execute_a_child() {
    let (revision, tasks) = graph();
    for mutate in [
        |value: &mut JsonValue| {
            *field_mut(value, "graph_revision") =
                JsonValue::String(format!("sha256:{}", "b".repeat(64)))
        },
        |value: &mut JsonValue| {
            *field_mut(value, "strategy") = JsonValue::String("one_for_all".to_owned())
        },
        |value: &mut JsonValue| {
            *field_mut(value, "restart") =
                parse_json(r#"{"max_restarts":-1,"window_ms":100}"#).unwrap()
        },
        |value: &mut JsonValue| {
            *field_mut(value, "restart") =
                parse_json(r#"{"max_restarts":1,"window_ms":0}"#).unwrap()
        },
        |value: &mut JsonValue| {
            *field_mut(value, "restart") =
                parse_json(r#"{"max_restarts":1,"window_ms":9007199254740992}"#).unwrap()
        },
        |value: &mut JsonValue| {
            let JsonValue::Object(fields) = value else {
                panic!()
            };
            fields.push(("extra".to_owned(), JsonValue::Bool(true)));
        },
        |value: &mut JsonValue| {
            let JsonValue::Array(children) = field_mut(value, "children") else {
                panic!()
            };
            children.pop();
        },
        |value: &mut JsonValue| {
            let JsonValue::Array(children) = field_mut(value, "children") else {
                panic!()
            };
            *field_mut(&mut children[0], "task_id") =
                JsonValue::String(format!("sha256:{}", "f".repeat(64)));
        },
    ] {
        let mut input = contract();
        mutate(&mut input);
        assert!(validate_supervision_contract(&revision, &tasks, &input).is_err());
        let calls = Cell::new(0);
        let result = execute_supervision(
            &revision,
            &tasks,
            Some(&input),
            |_, _| {
                calls.set(calls.get() + 1);
                Ok(SupervisedUnitOutcome::Completed(JsonValue::Null))
            },
            || 0,
        );
        assert!(!result.ok());
        assert_eq!(calls.get(), 0);
    }
}

#[test]
fn performer_and_clock_unwinds_are_host_faults_and_siblings_still_finish() {
    let (revision, tasks) = graph();
    let input = contract();
    let siblings = Cell::new(0);
    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&input),
        |child, _| {
            if child.branch == "worker" {
                panic!("worker-unwind");
            }
            siblings.set(siblings.get() + 1);
            Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                "sibling-finished".to_owned(),
            )))
        },
        || 0,
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(
        field(unit(&result, "worker"), "outcome"),
        &JsonValue::String("host_fault".to_owned()),
    );
    assert_eq!(
        field(unit(&result, "worker"), "host_error"),
        &JsonValue::String("supervision-performer-panic".to_owned()),
    );
    assert_eq!(siblings.get(), 1);
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned()),
    );

    let result = execute_supervision(
        &revision,
        &tasks,
        Some(&input),
        |child, _| {
            if child.branch == "worker" {
                Ok(SupervisedUnitOutcome::Failed(
                    parse_json(r#"{"code":"worker-failed"}"#).unwrap(),
                ))
            } else {
                Ok(SupervisedUnitOutcome::Completed(JsonValue::String(
                    "sibling-finished".to_owned(),
                )))
            }
        },
        || panic!("clock-unwind"),
    );
    assert_eq!(result.diagnostics[0].code, "supervision-host-fault");
    assert_eq!(
        field(unit(&result, "worker"), "host_error"),
        &JsonValue::String("supervision-clock-panic".to_owned()),
    );
    assert_eq!(
        field(unit(&result, "sibling"), "outcome"),
        &JsonValue::String("completed".to_owned()),
    );
}

fn field_mut<'a>(value: &'a mut JsonValue, name: &str) -> &'a mut JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &mut fields.iter_mut().find(|(key, _)| key == name).unwrap().1
}

fn set_child_restart(children: &mut [JsonValue], branch: &str, restart: &str) {
    let child = children
        .iter_mut()
        .find(|child| field(child, "branch") == &JsonValue::String(branch.to_owned()))
        .unwrap();
    *field_mut(child, "restart") = JsonValue::String(restart.to_owned());
}
