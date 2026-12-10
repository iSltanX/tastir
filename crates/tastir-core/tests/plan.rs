//! Acceptance tests of phase PP.1 (roadmap MP, ADR-0016): the intent and profile formats, the
//! derivation of every planned value, and the feasibility of an intent.
//!
//! - three intents of three domains pass the generated schema, and each is bilingual (Arabic and
//!   Latin), with an LTR mirror that plans the same contract;
//! - the profiles are data: the planning code names no domain, and a fourth profile written here
//!   plans without a line of code;
//! - every value of a planned contract is `planned`, with a derivation whose every input points to
//!   the exact place it was declared;
//! - an infeasible intent says which constraint fails, on what, and why.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::Document;
use tastir_core::contract::{Contract, InputSource};
use tastir_core::intent::Intent;
use tastir_core::plan::{
    Feasibility, FeasibilityReason, FontSet, PlanError, PlanReport, UnplannedReason, audit, plan,
};
use tastir_core::profile::Profile;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(rel)).unwrap()).unwrap()
}

fn intent_of(v: &Value) -> Intent {
    serde_json::from_value(v.clone()).unwrap()
}

fn profile_of(v: &Value) -> Profile {
    serde_json::from_value(v.clone()).unwrap()
}

/// The example intents (originals, not mirrors), with their profiles.
fn examples() -> Vec<(String, Value, Value)> {
    let mut out = Vec::new();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(repo().join("examples/intent"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.ends_with(".intent.json") && !n.ends_with(".ltr.intent.json")
        })
        .collect();
    paths.sort();
    for p in paths {
        let intent: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let id = intent["profile"]["id"].as_str().unwrap().to_owned();
        let profile = read_json(&format!("examples/profiles/{id}.profile.json"));
        out.push((
            p.file_name().unwrap().to_string_lossy().into_owned(),
            intent,
            profile,
        ));
    }
    out
}

/// The fonts an example intent names, read relative to `examples/intent` (where the intents
/// are), as the surfaces read them.
fn fonts_of(intent: &Value) -> FontSet {
    let mut set = FontSet::new();
    for f in intent["fonts"].as_array().unwrap() {
        if let Some(file) = f["file"].as_str() {
            let bytes = std::fs::read(repo().join("examples/intent").join(file)).unwrap();
            let font = tastir_core::typeset::Font::from_bytes(bytes).unwrap();
            set.insert(f["id"].as_str().unwrap(), font);
        }
    }
    set
}

fn run(intent: &Value, profile: &Value) -> PlanReport {
    plan(
        &intent_of(intent),
        &profile_of(profile),
        &fonts_of(intent),
        None,
    )
    .expect("plans")
}

fn schema(name: &str) -> Value {
    read_json(&format!("schemas/{name}"))
}

fn schema_errors(schema: &Value, instance: &Value) -> Vec<String> {
    let v = jsonschema::validator_for(schema).expect("schema compiles");
    v.iter_errors(instance)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect()
}

#[test]
fn three_bilingual_intents_of_three_domains_pass_the_schema() {
    let intent_schema = schema("tastir.intent.v0.1.schema.json");
    let mut domains = std::collections::BTreeSet::new();
    let mut bilingual = std::collections::BTreeSet::new();
    for (name, intent, _) in examples() {
        assert!(schema_errors(&intent_schema, &intent).is_empty(), "{name}");
        let scripts: Vec<&str> = intent["scripts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["script"].as_str().unwrap())
            .collect();
        let domain = intent["profile"]["id"].as_str().unwrap().to_owned();
        if scripts.contains(&"Arab") && scripts.contains(&"Latn") {
            bilingual.insert(domain.clone());
        }
        domains.insert(domain);
    }
    assert_eq!(
        domains.iter().map(String::as_str).collect::<Vec<_>>(),
        ["editorial", "slides", "ui"]
    );
    // The Arabic acceptance: one bilingual (Arabic and Latin) intent at least in every domain.
    assert_eq!(bilingual, domains);
    // And the schema rejects what it must: an unknown field, a wrong medium.
    let (_, intent, _) = &examples()[0];
    let mut typo = intent.clone();
    typo["choices"]["type_scale"]["ratoi"] = json!(1.2);
    assert!(!schema_errors(&intent_schema, &typo).is_empty());
    let mut medium = intent.clone();
    medium["medium"] = json!("pptx");
    assert!(!schema_errors(&intent_schema, &medium).is_empty());
}

#[test]
fn the_profiles_pass_their_schema_and_cite_a_source_for_every_convention() {
    let profile_schema = schema("tastir.profile.v0.1.schema.json");
    for id in ["ui", "slides", "editorial"] {
        let p = read_json(&format!("examples/profiles/{id}.profile.json"));
        assert!(schema_errors(&profile_schema, &p).is_empty(), "{id}");
        assert!(
            tastir_core::validate::profile(&profile_of(&p)).is_empty(),
            "{id}"
        );
    }
    // A rule without a source is refused, and so is a default choice group without one.
    let mut p = read_json("examples/profiles/ui.profile.json");
    p["rules"][0]["sources"] = json!([]);
    p["planning"]["choices"]["spacing"]["sources"] = json!([]);
    let codes: Vec<_> = tastir_core::validate::profile(&profile_of(&p))
        .into_iter()
        .map(|i| (i.path, i.code))
        .collect();
    assert!(codes.contains(&("/rules/0/sources".into(), "convention-without-source")));
    assert!(codes.contains(&(
        "/planning/choices/spacing/sources".into(),
        "convention-without-source"
    )));
}

/// The value at a JSON pointer, compared with numbers as f64 (`16` and `16.0` are one value).
fn normalize(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(normalize).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), normalize(v))).collect())
        }
        other => other.clone(),
    }
}

fn values_with_provenance(c: &Contract) -> usize {
    c.tokens.len()
        + c.system.scales.len()
        + c.system.grids.len()
        + c.system.rhythms.len()
        + c.system.spacing.len()
        + c.system.harmonizations.len()
        + c.rules.len()
}

#[test]
fn every_planned_value_has_a_derivation_whose_inputs_point_to_their_declaration() {
    let contract_schema = schema("tastir.contract.v0.4.schema.json");
    let plan_schema = schema("tastir.plan.v0.1.schema.json");
    for (name, intent, profile) in examples() {
        let r = run(&intent, &profile);
        let report = serde_json::to_value(&r).unwrap();
        assert!(schema_errors(&plan_schema, &report).is_empty(), "{name}");
        assert!(
            schema_errors(&contract_schema, &report["contract"]).is_empty(),
            "{name}"
        );
        assert!(
            audit(&r.contract).is_empty(),
            "{name}: {:?}",
            audit(&r.contract)
        );
        assert!(tastir_core::validate::plan(&r).is_empty(), "{name}");
        assert!(
            values_with_provenance(&r.contract) > 0,
            "{name} planned nothing"
        );
        assert_eq!(
            r.summary.planned as usize,
            values_with_provenance(&r.contract)
        );
        // Each input's source resolves, in the intent or the profile, to the very value used.
        for d in &r.contract.derivations {
            assert!(!d.inputs.is_empty(), "{name}: {} has no input", d.id);
            for (input, value) in &d.inputs {
                let declared = match &d.from[input] {
                    InputSource::Intent(p) => intent.pointer(p),
                    InputSource::Profile(p) => profile.pointer(p),
                    InputSource::Derivation(_) => continue,
                };
                assert_eq!(
                    declared.map(normalize),
                    Some(normalize(value)),
                    "{name}: derivation {} input {input} does not match its source {:?}",
                    d.id,
                    d.from[input]
                );
            }
        }
    }
}

#[test]
fn a_mirror_plans_the_same_contract() {
    for (name, intent, profile) in examples() {
        let mirror_name = name.replace(".intent.json", ".ltr.intent.json");
        let mirror = read_json(&format!("examples/intent/{mirror_name}"));
        assert_ne!(intent["direction"], mirror["direction"], "{name}");
        let mut a = run(&intent, &profile).contract;
        let mut b = run(&mirror, &profile).contract;
        // Only the names differ: the system, the rules and every derivation are the same.
        for c in [&mut a, &mut b] {
            c.id = None;
            c.description = None;
            c.intent = None;
        }
        assert_eq!(a, b, "{name}: the mirror planned another contract");
    }
}

#[test]
fn planning_is_deterministic() {
    for (name, intent, profile) in examples() {
        let once = serde_json::to_string(&run(&intent, &profile)).unwrap();
        let again = serde_json::to_string(&run(&intent, &profile)).unwrap();
        assert_eq!(once, again, "{name}");
    }
}

/// String literals in a Rust source file (good enough for this check: no raw strings there).
fn literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = src.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            while let Some(d) = chars.next() {
                match d {
                    '\\' => {
                        chars.next();
                    }
                    '"' => break,
                    _ => s.push(d),
                }
            }
            out.push(s);
        }
    }
    out
}

#[test]
fn the_planning_code_names_no_domain() {
    let dir = repo().join("crates/tastir-core/src");
    let mut files = vec![
        dir.join("intent.rs"),
        dir.join("profile.rs"),
        dir.join("validate/planning.rs"),
    ];
    for e in std::fs::read_dir(dir.join("plan")).unwrap() {
        files.push(e.unwrap().path());
    }
    let mut domains: Vec<String> = Vec::new();
    for e in std::fs::read_dir(repo().join("examples/profiles")).unwrap() {
        let p: Value =
            serde_json::from_str(&std::fs::read_to_string(e.unwrap().path()).unwrap()).unwrap();
        domains.push(p["id"].as_str().unwrap().to_owned());
        for r in p["roles"].as_array().unwrap() {
            domains.push(r["id"].as_str().unwrap().to_owned());
        }
        for s in p["planning"]["sizes"].as_array().into_iter().flatten() {
            domains.push(s["id"].as_str().unwrap().to_owned());
        }
    }
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        for lit in literals(&src) {
            assert!(
                !domains.contains(&lit),
                "{} names `{lit}`, which only a profile may name",
                f.display()
            );
        }
    }
}

#[test]
fn a_fourth_domain_is_a_profile_not_code() {
    // Wayfinding signs, written here and nowhere in the core: roles, a rule, a size preset, a
    // default spacing and a constraint, each citing its source.
    let profile = json!({
        "format": "tastir.profile/0.1", "id": "signage", "version": "0",
        "sources": [{"id": "s", "kind": "assumption", "title": "A test profile"}],
        "roles": [{"id": "sign-text"}],
        "rules": [{
            "id": "sign.size", "applies_to": ["sign-text"],
            "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]}},
            "tolerance": {"value": 1, "unit": "mm", "reason": "test"}, "sources": ["s"]
        }],
        "planning": {
            "sizes": [{"id": "panel", "unit": "mm", "inline_size": 600, "block_size": 300, "sources": ["s"]}],
            "choices": {"spacing": {"unit": "mm", "base": 10, "multiples": [1, 2, 4], "sources": ["s"]}},
            "constraints": [{"id": "sign.min", "kind": {"type": "min-font-size", "roles": ["sign-text"], "min": {"value": 20, "unit": "mm"}}, "sources": ["s"]}]
        }
    });
    let intent = json!({
        "format": "tastir.intent/0.1", "id": "exit-sign", "profile": {"id": "signage", "version": "0"},
        "medium": "svg", "direction": "rtl",
        "space": {"kind": "pages", "unit": "mm", "entries": [{"id": "panel", "preset": "panel"}]},
        "scripts": [{"script": "Arab", "languages": ["ar"]}, {"script": "Latn", "languages": ["en"]}],
        "fonts": [{"id": "sign", "family": "Noto Sans Arabic", "scripts": ["Arab", "Latn"]}],
        "roles": [{"id": "sign-text", "select": {"css": ["#exit"]}, "font_size": {"value": 25, "unit": "mm"}}],
        "content": [{"role": "sign-text", "lang": "ar", "text": "مخرج"}, {"role": "sign-text", "lang": "en", "text": "Exit"}],
        "choices": {"type_scale": {"unit": "mm", "definition": {"method": "explicit", "values": [25, 50, 100]}}}
    });
    let r = run(&intent, &profile);
    assert!(audit(&r.contract).is_empty());
    assert_eq!(r.contract.rules.len(), 1);
    assert_eq!(r.contract.system.spacing[0].base, 10.0);
    assert_eq!(r.feasibility[0].status, Feasibility::Feasible);
    assert!(Document::from_json(&serde_json::to_string(&r).unwrap()).is_ok());
}

#[test]
fn an_infeasible_intent_says_which_constraint_fails_and_why() {
    let intent = read_json("examples/intent/slides-infeasible.intent.json");
    let profile = read_json("examples/profiles/slides.profile.json");
    let r = run(&intent, &profile);
    let infeasible: Vec<(&str, Option<&str>, &str, FeasibilityReason)> = r
        .feasibility
        .iter()
        .filter(|f| f.status == Feasibility::Infeasible)
        .map(|f| {
            (
                f.constraint.as_str(),
                f.subject.as_deref(),
                f.method.as_str(),
                f.reason.unwrap(),
            )
        })
        .collect();
    assert_eq!(
        infeasible,
        [
            (
                "grid.slide",
                Some("slide"),
                "grid.adds-up/1",
                FeasibilityReason::DoesNotAddUp
            ),
            (
                "body.legible",
                Some("body"),
                "min-font-size.declared/1",
                FeasibilityReason::BelowMinimum
            ),
            // The Latin text, at 20 px × the declared factor 0.9, is below the minimum too
            // (ADR-0017 §8).
            (
                "body.legible",
                Some("body"),
                "min-font-size.harmonized/1",
                FeasibilityReason::BelowMinimum
            ),
            (
                "text.rhythm",
                Some("body"),
                "rhythm-multiple.declared/1",
                FeasibilityReason::NotAMultiple
            ),
        ]
    );
    assert_eq!(r.summary.infeasible, 4);
    // The contradictory grid is not planned, and says why; the rest of the system is.
    assert!(r.contract.system.grids.is_empty());
    assert!(
        r.unplanned
            .iter()
            .any(|u| u.id == "slide" && u.reason == UnplannedReason::Infeasible)
    );
    // A constraint on the unplanned grid abstains with a reason, it does not pass.
    let whole = r
        .feasibility
        .iter()
        .find(|f| f.constraint == "grid.whole-pixels")
        .unwrap();
    assert_eq!(whole.status, Feasibility::Abstain);
    assert_eq!(whole.reason, Some(FeasibilityReason::NotPlanned));
    assert!(audit(&r.contract).is_empty());
}

#[test]
fn nothing_is_left_pending_and_nothing_is_invented() {
    let (_, intent, profile) = examples()
        .into_iter()
        .find(|(n, ..)| n.starts_with("editorial"))
        .unwrap();
    let r = run(&intent, &profile);
    // After PP.3 every method of the plan is implemented.
    assert!(
        r.unplanned
            .iter()
            .all(|u| u.reason != UnplannedReason::MethodPending),
        "{:?}",
        r.unplanned
    );
    let method = |id: &str| {
        r.contract
            .derivations
            .iter()
            .find(|d| d.id.as_str() == id)
            .map(|d| d.method.as_str())
    };
    assert_eq!(
        method("harmonization.harmonization"),
        Some("harmonization.ink-match/1")
    );
    assert_eq!(
        method("token.font.size.heading"),
        Some("type-scale.role-size/1")
    );
    assert_eq!(
        method("token.line-height.heading"),
        Some("line-height.ink-collision-free/1")
    );
    // The grid declared without its column width is solved: 210 − 24 − 20 − 6 over 2 columns.
    let grid = &r.contract.system.grids[0];
    assert_eq!((grid.columns, grid.column_width), (2, 80.0));
    assert_eq!(method("grid.page"), Some("grid.integer-solve/1"));
    // A rule on a role the intent does not bind is reported with the binding it lacks.
    let rule = r.unplanned.iter().find(|u| u.id == "text.size").unwrap();
    assert_eq!(rule.reason, UnplannedReason::InputMissing);
    assert_eq!(
        rule.missing,
        [InputSource::Intent("/roles/2/select".into())]
    );
    // Without the fonts, what measures ink is not guessed: it names the files it lacks.
    let blind = plan(
        &intent_of(&intent),
        &profile_of(&profile),
        &FontSet::new(),
        None,
    )
    .unwrap();
    let h = blind
        .unplanned
        .iter()
        .find(|u| u.id == "harmonization")
        .unwrap();
    assert_eq!(h.reason, UnplannedReason::InputMissing);
    assert_eq!(
        h.missing,
        [
            InputSource::Intent("/fonts/0/file".into()),
            InputSource::Intent("/fonts/1/file".into())
        ]
    );
    assert!(blind.contract.system.harmonizations.is_empty());
    assert!(!blind.contract.tokens.contains_key("line-height.heading"));
}

#[test]
fn the_profile_supplies_only_what_the_intent_leaves_out() {
    let (_, intent, profile) = examples()
        .into_iter()
        .find(|(n, ..)| n.starts_with("ui"))
        .unwrap();
    let r = run(&intent, &profile);
    let space = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "spacing.space")
        .unwrap();
    assert_eq!(
        space.from["base"],
        InputSource::Profile("/planning/choices/spacing/base".into())
    );
    // Declared in the intent, the group is the intent's, whole.
    let mut own = intent.clone();
    own["choices"]["spacing"] = json!({"unit": "css-px", "base": 8, "multiples": [1, 2]});
    let r = run(&own, &profile);
    let space = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "spacing.space")
        .unwrap();
    assert_eq!(
        space.from["multiples"],
        InputSource::Intent("/choices/spacing/multiples".into())
    );
    assert_eq!(r.contract.system.spacing[0].multiples, [1.0, 2.0]);
}

#[test]
fn plan_refuses_another_profile_and_invalid_documents() {
    let (_, intent, _) = examples()
        .into_iter()
        .find(|(n, ..)| n.starts_with("ui"))
        .unwrap();
    let slides = read_json("examples/profiles/slides.profile.json");
    assert!(matches!(
        plan(
            &intent_of(&intent),
            &profile_of(&slides),
            &FontSet::new(),
            None
        ),
        Err(PlanError::ProfileMismatch { .. })
    ));
    let ui = read_json("examples/profiles/ui.profile.json");
    let mut bad = intent.clone();
    bad["space"]["entries"][0]["id"] = json!("type");
    bad["content"][0]["lang"] = json!("de");
    let Err(PlanError::Invalid(issues)) =
        plan(&intent_of(&bad), &profile_of(&ui), &FontSet::new(), None)
    else {
        panic!("an invalid intent was planned");
    };
    let codes: Vec<&str> = issues.iter().map(|(_, i)| i.code).collect();
    assert!(codes.contains(&"reserved-id"), "{codes:?}");
    assert!(codes.contains(&"dangling-ref"), "{codes:?}");
}

#[test]
fn contract_0_4_reads_0_3_and_checks_what_0_4_adds() {
    // A 0.3 document is read as before; what 0.4 added is refused in it.
    let mut c = read_json("examples/planned/bilingual.contract.json");
    assert!(
        Document::from_json(&c.to_string())
            .unwrap()
            .validate()
            .is_empty()
    );
    c["intent"] = json!({"id": "x"});
    c["derivations"][0]["from"] = json!({"base": {"intent": "/choices/type_scale/definition"}});
    let issues = Document::from_json(&c.to_string()).unwrap().validate();
    assert_eq!(
        issues
            .iter()
            .filter(|i| i.code == "field-not-in-version")
            .count(),
        2
    );
    // In 0.4: a source names an input, resolves to a declared document, and no derivation
    // depends on itself.
    let mut c = read_json("examples/planned/ui-bilingual.contract.json");
    assert!(
        Document::from_json(&c.to_string())
            .unwrap()
            .validate()
            .is_empty()
    );
    c["derivations"][0]["from"]["nothing"] = json!({"intent": "/fonts/0"});
    c["derivations"][1]["inputs"]["seed"] = json!(1);
    c["derivations"][1]["from"]["seed"] = json!({"derivation": c["derivations"][1]["id"]});
    c["derivations"][2]["from"]["unit"] = json!({"intent": "choices"});
    let codes: Vec<&str> = Document::from_json(&c.to_string())
        .unwrap()
        .validate()
        .into_iter()
        .map(|i| i.code)
        .collect();
    assert!(codes.contains(&"dangling-ref"), "{codes:?}");
    assert!(codes.contains(&"derivation-cycle"), "{codes:?}");
    assert!(codes.contains(&"pointer-ill-formed"), "{codes:?}");
}

#[test]
fn a_plan_report_must_count_what_it_holds() {
    let r = read_json("examples/planned/ui-bilingual.plan.json");
    assert!(
        Document::from_json(&r.to_string())
            .unwrap()
            .validate()
            .is_empty()
    );
    let mut wrong = r.clone();
    wrong["summary"]["planned"] = json!(0);
    let mut unexplained = r.clone();
    unexplained["feasibility"][0]["reason"] = json!("method-pending");
    let mut undrived = r;
    undrived["contract"]["rules"][0]["provenance"] = json!({"origin": "declared"});
    for (doc, code) in [
        (wrong, "summary-mismatch"),
        (unexplained, "reason-mismatch"),
        (undrived, "value-not-derived"),
    ] {
        let codes: Vec<&str> = Document::from_json(&doc.to_string())
            .unwrap()
            .validate()
            .into_iter()
            .map(|i| i.code)
            .collect();
        assert!(codes.contains(&code), "{code}: {codes:?}");
    }
}

#[test]
fn decimal_values_and_same_units_compare_as_declared() {
    let profile = read_json("examples/profiles/ui.profile.json");
    let mut intent = read_json("examples/intent/ui-bilingual.intent.json");
    // 0.3 / 0.1 is 2.9999999999999996 in binary: still three rhythm steps.
    intent["choices"]["rhythm"] = json!({"unit": "css-px", "step": 0.1, "origin": 0});
    intent["roles"][0]["line_height"] = json!({"value": 0.3, "unit": "px"});
    // `rem` against `rem` needs no root size.
    intent["roles"][1]["font_size"] = json!({"value": 1, "unit": "rem"});
    intent["constraints"][0]["kind"]["min"] = json!({"value": 0.75, "unit": "rem"});
    let r = run(&intent, &profile);
    let verdict = |constraint: &str, subject: &str| {
        r.feasibility
            .iter()
            .find(|f| f.constraint == constraint && f.subject.as_deref() == Some(subject))
            .map(|f| (f.status, f.reason))
            .unwrap()
    };
    assert_eq!(
        verdict("body.rhythm", "body"),
        (Feasibility::Feasible, None)
    );
    assert_eq!(
        verdict("text.min-size", "label"),
        (Feasibility::Feasible, None)
    );
    // The body's 16 px against 0.75 rem cannot be compared without a root size.
    assert_eq!(
        verdict("text.min-size", "body"),
        (
            Feasibility::Abstain,
            Some(FeasibilityReason::UnitNotConvertible)
        )
    );
}

#[test]
fn a_container_wider_than_its_preset_is_refused() {
    let profile = read_json("examples/profiles/slides.profile.json");
    let mut intent = read_json("examples/intent/slides-bilingual.intent.json");
    intent["space"]["entries"][0]["container_inline_size"] = json!(1400);
    let Err(PlanError::Invalid(issues)) = plan(
        &intent_of(&intent),
        &profile_of(&profile),
        &FontSet::new(),
        None,
    ) else {
        panic!("a container wider than the slide was planned");
    };
    assert_eq!(issues[0].1.code, "out-of-range");
    assert_eq!(issues[0].1.path, "/space/entries/0/container_inline_size");
}

#[test]
fn the_root_pointer_is_a_pointer() {
    let mut c = read_json("examples/planned/ui-bilingual.contract.json");
    c["derivations"][0]["from"]["family"] = json!({"intent": ""});
    let codes: Vec<&str> = Document::from_json(&c.to_string())
        .unwrap()
        .validate()
        .into_iter()
        .map(|i| i.code)
        .collect();
    assert!(!codes.contains(&"pointer-ill-formed"), "{codes:?}");
}

#[test]
fn the_intent_digest_comes_from_the_caller_and_is_well_formed() {
    let rel = "examples/intent/ui-bilingual.intent.json";
    let intent = read_json(rel);
    let profile = read_json("examples/profiles/ui.profile.json");
    // The caller gives the digest of the bytes it read; `plan` does not compute one.
    let digest = tastir_core::typeset::sha256_hex(&std::fs::read(repo().join(rel)).unwrap());
    let r = plan(
        &intent_of(&intent),
        &profile_of(&profile),
        &fonts_of(&intent),
        Some(&digest),
    )
    .unwrap();
    assert_eq!(r.contract.intent.as_ref().unwrap().sha256, Some(digest));
    assert!(tastir_core::validate::plan(&r).is_empty());
    let r = run(&intent, &profile);
    assert_eq!(r.contract.intent.as_ref().unwrap().sha256, None);
    let c = serde_json::to_value(&r.contract).unwrap();
    assert!(c["intent"].get("sha256").is_none(), "absent, not null");

    // A present digest is 64 lowercase hex digits, with the code of every fingerprint.
    let codes = |h: &str| -> Vec<(String, &'static str)> {
        let mut c = read_json("examples/planned/ui-bilingual.contract.json");
        c["intent"]["sha256"] = json!(h);
        Document::from_json(&c.to_string())
            .unwrap()
            .validate()
            .into_iter()
            .map(|i| (i.path, i.code))
            .collect()
    };
    let good = "0123456789abcdef".repeat(4);
    assert!(codes(&good).is_empty(), "{:?}", codes(&good));
    for bad in [
        "0123456789ABCDEF".repeat(4),
        good[..63].to_owned(),
        format!("{good}0"),
        "g".repeat(64),
        String::new(),
    ] {
        assert_eq!(
            codes(&bad),
            vec![("/intent/sha256".to_owned(), "bad-sha256")],
            "{bad}"
        );
    }
}

#[test]
fn contract_0_3_schema_is_unchanged_by_the_intent_digest() {
    // The 0.3 schema has no `intent` at all, so the digest leaves it byte for byte as published.
    let (_, schema) = tastir_core::schema::all()
        .into_iter()
        .find(|(name, _)| *name == "tastir.contract.v0.3.schema.json")
        .unwrap();
    let text = tastir_core::schema::to_file_text(&schema);
    assert_eq!(
        text,
        std::fs::read_to_string(repo().join("schemas/tastir.contract.v0.3.schema.json")).unwrap()
    );
    assert!(!text.contains("IntentRef"));
    let (_, v0_4) = tastir_core::schema::all()
        .into_iter()
        .find(|(name, _)| *name == "tastir.contract.v0.4.schema.json")
        .unwrap();
    assert!(v0_4["$defs"]["IntentRef"]["properties"]["sha256"].is_object());
    assert_eq!(v0_4["$defs"]["IntentRef"]["required"], json!(["id"]));
}
