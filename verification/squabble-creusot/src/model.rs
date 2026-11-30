// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! The invariants, as ordinary executable Rust.
//!
//! Each function here is the *statement* — the same proposition
//! [`crate::contracts`] states to Creusot, in a form that compiles on stable
//! Rust and can be checked against the real implementation. That pairing is the
//! point: the contracted module says what must be true, and the `#[test]`s at
//! the bottom of this file fail loudly if the real `squabble-core` ever stops
//! matching it.
//!
//! Nothing here is a proof, and the tests are not a prover. See
//! `../../docs/CREUSOT.adoc` for what has and has not been discharged.

/// Ruleset acceptance: the gate is `Green` exactly when the required set is
/// non-empty and **every** requirement is satisfied — where satisfied is
/// `Passed` or `Skipped`/`Neutral` (GitHub counts a skip as meeting the
/// requirement, so the gate does too).
///
/// The non-emptiness clause is load-bearing: the vacuous truth of "all zero
/// requirements passed" would otherwise read as a win, and a branch with no
/// required checks is unprotected, not won.
/// Counts are widened before addition so every pair of `u32` inputs is safe.
pub fn accepted(passed: u32, skipped: u32, total: u32) -> bool {
    total > 0 && passed as u64 + skipped as u64 == total as u64
}

/// Evidence-bearing acceptance: a **real** green needs every requirement to
/// have actually passed. A gate satisfied only by skips is `Green` by the
/// ruleset and evidence-free in fact; `squabble` reports the difference rather
/// than letting a skipped required scan read as a scan that ran.
pub fn has_evidence(passed: u32, total: u32) -> bool {
    total > 0 && passed == total
}

/// The statement after a diagnosis: the diagnosis is free, and acceptance is
/// decided by the realised runs alone. Mirrors `contracts::after_diagnosis`,
/// whose postcondition does not mention `diagnosed`.
pub fn after_diagnosis(passed: u32, skipped: u32, total: u32, diagnosed: bool) -> bool {
    let _ = diagnosed;
    accepted(passed, skipped, total)
}

/// The statement after an admission: admission only lets a check *start*. It
/// cannot turn a missing run into a green, so acceptance is unchanged — mirrors
/// `contracts::after_admission`.
pub fn after_admission(passed: u32, skipped: u32, total: u32, admitted: bool) -> bool {
    let _ = admitted;
    accepted(passed, skipped, total)
}

/// The caller's admission decision: a coordinate may start when a policy
/// pattern covers it, or when it is GitHub-owned and the posture says so.
pub fn admits(covered: bool, github_owned: bool) -> bool {
    covered || github_owned
}

/// Admission is required exactly when admission is refused — no third state,
/// no "unknown but let it through". Anything the squabbler cannot establish
/// leaves this decision to the caller; it never guesses a `true`.
pub fn requires_admission(covered: bool, github_owned: bool) -> bool {
    !admits(covered, github_owned)
}

// ---- PR verdict (S4; design 3.6 properties 3 and 5) -----------------------

/// A check is *introduced* by the PR (design 3.3 step 3): it fails on the head,
/// is not `cured` on the base, and either passes on the base tip or fails there
/// with a signature the head does not inherit. `tip_pass` and `tip_fail` are
/// both false when the base has no completed observation (NeverOnBase), which
/// is CI-BROKEN, never the author's.
pub fn introduced(
    head_fail: bool,
    cured: bool,
    tip_pass: bool,
    tip_fail: bool,
    inherits: bool,
) -> bool {
    head_fail && !cured && (tip_pass || (tip_fail && !inherits))
}

/// `cured`: the head carries a failure the base has since fixed (red at the
/// merge base with an inheriting signature, green at the base tip).
pub fn cured(head_fail: bool, mb_fail_inherits: bool, tip_pass: bool) -> bool {
    head_fail && mb_fail_inherits && tip_pass
}

/// Property 3, per check: a failure the base already carries (inherited at the
/// tip, or cured) never makes that check the author's. The verdict-level
/// statement needs the carve-out in `pr_broken_by_infra` below: a start failure
/// the PR itself caused is PR-BROKEN without any `Fail` observation.
pub fn no_blame_for_the_base(
    head_fail: bool,
    cured: bool,
    tip_pass: bool,
    tip_fail: bool,
    inherits: bool,
) -> bool {
    introduced(head_fail, cured, tip_pass, tip_fail, inherits)
}

/// Infra kind codes, in design order. Only `STARTUP_FAILURE` can ever be the
/// author's, and only under the 3.5 ruling.
pub const STARTUP_FAILURE: u8 = 0;
pub const BILLING: u8 = 1;
pub const RUNNER_UNAVAILABLE: u8 = 2;
pub const RATE_LIMITED: u8 = 3;
pub const TIMEOUT: u8 = 4;

/// Property 5: an infra observation yields PR-BROKEN only for a start failure
/// on a workflow the PR's diff touches that still starts on the base tip.
pub fn pr_broken_by_infra(kind: u8, edits_workflow: bool, starts_on_base: bool) -> bool {
    kind == STARTUP_FAILURE && edits_workflow && starts_on_base
}

/// Repointing a coordinate carries the pin **verbatim**: a SHA stays that SHA,
/// a tag stays that tag. Repointing is not re-pinning.
pub fn repointed_pin(pin: &str) -> &str {
    pin
}

#[cfg(test)]
mod tests {
    use super::*;
    use squabble_core::chains::{EdgeKind, Pin};
    use squabble_core::gate::{CheckRun, Gate, GateState, MissingCause, RequiredCheck};
    use squabble_core::startup::{
        attribute_zero_job, AllowList, CanonicalResolution, Coordinate, StartupFailureClass,
        ZeroJobAttribution,
    };

    const SHA: &str = "8f2ee50841e216cd8c192eeb68953118190f105c";

    fn gate_of(runs: &[CheckRun]) -> Gate {
        Gate::new(
            runs.iter()
                .enumerate()
                .map(|(i, r)| RequiredCheck::new(format!("c{i}"), *r))
                .collect(),
        )
    }

    /// The model agrees with the real evaluator over every combination of
    /// realised runs for one to three required checks, and over the empty set.
    #[test]
    fn accepted_matches_the_real_gate_evaluator() {
        let variants = [
            CheckRun::Missing,
            CheckRun::Pending,
            CheckRun::Failed,
            CheckRun::Skipped,
            CheckRun::Passed,
        ];
        let mut cases: Vec<Vec<CheckRun>> = vec![Vec::new()];
        for a in variants {
            cases.push(vec![a]);
            for b in variants {
                cases.push(vec![a, b]);
                for c in variants {
                    cases.push(vec![a, b, c]);
                }
            }
        }
        for runs in cases {
            let passed = runs.iter().filter(|r| **r == CheckRun::Passed).count() as u32;
            let skipped = runs.iter().filter(|r| **r == CheckRun::Skipped).count() as u32;
            let total = runs.len() as u32;
            let real = gate_of(&runs).evaluate() == GateState::Green;
            assert_eq!(
                accepted(passed, skipped, total),
                real,
                "model disagrees with Gate::evaluate for {runs:?}"
            );
        }
    }

    /// Large counts must neither panic nor wrap into a falsely accepted gate.
    #[test]
    fn acceptance_handles_count_boundaries() {
        for (passed, skipped, total, expected) in [
            (0, 0, 0, false),
            (u32::MAX, 0, u32::MAX, true),
            (0, u32::MAX, u32::MAX, true),
            (u32::MAX - 1, 1, u32::MAX, true),
            (u32::MAX, 1, u32::MAX, false),
            (u32::MAX, 1, 0, false),
            (u32::MAX, 2, 1, false),
            (2, u32::MAX, 1, false),
            (u32::MAX, u32::MAX, u32::MAX - 1, false),
        ] {
            assert_eq!(
                accepted(passed, skipped, total),
                expected,
                "passed={passed}, skipped={skipped}, total={total}"
            );
        }
    }

    /// The two post-event statements are free in their event: for **both**
    /// values of `diagnosed` and of `admitted`, the answer equals plain
    /// acceptance over the same counts. That is the contracts' postcondition —
    /// neither a diagnosis nor an admission appears in it — checked on the
    /// stable half, which `verify-mirror` runs.
    #[test]
    fn diagnosis_and_admission_are_free_in_their_event() {
        let cases = [
            (1u32, 0u32, 1u32),
            (1, 1, 2),
            (0, 2, 2),
            (2, 0, 3),
            (0, 0, 1),
            (1, 0, 0),
            (u32::MAX, 0, u32::MAX),
            (u32::MAX, 1, u32::MAX),
        ];
        for (passed, skipped, total) in cases {
            let base = accepted(passed, skipped, total);
            for diagnosed in [false, true] {
                assert_eq!(
                    after_diagnosis(passed, skipped, total, diagnosed),
                    base,
                    "a diagnosis changed acceptance: {passed}/{skipped}/{total}, \
                     diagnosed={diagnosed}"
                );
            }
            for admitted in [false, true] {
                assert_eq!(
                    after_admission(passed, skipped, total, admitted),
                    base,
                    "an admission changed acceptance: {passed}/{skipped}/{total}, \
                     admitted={admitted}"
                );
            }
        }
    }

    /// A skip satisfies the ruleset but carries no evidence, and the model says
    /// both things at once — which is exactly the distinction the real gate
    /// exposes through `evidence_free`.
    #[test]
    fn a_skipped_only_gate_is_accepted_yet_evidenceless() {
        let g = gate_of(&[CheckRun::Skipped, CheckRun::Passed]);
        assert_eq!(g.evaluate(), GateState::Green);
        assert!(accepted(1, 1, 2));
        assert!(!has_evidence(1, 2));
        assert_eq!(g.evidence_free().count(), 1);
    }

    /// No diagnosis is a path to green: a waived-by-diagnosis requirement is
    /// still `Missing`, whatever cause is attached to it.
    #[test]
    fn no_diagnosed_cause_makes_a_missing_check_green() {
        let causes = [
            MissingCause::NoSuchJob,
            MissingCause::DeadActionPin,
            MissingCause::ActionsPolicyRefusal,
            MissingCause::MovedUpstreamCoordinate,
            MissingCause::AllowListAdmissionRequired,
            MissingCause::EmptyJobsMap,
            MissingCause::NotTriggeredOnPullRequest,
            MissingCause::Unknown,
        ];
        for cause in causes {
            let g = Gate::new(vec![
                RequiredCheck::new("a", CheckRun::Passed),
                RequiredCheck::new("b", CheckRun::Missing).with_cause(cause),
            ]);
            assert_ne!(
                g.evaluate(),
                GateState::Green,
                "{cause:?} must not be green"
            );
            // ...and the model says the same thing about the same shape.
            assert!(!accepted(1, 0, 2), "{cause:?}");
        }
    }

    /// Admission is refused exactly when `missing_pattern` offers a pattern:
    /// the report never invents an admission gap, and never hides one.
    #[test]
    fn requires_admission_is_the_complement_of_covering() {
        let allow = AllowList {
            patterns: vec!["owner/repo@*".into(), "wide/*".into(), "actions/*".into()],
            github_owned_allowed: true,
            verified_allowed: false,
        };
        for coord in [
            "owner/repo",
            "wide/anything",
            "actions/checkout",
            "github/codeql-action",
            "other/repo",
            "nobody/nothing",
        ] {
            let covered = allow.covers(coord);
            assert_eq!(
                requires_admission(covered, false),
                allow.missing_pattern(coord).is_some(),
                "admission model disagrees for {coord}"
            );
            assert_eq!(admits(covered, false), covered);
        }
    }

    /// The two zero-job classes stay distinct all the way to the gate cause,
    /// and an unattributed run names no cause at all.
    #[test]
    fn the_zero_job_classes_map_to_distinct_causes() {
        let moved = attribute_zero_job(
            "hyperpolymath/hypatia",
            "wf.yml",
            &format!("old/stds/.github/workflows/wf.yml@{SHA}"),
            EdgeKind::ReusableWorkflow,
            &CanonicalResolution::Moved {
                canonical: "new/stds".into(),
            },
            None,
        );
        let admission = attribute_zero_job(
            "hyperpolymath/hypatia",
            "wf.yml",
            &format!("new/stds/.github/workflows/wf.yml@{SHA}"),
            EdgeKind::ReusableWorkflow,
            &CanonicalResolution::Canonical,
            Some(&AllowList {
                patterns: Vec::new(),
                github_owned_allowed: true,
                verified_allowed: false,
            }),
        );
        let unknown = ZeroJobAttribution {
            repo: "hyperpolymath/hypatia".into(),
            workflow: "wf.yml".into(),
            coordinate: "(none attributed)".into(),
            canonical: None,
            required_allow_list_pattern: None,
            class: StartupFailureClass::Unattributed,
            evidence: "unattributed".into(),
            sequencing: Vec::new(),
        };
        assert_eq!(
            moved.missing_cause(),
            Some(MissingCause::MovedUpstreamCoordinate)
        );
        assert_eq!(
            admission.missing_cause(),
            Some(MissingCause::AllowListAdmissionRequired)
        );
        assert_ne!(moved.missing_cause(), admission.missing_cause());
        assert_eq!(unknown.missing_cause(), None);
    }

    /// A repoint keeps the pin — the same characters, not a resolved version of
    /// them — and keeps the subpath it was written with.
    #[test]
    fn a_repoint_carries_the_pin_verbatim() {
        let raw = format!("old/stds/.github/workflows/gov.yml@{SHA}");
        let c = Coordinate::parse(&raw).expect("parse");
        let rewritten = c.rewritten("new/stds");
        assert_eq!(
            rewritten,
            format!("new/stds/.github/workflows/gov.yml@{SHA}")
        );
        assert_eq!(
            Pin::parse(repointed_pin(c.pin.as_str())),
            Pin::Sha(SHA.to_string())
        );
        // A tag pin is carried just as literally.
        let tag = Coordinate::parse("old/stds/.github/workflows/gov.yml@v2").unwrap();
        assert_eq!(
            tag.rewritten("new/stds"),
            "new/stds/.github/workflows/gov.yml@v2"
        );
    }
}

/// Mirror tests for the PR-verdict model: every combination of the per-check
/// facts is built into a real evidence record and run through
/// `squabble_core::verdict::derive`; the model must agree. This is what makes
/// the contracts in `crate::contracts` a statement about the real function and
/// not about a toy.
#[cfg(test)]
mod verdict_mirror {
    use super::*;
    use serde_json::{json, Value};
    use squabble_core::verdict::{derive, Derived, Evidence, Verdict};
    use std::path::PathBuf;

    fn fixture(name: &str) -> Value {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/upstream/proven-cicd-w49/pr-verdict/fixtures")
            .join(format!("{name}.json"));
        serde_json::from_str::<Value>(&std::fs::read_to_string(p).unwrap()).unwrap()["evidence"]
            .clone()
    }

    fn pass() -> Value {
        json!({"state":"Pass","source":"check_run","conclusions":["success"]})
    }

    fn fail(tests: &[&str]) -> Value {
        json!({"state":"Fail","source":"check_run","check_run_id":1,
               "signature":{"failed_count":tests.len(),"strength":"strong","steps":["cargo test"],"messages":[],"tests":tests}})
    }

    /// Does the real function put `test` in PR-BROKEN's `introduced` list?
    fn real_blames(ev: &Value) -> bool {
        let ev: Evidence = serde_json::from_value(ev.clone()).unwrap();
        match derive(&ev) {
            Derived::Settled(Verdict::PrBroken { introduced, .. }) => {
                introduced.iter().any(|c| c == "test")
            }
            _ => false,
        }
    }

    /// head in {pass, fail[t1]}; tip in {pass, fail[t1] (inherits), fail[t2]
    /// (does not), no observation}; merge base in {pass, fail[t1] (same),
    /// fail[t2] (other)}. Every combination, against the model.
    #[test]
    fn introduced_and_cured_match_the_real_derivation() {
        let heads = [None, Some(vec!["t1"])];
        let tips: [Option<Vec<&str>>; 4] = [None, Some(vec![]), Some(vec!["t1"]), Some(vec!["t2"])];
        // tip: None = no observation, Some([]) = Pass, Some(ids) = Fail(ids)
        let mbs: [Option<Vec<&str>>; 3] = [Some(vec![]), Some(vec!["t1"]), Some(vec!["t2"])];
        let mut n = 0;
        for head in &heads {
            for tip in &tips {
                for mb in &mbs {
                    let mut ev = fixture("pr-broken-new-failure");
                    let obs = |ids: &Option<Vec<&str>>| match ids {
                        None => json!({"state":"Absent"}),
                        Some(v) if v.is_empty() => pass(),
                        Some(v) => fail(v),
                    };
                    ev["obs"]["head"]["test"] = match head {
                        None => pass(),
                        Some(v) => fail(v),
                    };
                    ev["obs"]["base_tip"]["test"] = obs(tip);
                    ev["obs"]["merge_base"]["test"] = obs(&mb.clone());
                    ev["obs"]["base_nearest"]["test"] = match tip {
                        None => Value::Null,
                        Some(_) => json!({"sha": "b".repeat(40), "obs": obs(tip)}),
                    };

                    let head_fail = head.is_some();
                    let tip_pass = matches!(tip, Some(v) if v.is_empty());
                    let tip_fail = matches!(tip, Some(v) if !v.is_empty());
                    let inherits = matches!(tip, Some(v) if v == &vec!["t1"]);
                    let mb_inherits = matches!(mb, Some(v) if v == &vec!["t1"]);
                    let cured_m = cured(head_fail, mb_inherits, tip_pass);
                    let model = introduced(head_fail, cured_m, tip_pass, tip_fail, inherits);
                    assert_eq!(
                        model,
                        real_blames(&ev),
                        "model vs derive: head={head:?} tip={tip:?} mb={mb:?}"
                    );
                    if head_fail && (cured_m || (tip_fail && inherits)) {
                        assert!(!no_blame_for_the_base(
                            head_fail, cured_m, tip_pass, tip_fail, inherits
                        ));
                        assert!(
                            !real_blames(&ev),
                            "property 3 violated by the real derivation: {tip:?} {mb:?}"
                        );
                    }
                    n += 1;
                }
            }
        }
        assert_eq!(n, 24);
    }

    /// Property 5: for each infra kind, whether the PR edits the producing
    /// workflow and whether that workflow starts on the base tip.
    #[test]
    fn infra_blame_matches_the_real_derivation() {
        let kinds = [
            "StartupFailure",
            "Billing",
            "RunnerUnavailable",
            "RateLimited",
            "Timeout",
        ];
        for (code, kind) in kinds.iter().enumerate() {
            for edits in [false, true] {
                for starts in [false, true] {
                    let mut ev = fixture("pr-broken-workflow-cannot-start");
                    ev["obs"]["head"]["test"] = json!({"state":"Infra","infra_kind":kind});
                    if !edits {
                        ev["pull"]["files"] =
                            json!([{"filename":"src/lib.rs","status":"modified"}]);
                    }
                    ev["workflow_runs"]["base_tip"][0]["startup_failure"] = json!(!starts);
                    let model = pr_broken_by_infra(code as u8, edits, starts);
                    assert_eq!(
                        model,
                        real_blames(&ev),
                        "kind={kind} edits={edits} starts={starts}"
                    );
                    if code as u8 != STARTUP_FAILURE {
                        assert!(!real_blames(&ev), "{kind} must never be PR-BROKEN");
                    }
                }
            }
        }
        let _ = (BILLING, RUNNER_UNAVAILABLE, RATE_LIMITED, TIMEOUT);
    }

    /// Property 4 (replayable): the derivation is a function of the record
    /// alone. Two reads of the same bytes give the same verdict, byte for byte.
    #[test]
    fn replaying_a_serialised_record_gives_the_same_verdict() {
        for name in [
            "ci-broken-inherited",
            "pr-broken-new-failure",
            "ready-clean",
            "unsettled-pending-within-deadline",
        ] {
            let ev = fixture(name);
            let a: Evidence = serde_json::from_str(&ev.to_string()).unwrap();
            let b: Evidence = serde_json::from_str(&ev.to_string()).unwrap();
            assert_eq!(
                serde_json::to_string(&derive(&a)).unwrap(),
                serde_json::to_string(&derive(&b)).unwrap(),
                "{name}"
            );
        }
    }
}
