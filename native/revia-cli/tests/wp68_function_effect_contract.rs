use std::{collections::BTreeMap, fs, process::Command};

use revia_core::{
    canonical_json::{JsonValue, canonicalize},
    digest::sha256_hex,
    function_effect::{
        DeclaredEffectRegistry, EffectResource, FUNCTION_EFFECT_INTERFACE_SCHEMA,
        RequiredCapability, RequiredEffect, parse_interface, parse_interface_with_registry,
        validate_declaration, validate_declaration_with_registry,
        validate_declaration_with_registry_and_arguments,
    },
    host_schema_registry::parse_effect_registry,
    project::{
        NativeDependency, NativeExport, NativeExternalInterface, NativeInterface, NativeModule,
        NativePackage, load_project_directory_with_diagnostics,
        load_project_directory_with_diagnostics_and_registry, package_manifest_digest, parse_json,
        validate_project_module_surfaces, validate_project_module_surfaces_with_registry,
    },
};

fn corpus() -> JsonValue {
    parse_json(include_str!(
        "../../../test/fixtures/function-effect-contract-corpus.json"
    ))
    .unwrap()
}

fn declaration() -> JsonValue {
    let JsonValue::Object(root) = corpus() else {
        panic!()
    };
    let JsonValue::Array(cases) = &root.iter().find(|(key, _)| key == "cases").unwrap().1 else {
        panic!()
    };
    let JsonValue::Object(case) = &cases[0] else {
        panic!()
    };
    case.iter()
        .find(|(key, _)| key == "declaration")
        .unwrap()
        .1
        .clone()
}

fn expected_digest() -> String {
    let JsonValue::Object(root) = corpus() else {
        panic!()
    };
    let JsonValue::Array(cases) = &root.iter().find(|(key, _)| key == "cases").unwrap().1 else {
        panic!()
    };
    let JsonValue::Object(case) = &cases[0] else {
        panic!()
    };
    let JsonValue::String(digest) = &case
        .iter()
        .find(|(key, _)| key == "expected_interface_digest")
        .unwrap()
        .1
    else {
        panic!()
    };
    digest.clone()
}

fn field<'a>(value: &'a JsonValue, name: &str) -> &'a JsonValue {
    let JsonValue::Object(fields) = value else {
        panic!()
    };
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

fn argument_map(value: &JsonValue) -> BTreeMap<String, BTreeMap<String, JsonValue>> {
    let JsonValue::Object(calls) = value else {
        panic!()
    };
    calls
        .iter()
        .map(|(call, values)| {
            let JsonValue::Object(values) = values else {
                panic!()
            };
            (call.clone(), values.iter().cloned().collect())
        })
        .collect()
}

fn changed_requires(declaration: &JsonValue) -> JsonValue {
    let mut value = declaration.clone();
    let JsonValue::Object(fields) = &mut value else {
        panic!()
    };
    let requires = fields
        .iter_mut()
        .find(|(key, _)| key == "requires")
        .unwrap();
    let JsonValue::Object(requires) = &mut requires.1 else {
        panic!()
    };
    let effects = requires
        .iter_mut()
        .find(|(key, _)| key == "effects")
        .unwrap();
    let JsonValue::Array(effects) = &mut effects.1 else {
        panic!()
    };
    let JsonValue::Object(effect) = &mut effects[0] else {
        panic!()
    };
    effect
        .iter_mut()
        .find(|(key, _)| key == "access")
        .unwrap()
        .1 = JsonValue::String("read".to_owned());
    value
}

fn exact_empty_segments(declaration: &JsonValue) -> JsonValue {
    with_segments(declaration, JsonValue::Array(Vec::new()))
}

fn with_segments(declaration: &JsonValue, segments: JsonValue) -> JsonValue {
    let mut value = declaration.clone();
    let JsonValue::Object(fields) = &mut value else {
        panic!()
    };
    let JsonValue::Object(requires) = &mut fields
        .iter_mut()
        .find(|(key, _)| key == "requires")
        .unwrap()
        .1
    else {
        panic!()
    };
    let JsonValue::Array(effects) = &mut requires
        .iter_mut()
        .find(|(key, _)| key == "effects")
        .unwrap()
        .1
    else {
        panic!()
    };
    let JsonValue::Object(effect) = &mut effects[0] else {
        panic!()
    };
    let JsonValue::Object(resource) = &mut effect
        .iter_mut()
        .find(|(key, _)| key == "resource")
        .unwrap()
        .1
    else {
        panic!()
    };
    resource.push(("segments".to_owned(), segments));
    value
}

fn source(declaration: &JsonValue) -> String {
    format!(
        "re 1.0 compact\nmodule agent.output\nexport publish\ncapability agent.output.output write process.stdout@0.1.0 uid {}e\nfunction-declaration agent.output.publish {}\n",
        "d".repeat(25),
        canonicalize(declaration),
    )
}

fn package(source: &str) -> NativePackage {
    package_for(&declaration(), source)
}

fn package_for(declaration: &JsonValue, source: &str) -> NativePackage {
    let (interface, _) = validate_declaration(declaration).unwrap();
    let module_name = interface.module.clone();
    NativePackage::new(
        &module_name,
        vec![NativeModule::new(
            &module_name,
            format!("sha256:{}", sha256_hex(source.as_bytes())),
            NativeInterface {
                dependencies: Vec::new(),
                exports: vec![NativeExport {
                    contract_digest: interface.digest(),
                    effect_contract: Some(interface.clone()),
                    kind: "function".to_owned(),
                    name: interface.name.clone(),
                }],
                module: module_name.clone(),
                schema: "re.module-interface@0.2.0".to_owned(),
            },
        )],
    )
}

fn registry_package(
    declaration: &JsonValue,
    source: &str,
    registry: &DeclaredEffectRegistry,
) -> NativePackage {
    let (interface, _) = validate_declaration_with_registry(declaration, Some(registry)).unwrap();
    NativePackage::new(
        &interface.module,
        vec![NativeModule::new(
            &interface.module,
            format!("sha256:{}", sha256_hex(source.as_bytes())),
            NativeInterface {
                dependencies: Vec::new(),
                exports: vec![NativeExport {
                    contract_digest: interface.digest(),
                    effect_contract: Some(interface.clone()),
                    kind: "function".to_owned(),
                    name: interface.name.clone(),
                }],
                module: interface.module.clone(),
                schema: "re.module-interface@0.2.0".to_owned(),
            },
        )],
    )
}

#[test]
fn native_and_node_share_the_public_effect_interface_digest() {
    let (interface, _) = validate_declaration(&declaration()).unwrap();
    assert_eq!(interface.digest(), expected_digest());
    let serialized = interface.to_json();
    assert_eq!(parse_interface(&serialized).unwrap(), interface);
    let JsonValue::String(schema) = field(&serialized, "schema") else {
        panic!()
    };
    assert_eq!(schema, FUNCTION_EFFECT_INTERFACE_SCHEMA);
    package_manifest_digest(&package(&source(&declaration()))).unwrap();

    let error = validate_declaration(&changed_requires(&declaration())).unwrap_err();
    assert_eq!(error.code, "function-effect-not-declared");
    validate_declaration_with_registry_and_arguments(
        &declaration(),
        None,
        &BTreeMap::from([("publish".to_owned(), BTreeMap::new())]),
    )
    .unwrap();
    assert_eq!(
        validate_declaration_with_registry_and_arguments(
            &declaration(),
            None,
            &BTreeMap::from([(
                "publish".to_owned(),
                BTreeMap::from([("data".to_owned(), JsonValue::String("text".to_owned()),)]),
            )]),
        )
        .unwrap_err()
        .code,
        "invalid-function-resource-arguments",
    );
}

#[test]
fn declared_registry_supplies_effect_authority_and_a_shared_interface_digest() {
    let fixture = parse_json(include_str!(
        "../../../test/fixtures/function-effect-declared-registry.json"
    ))
    .unwrap();
    let registry = parse_effect_registry(&canonicalize(field(&fixture, "registry"))).unwrap();
    let declaration = field(&fixture, "declaration");
    let (interface, _) = validate_declaration_with_registry(declaration, Some(&registry)).unwrap();
    let JsonValue::String(expected) = field(&fixture, "expected_interface_digest") else {
        panic!()
    };
    assert_eq!(&interface.digest(), expected);
    assert_eq!(
        parse_interface_with_registry(&interface.to_json(), Some(&registry)).unwrap(),
        interface,
    );
    assert_eq!(
        validate_declaration(declaration).unwrap_err().code,
        "function-capability-not-declared",
    );
    assert_eq!(
        validate_declaration_with_registry(&changed_requires(declaration), Some(&registry))
            .unwrap_err()
            .code,
        "function-effect-not-declared",
    );

    let same_domain = canonicalize(field(&fixture, "registry")).replace(
        &format!("sha256:{}", "b".repeat(64)),
        &format!("sha256:{}", "a".repeat(64)),
    );
    let same_domain = parse_effect_registry(&same_domain).unwrap();
    validate_declaration_with_registry(declaration, Some(&same_domain)).unwrap();
    validate_declaration_with_registry(&exact_empty_segments(declaration), Some(&registry))
        .unwrap();
    let segmented =
        parse_effect_registry(&canonicalize(field(&fixture, "segmented_registry"))).unwrap();
    assert_eq!(
        validate_declaration_with_registry(&exact_empty_segments(declaration), Some(&segmented),)
            .unwrap_err()
            .code,
        "function-effect-not-declared",
    );
    let concrete = with_segments(declaration, field(&fixture, "exact_segments").clone());
    let arguments = argument_map(field(&fixture, "resource_arguments"));
    let (concrete_interface, _) =
        validate_declaration_with_registry_and_arguments(&concrete, Some(&segmented), &arguments)
            .unwrap();
    let JsonValue::String(expected_exact) = field(&fixture, "exact_interface_digest") else {
        panic!()
    };
    assert_eq!(&concrete_interface.digest(), expected_exact);
    let mut changed_arguments = arguments.clone();
    changed_arguments
        .get_mut("emit")
        .unwrap()
        .insert("path".to_owned(), JsonValue::String("other.txt".to_owned()));
    assert_eq!(
        validate_declaration_with_registry_and_arguments(
            &concrete,
            Some(&segmented),
            &changed_arguments,
        )
        .unwrap_err()
        .code,
        "function-effect-not-declared",
    );
    assert_eq!(
        validate_declaration_with_registry_and_arguments(
            &concrete,
            Some(&segmented),
            &BTreeMap::from([("missing".to_owned(), BTreeMap::new())]),
        )
        .unwrap_err()
        .code,
        "invalid-function-resource-arguments",
    );

    let missing_constructor = canonicalize(field(&fixture, "registry"))
        .replace("write demo.output", "write demo.missing");
    assert_eq!(
        parse_effect_registry(&missing_constructor)
            .unwrap_err()
            .code,
        "declared-schema-registry-invalid",
    );
    let missing_parent = canonicalize(field(&fixture, "registry")).replace(
        "\"demo.audit\":\"demo.output\"",
        "\"demo.missing\":\"demo.output\"",
    );
    assert_eq!(
        parse_effect_registry(&missing_parent).unwrap_err().code,
        "declared-schema-registry-invalid",
    );
}

#[test]
fn exact_segments_and_programmatic_requirement_order_are_canonical() {
    let mut segmented = declaration();
    let JsonValue::Object(fields) = &mut segmented else {
        panic!()
    };
    let requires = fields
        .iter_mut()
        .find(|(key, _)| key == "requires")
        .unwrap();
    let JsonValue::Object(requires) = &mut requires.1 else {
        panic!()
    };
    let effects = requires
        .iter_mut()
        .find(|(key, _)| key == "effects")
        .unwrap();
    let JsonValue::Array(effects) = &mut effects.1 else {
        panic!()
    };
    let JsonValue::Object(effect) = &mut effects[0] else {
        panic!()
    };
    let resource = effect
        .iter_mut()
        .find(|(key, _)| key == "resource")
        .unwrap();
    let JsonValue::Object(resource) = &mut resource.1 else {
        panic!()
    };
    resource.push(("segments".to_owned(), JsonValue::Array(Vec::new())));
    validate_declaration(&segmented).unwrap();

    let (mut interface, _) = validate_declaration(&declaration()).unwrap();
    interface.requires.capabilities.push(RequiredCapability {
        member: "write_file".to_owned(),
        reference: "fs.write@0.1.0".to_owned(),
    });
    interface.requires.effects.push(RequiredEffect {
        access: "write".to_owned(),
        resource: EffectResource {
            domain_digest: format!("sha256:{}", "3".repeat(64)),
            segments: None,
            segments_present: false,
        },
    });
    let digest = interface.digest();
    interface.requires.capabilities.reverse();
    interface.requires.effects.reverse();
    assert_eq!(interface.digest(), digest);

    let mut invalid_type = declaration();
    let JsonValue::Object(fields) = &mut invalid_type else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "input_type")
        .unwrap()
        .1 = parse_json(r#"{"kind":"declared"}"#).unwrap();
    assert_eq!(
        validate_declaration(&invalid_type).unwrap_err().code,
        "invalid-function-effect-interface"
    );
}

#[test]
fn legacy_declaration_cannot_satisfy_a_v0_2_export_or_alias() {
    let root = std::env::temp_dir().join(format!("revia-wp68-mixed-{}", std::process::id()));
    let source = source(&declaration());
    let package = package(&source);
    write_project(
        &root,
        &source.replace(
            "re.function-declaration@0.2.0",
            "re.function-declaration@0.1.0",
        ),
        &package,
    );
    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    assert_eq!(
        validate_project_module_surfaces(&root, &checked)
            .unwrap_err()
            .code,
        "function-export-effect-contract-mismatch"
    );

    write_project(
        &root,
        &source.replace(
            "capability agent.output.output",
            "capability agent.output.renamed",
        ),
        &package,
    );
    assert_eq!(
        validate_project_module_surfaces(&root, &checked)
            .unwrap_err()
            .code,
        "function-capability-review-mismatch"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn module_interface_versions_and_export_identity_are_closed() {
    let source = source(&declaration());
    let mut legacy = package(&source);
    legacy.modules[0].interface.schema = "re.module-interface@0.1.0".to_owned();
    assert_eq!(
        package_manifest_digest(&legacy).unwrap_err().code,
        "unexpected-module-export-field"
    );

    let mut missing = package(&source);
    missing.modules[0].interface.exports[0].effect_contract = None;
    assert_eq!(
        package_manifest_digest(&missing).unwrap_err().code,
        "missing-function-effect-contract"
    );

    let mut forged = package(&source);
    forged.modules[0].interface.exports[0].contract_digest = format!("sha256:{}", "f".repeat(64));
    assert_eq!(
        package_manifest_digest(&forged).unwrap_err().code,
        "function-effect-contract-digest-mismatch"
    );
}

#[test]
fn project_surface_check_enforces_the_declared_effect_ceiling() {
    let root = std::env::temp_dir().join(format!("revia-wp68-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let source_text = source(&declaration());
    let package = package(&source_text);
    write_project(&root, &source_text, &package);

    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    validate_project_module_surfaces(&root, &checked).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["project-surface-check", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    let mut invalid_call = declaration();
    let JsonValue::Object(fields) = &mut invalid_call else {
        panic!()
    };
    let body = &mut fields.iter_mut().find(|(key, _)| key == "body").unwrap().1;
    let JsonValue::Object(body) = body else {
        panic!()
    };
    let calls = &mut body
        .iter_mut()
        .find(|(key, _)| key == "capability_calls")
        .unwrap()
        .1;
    let JsonValue::Array(calls) = calls else {
        panic!()
    };
    let JsonValue::Object(call) = &mut calls[0] else {
        panic!()
    };
    call.iter_mut()
        .find(|(key, _)| key == "input_type")
        .unwrap()
        .1 = parse_json(r#"{"kind":"declared"}"#).unwrap();
    write_project(&root, &source(&invalid_call), &package);
    assert_eq!(
        validate_project_module_surfaces(&root, &checked)
            .unwrap_err()
            .code,
        "invalid-function-capability-input-type"
    );

    write_project(&root, &source(&changed_requires(&declaration())), &package);
    let error = validate_project_module_surfaces(&root, &checked).unwrap_err();
    assert_eq!(error.code, "function-effect-not-declared");
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["project-surface-check", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(65));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("function-effect-not-declared"),
        "{output:?}"
    );
    let output = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.contains("\"export\":\"agent.output.publish\""),
        "{output}"
    );
    assert!(output.contains("\"call\":\"publish\""), "{output}");
    assert!(output.contains("\"member\":\"write\""), "{output}");
    assert!(output.contains("\"actual_access\":\"write\""), "{output}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn project_surface_check_reads_declared_effect_authority_from_registry() {
    let root = std::env::temp_dir().join(format!(
        "revia-wp68-registry-surface-{}",
        std::process::id()
    ));
    let fixture = parse_json(include_str!(
        "../../../test/fixtures/function-effect-declared-registry.json"
    ))
    .unwrap();
    let registry_text = canonicalize(field(&fixture, "registry"));
    let registry = parse_effect_registry(&registry_text).unwrap();
    let declaration = field(&fixture, "declaration");
    let source_text = registry_source(declaration);
    let package = registry_package(declaration, &source_text, &registry);
    write_registry_project(&root, &source_text, &package);
    let registry_path = root.with_extension("registry.json");
    fs::write(&registry_path, &registry_text).unwrap();

    let checked =
        load_project_directory_with_diagnostics_and_registry(&root, Some(&registry)).unwrap();
    validate_project_module_surfaces_with_registry(&root, &checked, Some(&registry)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args([
            "project-surface-check",
            "--schema-registry",
            registry_path.to_str().unwrap(),
            root.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let output = Command::new(env!("CARGO_BIN_EXE_revia"))
        .args(["project-surface-check", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(65));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("function-capability-not-declared"),
        "{output:?}"
    );

    let changed = changed_requires(declaration);
    write_registry_project(&root, &registry_source(&changed), &package);
    let checked =
        load_project_directory_with_diagnostics_and_registry(&root, Some(&registry)).unwrap();
    assert_eq!(
        validate_project_module_surfaces_with_registry(&root, &checked, Some(&registry))
            .unwrap_err()
            .code,
        "function-effect-not-declared",
    );
    fs::remove_dir_all(root).unwrap();
    fs::remove_file(registry_path).unwrap();
}

fn write_project(root: &std::path::Path, source: &str, package: &NativePackage) {
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root.join("modules")).unwrap();
    fs::write(root.join("modules/main.re"), source).unwrap();
    let source_digest = format!("sha256:{}", sha256_hex(source.as_bytes()));
    let modules = package
        .modules
        .iter()
        .map(|module| {
            JsonValue::Object(vec![
                (
                    "implementation_digest".to_owned(),
                    JsonValue::String(source_digest.clone()),
                ),
                ("interface".to_owned(), interface_json(&module.interface)),
                (
                    "interface_digest".to_owned(),
                    JsonValue::String(module.interface_digest.clone()),
                ),
                ("name".to_owned(), JsonValue::String(module.name.clone())),
            ])
        })
        .collect::<Vec<_>>();
    let manifest = JsonValue::Object(vec![
        (
            "allowed_capabilities".to_owned(),
            JsonValue::Array(vec![JsonValue::String("process.stdout@0.1.0".to_owned())]),
        ),
        (
            "modules".to_owned(),
            JsonValue::Array(vec![JsonValue::Object(vec![
                (
                    "name".to_owned(),
                    JsonValue::String(package.modules[0].name.clone()),
                ),
                (
                    "path".to_owned(),
                    JsonValue::String("modules/main.re".to_owned()),
                ),
                ("source_sha256".to_owned(), JsonValue::String(source_digest)),
            ])]),
        ),
        (
            "package_manifest".to_owned(),
            JsonValue::Object(vec![
                (
                    "external_interfaces".to_owned(),
                    JsonValue::Array(
                        package
                            .external_interfaces
                            .iter()
                            .map(|external| {
                                JsonValue::Object(vec![
                                    ("interface".to_owned(), interface_json(&external.interface)),
                                    (
                                        "interface_digest".to_owned(),
                                        JsonValue::String(external.interface_digest.clone()),
                                    ),
                                    (
                                        "module".to_owned(),
                                        JsonValue::String(external.module.clone()),
                                    ),
                                    (
                                        "package_digest".to_owned(),
                                        JsonValue::String(external.package_digest.clone()),
                                    ),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("modules".to_owned(), JsonValue::Array(modules)),
                (
                    "package".to_owned(),
                    JsonValue::String(package.package.clone()),
                ),
                (
                    "schema".to_owned(),
                    JsonValue::String("re.package-manifest@0.1.0".to_owned()),
                ),
            ]),
        ),
        (
            "resources".to_owned(),
            JsonValue::Array(vec![JsonValue::Object(vec![
                ("alias".to_owned(), JsonValue::String("output".to_owned())),
                (
                    "key".to_owned(),
                    JsonValue::String("process.stdout".to_owned()),
                ),
                (
                    "uid".to_owned(),
                    JsonValue::String(format!("{}e", "a".repeat(25))),
                ),
            ])]),
        ),
        (
            "schema".to_owned(),
            JsonValue::String("re.project-manifest@0.1.0".to_owned()),
        ),
    ]);
    fs::write(
        root.join("project.json"),
        format!("{}\n", canonicalize(&manifest)),
    )
    .unwrap();
}

fn registry_source(declaration: &JsonValue) -> String {
    format!(
        "re 1.0 compact\nmodule agent.declared\nexport emit\ncapability agent.declared.output emit demo.output@0.1.0 uid {}e\nfunction-declaration agent.declared.emit {}\n",
        "d".repeat(25),
        canonicalize(declaration),
    )
}

fn write_registry_project(root: &std::path::Path, source: &str, package: &NativePackage) {
    write_project(root, source, package);
    let manifest_path = root.join("project.json");
    let mut manifest = parse_json(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let JsonValue::Object(fields) = &mut manifest else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "allowed_capabilities")
        .unwrap()
        .1 = JsonValue::Array(vec![JsonValue::String("demo.output@0.1.0".to_owned())]);
    let JsonValue::Array(resources) = &mut fields
        .iter_mut()
        .find(|(key, _)| key == "resources")
        .unwrap()
        .1
    else {
        panic!()
    };
    let JsonValue::Object(resource) = &mut resources[0] else {
        panic!()
    };
    resource.iter_mut().find(|(key, _)| key == "key").unwrap().1 =
        JsonValue::String("demo.audit".to_owned());
    fs::write(&manifest_path, format!("{}\n", canonicalize(&manifest))).unwrap();
}

fn caller_declaration() -> JsonValue {
    let mut caller = declaration();
    let JsonValue::Object(fields) = &mut caller else {
        panic!()
    };
    fields.iter_mut().find(|(key, _)| key == "name").unwrap().1 =
        JsonValue::String("review".to_owned());
    fields
        .iter_mut()
        .find(|(key, _)| key == "requires")
        .unwrap()
        .1 = parse_json(r#"{"capabilities":[],"effects":[]}"#).unwrap();
    let body = &mut fields.iter_mut().find(|(key, _)| key == "body").unwrap().1;
    let JsonValue::Object(body) = body else {
        panic!()
    };
    body.iter_mut().find(|(key, _)| key == "calls").unwrap().1 =
        JsonValue::Array(vec![JsonValue::String("agent.output.publish".to_owned())]);
    body.iter_mut()
        .find(|(key, _)| key == "capability_calls")
        .unwrap()
        .1 = JsonValue::Array(Vec::new());
    body.iter_mut()
        .find(|(key, _)| key == "effect_edges")
        .unwrap()
        .1 = JsonValue::Array(Vec::new());
    caller
}

#[test]
fn a_helper_cannot_exceed_its_callers_ceiling_and_calls_cannot_cycle() {
    let root = std::env::temp_dir().join(format!("revia-wp68-calls-{}", std::process::id()));
    let helper = declaration();
    let caller = caller_declaration();
    let (caller_interface, _) = validate_declaration(&caller).unwrap();
    let source_text = format!(
        "re 1.0 compact\nmodule agent.output\nexport review\nexport publish\ncapability agent.output.output write process.stdout@0.1.0 uid {}e\nfunction-declaration agent.output.review {}\nfunction-declaration agent.output.publish {}\n",
        "d".repeat(25),
        canonicalize(&caller),
        canonicalize(&helper),
    );
    let mut package = package(&source_text);
    package.modules[0].interface.exports.push(NativeExport {
        contract_digest: caller_interface.digest(),
        effect_contract: Some(caller_interface.clone()),
        kind: "function".to_owned(),
        name: "review".to_owned(),
    });
    package.modules[0].interface_digest = package.modules[0].interface.digest().unwrap();
    write_project(&root, &source_text, &package);
    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    let error = validate_project_module_surfaces(&root, &checked).unwrap_err();
    assert_eq!(error.code, "function-call-effect-contract-exceeded");

    let mut cyclic = caller;
    let JsonValue::Object(fields) = &mut cyclic else {
        panic!()
    };
    let body = &mut fields.iter_mut().find(|(key, _)| key == "body").unwrap().1;
    let JsonValue::Object(body) = body else {
        panic!()
    };
    body.iter_mut().find(|(key, _)| key == "calls").unwrap().1 =
        JsonValue::Array(vec![JsonValue::String("agent.output.review".to_owned())]);
    fs::write(
        root.join("modules/main.re"),
        format!(
            "re 1.0 compact\nmodule agent.output\nexport review\nexport publish\ncapability agent.output.output write process.stdout@0.1.0 uid {}e\nfunction-declaration agent.output.review {}\nfunction-declaration agent.output.publish {}\n",
            "d".repeat(25),
            canonicalize(&cyclic),
            canonicalize(&helper),
        ),
    )
    .unwrap();
    let error = validate_project_module_surfaces(&root, &checked).unwrap_err();
    assert_eq!(error.code, "function-call-cycle");
    fs::remove_dir_all(root).unwrap();
}

fn pure_declaration(module: &str, name: &str, calls: &[&str]) -> JsonValue {
    let mut value = caller_declaration();
    let JsonValue::Object(fields) = &mut value else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "module")
        .unwrap()
        .1 = JsonValue::String(module.to_owned());
    fields.iter_mut().find(|(key, _)| key == "name").unwrap().1 =
        JsonValue::String(name.to_owned());
    let body = &mut fields.iter_mut().find(|(key, _)| key == "body").unwrap().1;
    let JsonValue::Object(body) = body else {
        panic!()
    };
    body.iter_mut().find(|(key, _)| key == "calls").unwrap().1 = JsonValue::Array(
        calls
            .iter()
            .map(|call| JsonValue::String((*call).to_owned()))
            .collect(),
    );
    value
}

#[test]
fn external_function_contracts_resolve_across_the_package_boundary() {
    let root = std::env::temp_dir().join(format!("revia-wp68-external-{}", std::process::id()));
    let external = pure_declaration("agent.external", "run", &[]);
    let external_source = format!(
        "re 1.0 compact\nmodule agent.external\nexport run\nfunction-declaration agent.external.run {}\n",
        canonicalize(&external),
    );
    let external_package = package_for(&external, &external_source);
    let external_module = &external_package.modules[0];
    let external_interface = NativeExternalInterface {
        interface: external_module.interface.clone(),
        interface_digest: external_module.interface_digest.clone(),
        module: "agent.external".to_owned(),
        package_digest: format!("sha256:{}", "e".repeat(64)),
    };
    let caller = pure_declaration("agent.local", "call", &["agent.external.run"]);
    let source = format!(
        "re 1.0 compact\nmodule agent.local\nimport external agent.external@{} from sha256:{} as external\nexport call\nfunction-declaration agent.local.call {}\n",
        external_module.interface_digest,
        "e".repeat(64),
        canonicalize(&caller),
    );
    let mut package = package_for(&caller, &source);
    package.modules[0]
        .interface
        .dependencies
        .push(NativeDependency::external(
            "external",
            external_module.interface_digest.as_str(),
            "agent.external",
            external_interface.package_digest.as_str(),
        ));
    package.modules[0].interface_digest = package.modules[0].interface.digest().unwrap();
    package.external_interfaces.push(external_interface);
    package_manifest_digest(&package).unwrap();
    write_project(&root, &source, &package);
    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    validate_project_module_surfaces(&root, &checked).unwrap();
    fs::write(
        root.join("modules/main.re"),
        source
            .replace("import external agent.external@", "import agent.external@")
            .replace(
                &format!(" from {}", package.external_interfaces[0].package_digest),
                "",
            ),
    )
    .unwrap();
    assert_eq!(
        validate_project_module_surfaces(&root, &checked)
            .unwrap_err()
            .code,
        "native-project-module-surface-import-pin-mismatch"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn external_package_identity_does_not_depend_on_interface_order() {
    let root = std::env::temp_dir().join(format!(
        "revia-wp68-external-identity-{}",
        std::process::id()
    ));
    let mut writer = declaration();
    let JsonValue::Object(fields) = &mut writer else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "module")
        .unwrap()
        .1 = JsonValue::String("agent.external".to_owned());
    fields.iter_mut().find(|(key, _)| key == "name").unwrap().1 =
        JsonValue::String("run".to_owned());
    let writer_source = format!(
        "re 1.0 compact\nmodule agent.external\nexport run\nfunction-declaration agent.external.run {}\n",
        canonicalize(&writer),
    );
    let writer_package = package_for(&writer, &writer_source);
    let writer_interface = NativeExternalInterface {
        interface: writer_package.modules[0].interface.clone(),
        interface_digest: writer_package.modules[0].interface_digest.clone(),
        module: "agent.external".to_owned(),
        package_digest: format!("sha256:{}", "f".repeat(64)),
    };
    let pure = pure_declaration("agent.external", "run", &[]);
    let pure_source = format!(
        "re 1.0 compact\nmodule agent.external\nexport run\nfunction-declaration agent.external.run {}\n",
        canonicalize(&pure),
    );
    let pure_package = package_for(&pure, &pure_source);
    let pure_interface = NativeExternalInterface {
        interface: pure_package.modules[0].interface.clone(),
        interface_digest: pure_package.modules[0].interface_digest.clone(),
        module: "agent.external".to_owned(),
        package_digest: format!("sha256:{}", "e".repeat(64)),
    };
    let caller = pure_declaration("agent.local", "call", &["agent.external.run"]);
    let source = format!(
        "re 1.0 compact\nmodule agent.local\nimport external agent.external@{} from sha256:{} as external\nexport call\nfunction-declaration agent.local.call {}\n",
        writer_package.modules[0].interface_digest,
        "f".repeat(64),
        canonicalize(&caller),
    );
    for reverse in [false, true] {
        let mut package = package_for(&caller, &source);
        package.modules[0]
            .interface
            .dependencies
            .push(NativeDependency::external(
                "external",
                writer_package.modules[0].interface_digest.as_str(),
                "agent.external",
                writer_interface.package_digest.as_str(),
            ));
        package.modules[0].interface_digest = package.modules[0].interface.digest().unwrap();
        package.external_interfaces = if reverse {
            vec![writer_interface.clone(), pure_interface.clone()]
        } else {
            vec![pure_interface.clone(), writer_interface.clone()]
        };
        write_project(&root, &source, &package);
        let checked = load_project_directory_with_diagnostics(&root).unwrap();
        assert_eq!(
            validate_project_module_surfaces(&root, &checked)
                .unwrap_err()
                .code,
            "function-call-effect-contract-exceeded"
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn required_capabilities_are_checked_against_project_allowlist_even_when_unused() {
    let root = std::env::temp_dir().join(format!("revia-wp68-allowlist-{}", std::process::id()));
    let mut required = pure_declaration("agent.output", "publish", &[]);
    let JsonValue::Object(fields) = &mut required else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "requires")
        .unwrap()
        .1 = field(&declaration(), "requires").clone();
    let source = format!(
        "re 1.0 compact\nmodule agent.output\nexport publish\nfunction-declaration agent.output.publish {}\n",
        canonicalize(&required),
    );
    let package = package_for(&required, &source);
    write_project(&root, &source, &package);
    let manifest_path = root.join("project.json");
    let mut manifest = parse_json(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let JsonValue::Object(fields) = &mut manifest else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "allowed_capabilities")
        .unwrap()
        .1 = JsonValue::Array(Vec::new());
    fs::write(&manifest_path, format!("{}\n", canonicalize(&manifest))).unwrap();
    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    assert_eq!(
        validate_project_module_surfaces(&root, &checked)
            .unwrap_err()
            .code,
        "function-capability-not-project-allowed"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unused_external_interfaces_do_not_expand_the_local_allowlist() {
    let root =
        std::env::temp_dir().join(format!("revia-wp68-unused-external-{}", std::process::id()));
    let caller = pure_declaration("agent.local", "call", &[]);
    let local_source = format!(
        "re 1.0 compact\nmodule agent.local\nexport call\nfunction-declaration agent.local.call {}\n",
        canonicalize(&caller),
    );
    let writer_source = source(&declaration());
    let writer_package = package(&writer_source);
    let mut package = package_for(&caller, &local_source);
    package.external_interfaces.push(NativeExternalInterface {
        interface: writer_package.modules[0].interface.clone(),
        interface_digest: writer_package.modules[0].interface_digest.clone(),
        module: "agent.output".to_owned(),
        package_digest: format!("sha256:{}", "e".repeat(64)),
    });
    write_project(&root, &local_source, &package);
    let manifest_path = root.join("project.json");
    let mut manifest = parse_json(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let JsonValue::Object(fields) = &mut manifest else {
        panic!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "allowed_capabilities")
        .unwrap()
        .1 = JsonValue::Array(Vec::new());
    fs::write(&manifest_path, format!("{}\n", canonicalize(&manifest))).unwrap();
    let checked = load_project_directory_with_diagnostics(&root).unwrap();
    validate_project_module_surfaces(&root, &checked).unwrap();
    fs::remove_dir_all(root).unwrap();
}

fn interface_json(interface: &NativeInterface) -> JsonValue {
    let exports = interface
        .exports
        .iter()
        .map(|export| {
            JsonValue::Object(vec![
                (
                    "contract_digest".to_owned(),
                    JsonValue::String(export.contract_digest.clone()),
                ),
                (
                    "effect_contract".to_owned(),
                    export.effect_contract.as_ref().unwrap().to_json(),
                ),
                ("kind".to_owned(), JsonValue::String(export.kind.clone())),
                ("name".to_owned(), JsonValue::String(export.name.clone())),
            ])
        })
        .collect();
    let dependencies = interface
        .dependencies
        .iter()
        .map(|dependency| {
            let mut fields = vec![
                (
                    "binding".to_owned(),
                    JsonValue::String(dependency.binding.clone()),
                ),
                (
                    "interface_digest".to_owned(),
                    JsonValue::String(dependency.interface_digest.clone()),
                ),
                (
                    "module".to_owned(),
                    JsonValue::String(dependency.module.clone()),
                ),
            ];
            if let Some(package_digest) = &dependency.package_digest {
                fields.push((
                    "package_digest".to_owned(),
                    JsonValue::String(package_digest.clone()),
                ));
            }
            fields.push((
                "scope".to_owned(),
                JsonValue::String(dependency.scope.clone()),
            ));
            JsonValue::Object(fields)
        })
        .collect();
    JsonValue::Object(vec![
        ("dependencies".to_owned(), JsonValue::Array(dependencies)),
        ("exports".to_owned(), JsonValue::Array(exports)),
        (
            "module".to_owned(),
            JsonValue::String(interface.module.clone()),
        ),
        (
            "schema".to_owned(),
            JsonValue::String(interface.schema.clone()),
        ),
    ])
}
