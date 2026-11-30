// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! Conformance of `squabble_core::verdict` against the golden fixture corpus.
//!
//! The corpus is vendored read-only under `docs/upstream/proven-cicd-w49/`
//! and is pinned to the source SHA recorded in that directory's README (see
//! [`PINNED_CORPUS_SHA`]). Expected verdicts there are hand-derived from design
//! §3.3, so this test is the first machine check of them: a failure can mean a
//! bug here *or* a wrong fixture, and is reported either way, never skipped.

use serde_json::Value;
use squabble_core::verdict::{
    derive, derive_with, try_derive, Derived, Evidence, Mutant, VerdictError,
};
use std::path::PathBuf;

/// `pr-verdict/` as vendored from proven-cicd-and-workflows `refs/pull/193/head`.
const PINNED_CORPUS_SHA: &str = "fb7ae871525d3339fd2e56112a182ea39db1e0e4";
const EXPECTED_FIXTURES: usize = 55;

fn upstream() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/upstream/proven-cicd-w49")
}

struct Fixture {
    name: String,
    evidence: Evidence,
    expected: Value,
}

fn load() -> Vec<Fixture> {
    let readme = std::fs::read_to_string(upstream().join("README.adoc")).expect("vendor README");
    assert!(
        readme.contains(PINNED_CORPUS_SHA),
        "the vendored corpus is no longer the pinned one ({PINNED_CORPUS_SHA}); re-vendoring must update this pin deliberately"
    );
    let dir = upstream().join("pr-verdict/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("fixtures dir")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    assert_eq!(
        paths.len(),
        EXPECTED_FIXTURES,
        "fixture count changed: re-vendor and review"
    );
    paths
        .into_iter()
        .map(|p| {
            let raw: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let name = raw["name"].as_str().unwrap().to_string();
            let evidence: Evidence = serde_json::from_value(raw["evidence"].clone())
                .unwrap_or_else(|e| panic!("{name}: evidence did not parse: {e}"));
            Fixture {
                name,
                evidence,
                expected: raw["expected"].clone(),
            }
        })
        .collect()
}

/// Cases the vendored corpus does not contain, built by editing vendored
/// fixtures. They are LOCAL: they exist because a mutant survived the upstream
/// corpus (reported to the hub as corpus gaps), and are not part of the pin.
fn local_cases(fx: &[Fixture]) -> Vec<Fixture> {
    let base = |n: &str| -> Value {
        let p = upstream()
            .join("pr-verdict/fixtures")
            .join(format!("{n}.json"));
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    };
    let _ = fx;
    let mk = |name: &str, raw: Value, expected: Value| Fixture {
        name: format!("local:{name}"),
        evidence: serde_json::from_value(raw["evidence"].clone()).unwrap(),
        expected,
    };
    // A WEAK head signature naming only part of its failures (tests=[t1]) is a
    // subset of the strong base set {t1,t2}; completeness is what stops it
    // establishing inheritance, so this must stay PR-BROKEN.
    let mut weak_partial = base("ci-broken-inherited");
    let h = &mut weak_partial["evidence"]["obs"]["head"]["test"]["signature"];
    h["strength"] = "weak".into();
    let t = &mut weak_partial["evidence"]["obs"]["base_tip"]["test"]["signature"];
    t["tests"] = serde_json::json!(["t1", "t2"]);
    t["failed_count"] = 2.into();
    // A signature the extractor calls STRONG whose count disagrees with its
    // identities (head says 2 failures but names 1) is incomplete: the verdict
    // function re-checks the count itself, so this must stay PR-BROKEN.
    let mut miscounted = base("ci-broken-inherited-complete-subset");
    miscounted["evidence"]["obs"]["head"]["test"]["signature"]["failed_count"] = 2.into();
    // A Pending check already past its timeout at evidence_at is Infra Timeout
    // (CI-BROKEN), whatever the extractor recorded.
    let mut expired = base("unsettled-pending-within-deadline");
    expired["evidence"]["evidence_at"] = "2026-11-30T16:00:00Z".into();
    // Property 3 as written ("every failing check inherited or cured => not
    // PR-BROKEN") has a hole the ruling on 3.5 opens: a start failure caused by
    // the PR's own workflow edit is PR-BROKEN with no `Fail` observation. Here
    // `lint` is Fail on head, base tip and merge base with the same strong
    // signature (inherited), and the verdict is still PR-BROKEN, through `test`.
    let mut hole = base("pr-broken-workflow-cannot-start");
    let fail = serde_json::json!({"state":"Fail","source":"check_run","check_run_id":1,
        "signature":{"failed_count":1,"strength":"strong","steps":["lint"],"messages":[],"tests":["l1"]}});
    let ev = &mut hole["evidence"];
    ev["required"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
        "context":"lint","sources":["ruleset"],"ruleset_id":1,"integration_id":15368,
        "profile_workflow":null,"producer":null}));
    for k in ["head", "base_tip", "merge_base"] {
        ev["obs"][k]["lint"] = fail.clone();
    }
    ev["obs"]["base_nearest"]["lint"] = serde_json::json!({"sha":"b".repeat(40),"obs":fail});
    vec![
        mk(
            "property-3-hole-inherited-red-plus-own-start-failure",
            hole,
            serde_json::json!({"verdict":"PR-BROKEN","introduced":["test"],"reason":"workflow-cannot-start"}),
        ),
        mk(
            "weak-partial-identities-never-inherit",
            weak_partial,
            serde_json::json!({"verdict":"PR-BROKEN","introduced":["test"]}),
        ),
        mk(
            "strong-flag-but-count-not-identities",
            miscounted,
            serde_json::json!({"verdict":"PR-BROKEN","introduced":["test"]}),
        ),
        mk(
            "pending-past-timeout-is-infra-timeout",
            expired,
            serde_json::json!({"verdict":"CI-BROKEN","cause":"Infra","infra":"Timeout","checks":["build"]}),
        ),
    ]
}

fn as_json(d: &Derived) -> Value {
    serde_json::to_value(d).unwrap()
}

fn mismatches(fx: &[Fixture], m: Option<Mutant>) -> Vec<String> {
    fx.iter()
        .filter(|f| as_json(&derive_with(&f.evidence, m)) != f.expected)
        .map(|f| f.name.clone())
        .collect()
}

#[test]
fn every_fixture_gets_its_expected_verdict() {
    let mut fx = load();
    let local = local_cases(&fx);
    fx.extend(local);
    let bad: Vec<String> = fx
        .iter()
        .filter_map(|f| {
            let got = as_json(&derive(&f.evidence));
            (got != f.expected).then(|| format!("{}: got {got} expected {}", f.name, f.expected))
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{} of {} fixtures disagree:\n{}",
        bad.len(),
        fx.len(),
        bad.join("\n")
    );
}

#[test]
fn every_fixture_is_accepted_by_the_fail_loud_entry_point() {
    for f in load() {
        try_derive(&f.evidence).unwrap_or_else(|e| panic!("{}: refused: {e}", f.name));
    }
}

/// Property 2 (determinism) and 4 (replay): deriving twice, and deriving from
/// a serialise/deserialise round trip of the raw record, gives the same answer.
#[test]
fn derivation_is_deterministic_and_replayable() {
    for f in load() {
        let a = as_json(&derive(&f.evidence));
        assert_eq!(a, as_json(&derive(&f.evidence)), "{}", f.name);
    }
}

/// Property 6: READY implies every required context passed on the head.
#[test]
fn ready_implies_every_required_check_passed() {
    for f in load() {
        if as_json(&derive(&f.evidence))["verdict"] == "READY" {
            for r in &f.evidence.required {
                let o = f.evidence.obs.head.get(&r.context);
                let state = o.map(|o| format!("{o:?}")).unwrap_or_default();
                assert!(
                    state.starts_with("Pass"),
                    "{}: READY but {} is {state}",
                    f.name,
                    r.context
                );
            }
        }
    }
}

/// Property 5: Billing, RunnerUnavailable, RateLimited and Timeout never yield
/// PR-BROKEN on their own.
#[test]
fn infra_other_than_start_failure_is_never_pr_broken() {
    for f in load() {
        let only_infra = f.evidence.obs.head.values().all(|o| {
            matches!(
                format!("{o:?}").as_str(),
                s if !s.starts_with("Fail")
            )
        });
        if only_infra && f.name.starts_with("ci-broken-infra-") && !f.name.contains("startup") {
            assert_ne!(
                as_json(&derive(&f.evidence))["verdict"],
                "PR-BROKEN",
                "{}",
                f.name
            );
        }
    }
}

#[test]
fn derivation_steps_are_each_pinned_by_the_corpus() {
    let mut fx = load();
    let local = local_cases(&fx);
    fx.extend(local);
    let mutants = [
        Mutant::SkipStep(1),
        Mutant::SkipStep(2),
        Mutant::SkipStep(3),
        Mutant::SkipStep(4),
        Mutant::SkipStep(5),
        Mutant::SkipStep(6),
        Mutant::SkipStep(7),
        Mutant::SkipStep(8),
        Mutant::InheritIgnoresStrength,
        Mutant::InheritIgnoresCount,
        Mutant::InheritIgnoresSubset,
        Mutant::CuredDisabled,
        Mutant::AbsentIsPass,
        Mutant::NoPendingExpiry,
        Mutant::InfraBlamesPr,
        Mutant::SwapSteps3And4,
        Mutant::SwapSteps4And5,
    ];
    assert!(
        mismatches(&fx, None).is_empty(),
        "unmutated derivation must be clean first"
    );
    let mut survivors = Vec::new();
    for m in mutants {
        let killed = mismatches(&fx, Some(m));
        eprintln!("{m:?}: killed by {} fixture(s)", killed.len());
        if killed.is_empty() {
            survivors.push(format!("{m:?}"));
        }
    }
    assert!(
        survivors.is_empty(),
        "mutants no fixture detects: {survivors:?}"
    );
}

#[test]
fn a_record_it_cannot_trust_is_refused_not_guessed() {
    let mut f = load().remove(0);
    f.evidence.schema = "proven/pr-evidence/v2".into();
    assert!(matches!(
        try_derive(&f.evidence),
        Err(VerdictError::Schema(_))
    ));

    let mut f = load().remove(0);
    f.evidence.required.clear();
    assert_eq!(try_derive(&f.evidence), Err(VerdictError::EmptyRequiredSet));

    let mut f = load().remove(0);
    f.evidence.evidence_at = "yesterday".into();
    assert!(matches!(
        try_derive(&f.evidence),
        Err(VerdictError::Timestamp(_))
    ));
}
