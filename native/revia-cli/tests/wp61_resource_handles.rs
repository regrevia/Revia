use revia_core::{
    canonical_json::JsonValue, project::parse_json,
    resource_handles::validate_resource_handle_ownership,
};

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

fn text(value: &JsonValue) -> &str {
    let JsonValue::String(value) = value else {
        panic!()
    };
    value
}

fn field_mut<'a>(value: &'a mut JsonValue, name: &str) -> &'a mut JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &mut fields
        .iter_mut()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .1
}

fn first_effect_mut(value: &mut JsonValue) -> &mut JsonValue {
    let JsonValue::Array(branches) = field_mut(field_mut(value, "region"), "branches") else {
        panic!()
    };
    let JsonValue::Array(effects) = field_mut(&mut branches[0], "effects") else {
        panic!()
    };
    &mut effects[0]
}

#[test]
fn native_handle_ownership_matches_the_shared_graph_corpus() {
    let corpus = parse_json(include_str!(
        "../../../test/fixtures/resource-handle-corpus.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&corpus, "cases") else {
        panic!()
    };
    let mut accepted = 0;
    let mut rejected = 0;
    for case in cases {
        let expected = field(case, "expected");
        let result = validate_resource_handle_ownership(field(case, "input"));
        if matches!(expected, JsonValue::Object(fields)
            if fields.iter().any(|(key, value)| key == "ok" && value == &JsonValue::Bool(true)))
        {
            assert!(result.is_ok(), "{}: {result:?}", text(field(case, "id")));
            accepted += 1;
            continue;
        }
        let diagnostic = result.unwrap_err().to_json();
        assert_eq!(
            text(field(&diagnostic, "code")),
            text(field(expected, "code")),
            "{}",
            text(field(case, "id")),
        );
        let JsonValue::Object(details) = field(expected, "details") else {
            panic!()
        };
        for (name, expected) in details {
            assert_eq!(
                field(&diagnostic, name),
                expected,
                "{}",
                text(field(case, "id"))
            );
        }
        rejected += 1;
    }
    assert_eq!(accepted, 3);
    assert_eq!(rejected, 6);
}

#[test]
fn unknown_cyclic_duplicate_and_unprojected_effect_ordering_fail_closed() {
    let corpus = parse_json(include_str!(
        "../../../test/fixtures/resource-handle-corpus.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&corpus, "cases") else {
        panic!()
    };
    let base = field(&cases[0], "input").clone();

    let mut unknown = base.clone();
    *field_mut(first_effect_mut(&mut unknown), "after") = parse_json(r#"["missing"]"#).unwrap();
    assert_eq!(
        validate_resource_handle_ownership(&unknown)
            .unwrap_err()
            .code,
        "cross-branch-or-unknown-effect-order",
    );

    let mut duplicate = base.clone();
    let effect = first_effect_mut(&mut duplicate).clone();
    let JsonValue::Array(branches) = field_mut(field_mut(&mut duplicate, "region"), "branches")
    else {
        panic!()
    };
    let JsonValue::Array(effects) = field_mut(&mut branches[0], "effects") else {
        panic!()
    };
    effects.push(effect);
    assert_eq!(
        validate_resource_handle_ownership(&duplicate)
            .unwrap_err()
            .code,
        "duplicate-branch-effect",
    );

    let mut cyclic = base.clone();
    let JsonValue::Array(branches) = field_mut(field_mut(&mut cyclic, "region"), "branches") else {
        panic!()
    };
    let JsonValue::Array(first_effects) = field_mut(&mut branches[0], "effects") else {
        panic!()
    };
    *field_mut(&mut first_effects[0], "after") = parse_json(r#"["borrow"]"#).unwrap();
    let JsonValue::Array(second_effects) = field_mut(&mut branches[1], "effects") else {
        panic!()
    };
    *field_mut(&mut second_effects[0], "after") = parse_json(r#"["work"]"#).unwrap();
    assert_eq!(
        validate_resource_handle_ownership(&cyclic)
            .unwrap_err()
            .code,
        "cross-branch-or-unknown-effect-order",
    );

    let mut self_cycle = base.clone();
    *field_mut(first_effect_mut(&mut self_cycle), "after") = parse_json(r#"["work"]"#).unwrap();
    assert_eq!(
        validate_resource_handle_ownership(&self_cycle)
            .unwrap_err()
            .code,
        "effect-order-cycle",
    );

    let mut repeated = base.clone();
    *field_mut(first_effect_mut(&mut repeated), "after") =
        parse_json(r#"["work","work"]"#).unwrap();
    assert_eq!(
        validate_resource_handle_ownership(&repeated)
            .unwrap_err()
            .code,
        "duplicate-effect-order-dependency",
    );

    let mut unprojected = base.clone();
    let JsonValue::Object(fields) = first_effect_mut(&mut unprojected) else {
        panic!()
    };
    fields.push((
        "control_path".to_owned(),
        parse_json(r#"["match"]"#).unwrap(),
    ));
    assert_eq!(
        validate_resource_handle_ownership(&unprojected)
            .unwrap_err()
            .code,
        "unprojected-match-effect-path",
    );
}

#[test]
fn malformed_effects_and_accesses_fail_closed() {
    let corpus = parse_json(include_str!(
        "../../../test/fixtures/resource-handle-corpus.json"
    ))
    .unwrap();
    let JsonValue::Array(cases) = field(&corpus, "cases") else {
        panic!()
    };
    let base = field(&cases[0], "input").clone();
    type Mutation = (&'static str, fn(&mut JsonValue));
    let mutations: Vec<Mutation> = vec![
        ("invalid-effect-cancellation-mode", |value| {
            *field_mut(value, "cancellation") = JsonValue::String("bad".to_owned());
        }),
        ("invalid-branch-effect-id", |value| {
            *field_mut(value, "id") = JsonValue::String("not valid".to_owned());
        }),
        ("effect-requires-exact-operation", |value| {
            *field_mut(value, "operation_digest") = JsonValue::String("bad".to_owned());
        }),
        ("invalid-resource-access-mode", |value| {
            let JsonValue::Array(accesses) = field_mut(value, "footprint") else {
                panic!()
            };
            *field_mut(&mut accesses[0], "mode") = JsonValue::String("bad".to_owned());
        }),
        ("effect-requires-resource-footprint", |value| {
            *field_mut(value, "footprint") = JsonValue::Array(Vec::new());
        }),
        ("invalid-resource-domain-digest", |value| {
            let JsonValue::Array(accesses) = field_mut(value, "footprint") else {
                panic!()
            };
            *field_mut(field_mut(&mut accesses[0], "resource"), "domain_digest") =
                JsonValue::String("bad".to_owned());
        }),
    ];
    for (code, mutate) in mutations {
        let mut input = base.clone();
        mutate(first_effect_mut(&mut input));
        assert_eq!(
            validate_resource_handle_ownership(&input).unwrap_err().code,
            code,
        );
    }
}
