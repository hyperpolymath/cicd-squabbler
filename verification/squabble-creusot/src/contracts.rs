// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! The same invariants as [`crate::model`], stated to Creusot.
//!
//! Compiled only under `--features creusot` (and only by `cargo creusot`), so
//! the stable build never needs the nightly-only proof library. Each contract
//! mirrors one function in [`crate::model`] — keep the pair in step; the model
//! carries the tests that fail when the real implementation drifts.
//!
//! **Status: source-bound hosted proof recorded.** Proof job 126852164109
//! discharged this verification crate at merge revision
//! f9499a8de0b8c525459a669e2cdbcacf83a49b85. That historical receipt qualifies
//! that checkout only; later revisions require their own proof evidence.
//! See docs/CREUSOT.adoc for the recorded source, gate and scope:
//! <https://github.com/hyperpolymath/cicd-squabbler/actions/runs/41909189438/job/126852164109>.

use creusot_std::prelude::*;

/// `Green` ⇔ the required set is non-empty and every requirement is satisfied.
///
/// `total > 0` is stated as a precondition as well, so the proof does not have
/// to reason about the vacuous case: a gate with no requirements is
/// unprotected, and `Gate::evaluate` deliberately reports it `Blocked`.
/// Counts are widened before addition so every pair of `u32` inputs is safe.
#[requires(total > 0u32)]
#[ensures(result == (passed as u64 + skipped as u64 == total as u64))]
pub fn accepted(passed: u32, skipped: u32, total: u32) -> bool {
    passed as u64 + skipped as u64 == total as u64
}

/// A real green needs every requirement to have *passed*, not merely been
/// waived: a gate satisfied only by skips is evidence-free.
#[requires(total > 0u32)]
#[ensures(result == (passed == total))]
pub fn has_evidence(passed: u32, total: u32) -> bool {
    passed == total
}

/// A diagnosis neither creates nor removes acceptance: the decision depends
/// only on the realised runs, never on what the squabbler says about them.
///
/// `diagnosed` is deliberately free: the postcondition does not mention it.
#[requires(total > 0u32)]
#[ensures(result == (passed as u64 + skipped as u64 == total as u64))]
pub fn after_diagnosis(passed: u32, skipped: u32, total: u32, diagnosed: bool) -> bool {
    let _ = diagnosed;
    passed as u64 + skipped as u64 == total as u64
}

/// Admission of a coordinate: a covering pattern, or a GitHub-owned coordinate
/// under a posture that allows GitHub-owned actions.
#[ensures(result == (covered || github_owned))]
pub fn admits(covered: bool, github_owned: bool) -> bool {
    covered || github_owned
}

/// Admission is required exactly when admission is refused — no third answer,
/// and never a `true` invented for an unknown.
#[ensures(result == !(covered || github_owned))]
pub fn requires_admission(covered: bool, github_owned: bool) -> bool {
    !(covered || github_owned)
}

/// Admission only lets a check *start*: it changes nothing about acceptance, so
/// the green still has to come from the check genuinely running and passing.
#[requires(total > 0u32)]
#[ensures(result == (passed as u64 + skipped as u64 == total as u64))]
pub fn after_admission(passed: u32, skipped: u32, total: u32, admitted: bool) -> bool {
    let _ = admitted;
    passed as u64 + skipped as u64 == total as u64
}

// ---- PR verdict (S4; design 3.6 properties 3 and 5) ---------------------------
//
// These state to the prover the per-check facts the derivation in
// `squabble_core::verdict` conditions on. They are a *model* of that function
// (see `crate::model`), not a proof of it: the mirror tests in `model.rs` are
// what tie the model to the real code, and docs/CREUSOT.adoc records what has
// and has not been discharged.

/// Property 3 (no blame for the base), per check: a failure the base already
/// carries -- inherited at the base tip, or cured on it -- is never *introduced*
/// by the PR.
#[requires(!(tip_pass && tip_fail))]
#[requires(head_fail && (cured || (tip_fail && inherits)))]
#[ensures(!result)]
pub fn no_blame_for_the_base(
    head_fail: bool,
    cured: bool,
    tip_pass: bool,
    tip_fail: bool,
    inherits: bool,
) -> bool {
    head_fail && !cured && (tip_pass || (tip_fail && !inherits))
}

/// The same statement from the other side: a check is introduced exactly when
/// it fails on the head, is not cured, and the base tip either passes or fails
/// with a signature the head does not inherit.
#[ensures(result == (head_fail && !cured && (tip_pass || (tip_fail && !inherits))))]
pub fn introduced(
    head_fail: bool,
    cured: bool,
    tip_pass: bool,
    tip_fail: bool,
    inherits: bool,
) -> bool {
    head_fail && !cured && (tip_pass || (tip_fail && !inherits))
}

/// Property 5 (infra is never PR-BROKEN, except the ruled start failure): the
/// result can only be true for a start failure the PR's own workflow edit caused.
#[requires(kind <= 4u8)]
#[ensures(result ==> kind == 0u8)]
#[ensures(result ==> edits_workflow && starts_on_base)]
#[ensures(result == (kind == 0u8 && edits_workflow && starts_on_base))]
pub fn pr_broken_by_infra(kind: u8, edits_workflow: bool, starts_on_base: bool) -> bool {
    kind == 0u8 && edits_workflow && starts_on_base
}

/// Billing, runner, rate-limit and timeout failures are never the author's,
/// whatever the diff touches.
#[requires(1u8 <= kind && kind <= 4u8)]
#[ensures(!result)]
pub fn other_infra_is_never_pr_broken(
    kind: u8,
    edits_workflow: bool,
    starts_on_base: bool,
) -> bool {
    kind == 0u8 && edits_workflow && starts_on_base
}
