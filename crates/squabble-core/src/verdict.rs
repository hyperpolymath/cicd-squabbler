// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! The PR gate verdict as a type: one pure, total function from a recorded
//! evidence record to exactly one verdict (CI programme W49, design section 3).
//!
//! Spec: `docs/upstream/proven-cicd-w49/CI-PROGRAMME-2026-W49.adoc` §3.1–3.6
//! (vendored read-only; source of truth is `proven-cicd-and-workflows`). The
//! evidence shape is `proven/pr-evidence/v1`. Golden fixtures live beside it
//! and are run by `crates/squabble-core/tests/verdict_conformance.rs`.
//!
//! # Properties (design 3.6)
//!
//! The function is pure: it reads no clock (only the record's own
//! `evidence_at`), no network and no environment, so the same record always
//! gives the same verdict and an archived record replays to the stored verdict.
//! [`derive`] is infallible once a record has been checked by [`validate`];
//! [`try_derive`] does both and **fails loudly** (never a silent verdict) on a
//! record it cannot trust.
//!
//! # Decisions where the design is silent (all provisional; see §6.6)
//!
//! * **Inheritance** (`s ~ s'`): both signatures *complete* and the head's failing-test
//!   identities a subset of the base's. Complete = `strength == strong` and
//!   `failed_count == n > 0` with exactly `n` distinct identities; this module
//!   checks the count itself (hub ruling 2026-11-30), and a missing count is
//!   incomplete (fail closed).
//! * **Base observation `obs(T,c)`**: the base-tip entry if it is completed
//!   (`Pass`/`Fail`), else the nearest completed observation on the first-parent
//!   chain; `None` (no completed observation) means `NeverOnBase`.
//! * **CI-BROKEN** `{cause, checks}`: `cause` is the first matching clause in
//!   step-4 order over all checks; `checks` lists every check matching *any*
//!   step-4 clause, in required-set order (hub ruling S2-3).
//! * **Empty required set** is an error, not READY (no pass on absence).
//! * A `Pending` whose `since + timeout_minutes <= evidence_at` is treated as
//!   `Infra Timeout` even if the extractor did not already record it.
//! * `pull.owner_acts` is an optional input (hub ruling S2-1), absent = none.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The evidence schema this module consumes.
pub const EVIDENCE_SCHEMA: &str = "proven/pr-evidence/v1";
/// Label whose presence means the owner already approved a gate-file change.
pub const GATE_APPROVED_LABEL: &str = "gate-change-approved";

// ---------------------------------------------------------------- evidence --

#[derive(Debug, Clone, Deserialize)]
pub struct Evidence {
    pub schema: String,
    pub repo: String,
    pub pr: u64,
    pub evidence_at: String,
    #[serde(default)]
    pub proven_cicd_sha: Option<String>,
    pub timeout_minutes: u64,
    pub head: Head,
    pub base: Base,
    pub pull: Pull,
    pub superseded_inputs: SupersededInputs,
    pub required: Vec<Required>,
    pub obs: ObsSet,
    pub workflow_runs: WorkflowRuns,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Head {
    pub sha: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Base {
    pub exists: bool,
    pub is_default: bool,
    pub declared_release_branch: bool,
    #[serde(default)]
    pub tip: Option<String>,
    #[serde(default)]
    pub merge_base: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pull {
    pub draft: bool,
    pub labels: Vec<String>,
    pub mergeable: Option<bool>,
    pub mergeable_state: String,
    pub changes_requested: bool,
    pub approvals: u64,
    pub required_approvals: u64,
    pub requires_thread_resolution: bool,
    pub review_threads: Option<ReviewThreads>,
    pub files: Vec<File>,
    pub touches_gate_files: Vec<String>,
    /// Named owner acts the steward recorded (a question in its latest note, a
    /// ruleset/secret/tag/settings change named in the PR). Hub ruling S2-1.
    #[serde(default)]
    pub owner_acts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewThreads {
    pub unresolved: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct File {
    pub filename: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SupersededInputs {
    pub head_is_ancestor_of_tip: Option<bool>,
    pub tree_equals_base: Option<bool>,
    pub newer_duplicate_prs: Vec<u64>,
    pub newer_same_head_sha_prs: Vec<u64>,
    pub newer_bump_prs: Vec<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Required {
    pub context: String,
    #[serde(default)]
    pub profile_workflow: Option<String>,
    #[serde(default)]
    pub producer: Option<Producer>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Producer {
    pub exists: bool,
    pub conditional: bool,
    #[serde(default)]
    pub workflow: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ObsSet {
    pub head: BTreeMap<String, Obs>,
    #[serde(default)]
    pub base_tip: Option<BTreeMap<String, Obs>>,
    #[serde(default)]
    pub merge_base: Option<BTreeMap<String, Obs>>,
    #[serde(default)]
    pub base_nearest: BTreeMap<String, Option<Nearest>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Nearest {
    pub obs: Obs,
}

/// One observation of one required context at one commit.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "state")]
pub enum Obs {
    Absent {},
    Pass {},
    NotRun {},
    Pending {
        #[serde(default)]
        since: Option<String>,
    },
    Fail {
        signature: Signature,
    },
    Infra {
        infra_kind: InfraKind,
        #[serde(default)]
        since: Option<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Signature {
    /// Failing tests the run reports, if it reports a count at all. `None`
    /// (and any record that predates the field) is incomplete: fail closed.
    #[serde(default)]
    pub failed_count: Option<u64>,
    pub strength: Strength,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub tests: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    Strong,
    Weak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InfraKind {
    StartupFailure,
    Billing,
    RunnerUnavailable,
    RateLimited,
    Timeout,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowRuns {
    pub head: Vec<Run>,
    pub base_tip: Vec<Run>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Run {
    pub path: String,
    pub startup_failure: bool,
}

// ----------------------------------------------------------------- verdict --

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewBlocker {
    ChangesRequested,
    UnresolvedThreads,
    ThreadsUnknown,
    ApprovalsMissing,
    BlockedUnexplained,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BrokenCause {
    Inherited,
    CuredOnBase,
    Phantom,
    NeverOnBase,
    TriggerGap,
    HeadNotRun,
    Infra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SupersededReason {
    HeadAlreadyLanded,
    EmptyDiff,
    NewerDuplicate,
    BaseBranchGone,
    BaseNotDefaultOrRelease,
    BumpSuperseded,
}

/// The seven settled verdicts (design 3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict")]
pub enum Verdict {
    #[serde(rename = "READY")]
    Ready,
    #[serde(rename = "NEEDS-REVIEW")]
    NeedsReview { blockers: Vec<ReviewBlocker> },
    #[serde(rename = "PR-BROKEN")]
    PrBroken {
        introduced: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<&'static str>,
    },
    #[serde(rename = "CI-BROKEN")]
    CiBroken {
        cause: BrokenCause,
        #[serde(skip_serializing_if = "Option::is_none")]
        infra: Option<InfraKind>,
        checks: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<&'static str>,
    },
    #[serde(rename = "CONFLICT")]
    Conflict { reason: &'static str },
    #[serde(rename = "WAITING-ON-OWNER")]
    WaitingOnOwner { act: Vec<String> },
    #[serde(rename = "SUPERSEDED/CONFUSED")]
    Superseded {
        why: SupersededReason,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        by: Vec<u64>,
    },
}

/// Required checks still running within their timeout: not a verdict, not an
/// "unknown" — it names what it waits for and a deadline (design 3.4, ruled A).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unsettled {
    #[serde(rename = "verdict")]
    pub kind: &'static str,
    pub waiting_on: Vec<String>,
    pub deadline: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Derived {
    Settled(Verdict),
    Unsettled(Unsettled),
}

/// Why a record was refused (the function never guesses a verdict for it).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VerdictError {
    #[error("evidence schema is {0:?}, expected {EVIDENCE_SCHEMA:?}")]
    Schema(String),
    #[error("required set is empty: READY would be a pass on absence")]
    EmptyRequiredSet,
    #[error("unparseable timestamp {0:?}")]
    Timestamp(String),
}

// ------------------------------------------------------------------- time ---

/// Seconds since the Unix epoch for `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
fn parse_ts(s: &str) -> Result<i64, VerdictError> {
    let bad = || VerdictError::Timestamp(s.to_string());
    let b = s.as_bytes();
    if b.len() < 20 || !s.ends_with('Z') || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return Err(bad());
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (
        n(0..4).ok_or_else(bad)?,
        n(5..7).ok_or_else(bad)?,
        n(8..10).ok_or_else(bad)?,
    );
    let (h, mi, se) = (
        n(11..13).ok_or_else(bad)?,
        n(14..16).ok_or_else(bad)?,
        n(17..19).ok_or_else(bad)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return Err(bad());
    }
    // Howard Hinnant's days_from_civil.
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Ok(days * 86_400 + h * 3_600 + mi * 60 + se)
}

fn fmt_ts(t: i64) -> String {
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

// ------------------------------------------------------------- derivation ---

/// Test seam: a deliberately wrong derivation, so the corpus can be shown to
/// catch each step being broken ("mutation of any step fails >= 1 fixture").
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutant {
    /// Disable derivation step N (1..=8).
    SkipStep(u8),
    /// A weak signature may establish inheritance.
    InheritIgnoresStrength,
    /// Completeness trusts the extractor's `strong` flag and ignores
    /// `failed_count == identities` (the pre-failed_count rule).
    InheritIgnoresCount,
    /// Inheritance without the head-identities-subset-of-base check.
    InheritIgnoresSubset,
    /// `CuredOnBase` never detected.
    CuredDisabled,
    /// `Absent`/`NotRun` on the head count as a pass.
    AbsentIsPass,
    /// A pending check never expires into `Infra Timeout`.
    NoPendingExpiry,
    /// A start failure is always the author's (PR-BROKEN).
    InfraBlamesPr,
    /// Step 4 (CI-BROKEN) evaluated before step 3 (PR-BROKEN).
    SwapSteps3And4,
    /// Pending (step 5) evaluated before CI-BROKEN (step 4).
    SwapSteps4And5,
}

struct Ctx<'a> {
    ev: &'a Evidence,
    m: Option<Mutant>,
    now: i64,
    contexts: Vec<&'a str>,
}

/// Check the record is one this module will give a verdict for.
pub fn validate(ev: &Evidence) -> Result<(), VerdictError> {
    if ev.schema != EVIDENCE_SCHEMA {
        return Err(VerdictError::Schema(ev.schema.clone()));
    }
    if ev.required.is_empty() {
        return Err(VerdictError::EmptyRequiredSet);
    }
    parse_ts(&ev.evidence_at)?;
    for o in ev.obs.head.values() {
        if let Obs::Pending { since: Some(s) } | Obs::Infra { since: Some(s), .. } = o {
            parse_ts(s)?;
        }
    }
    Ok(())
}

/// Validate, then derive. The only entry point that can refuse a record.
pub fn try_derive(ev: &Evidence) -> Result<Derived, VerdictError> {
    validate(ev)?;
    Ok(derive(ev))
}

/// Derive the verdict. Total on a validated record: every record gets exactly
/// one verdict, or `Unsettled` before its deadline.
///
/// # Panics
/// Never on a record accepted by [`validate`]; call [`try_derive`] otherwise.
pub fn derive(ev: &Evidence) -> Derived {
    derive_with(ev, None)
}

#[doc(hidden)]
pub fn derive_with(ev: &Evidence, m: Option<Mutant>) -> Derived {
    let now = parse_ts(&ev.evidence_at).unwrap_or(0);
    let mut seen = BTreeSet::new();
    let contexts = ev
        .required
        .iter()
        .map(|r| r.context.as_str())
        .filter(|c| seen.insert(*c))
        .collect();
    let cx = Ctx {
        ev,
        m,
        now,
        contexts,
    };
    let skip = |n: u8| m == Some(Mutant::SkipStep(n));

    if !skip(1) {
        if let Some(v) = cx.step1_superseded() {
            return Derived::Settled(v);
        }
    }
    if !skip(2) {
        if let Some(v) = cx.step2_conflict() {
            return Derived::Settled(v);
        }
    }
    let step3 = |cx: &Ctx| if skip(3) { None } else { cx.step3_pr_broken() };
    let step4 = |cx: &Ctx| if skip(4) { None } else { cx.step4_ci_broken() };
    let step5 = |cx: &Ctx| if skip(5) { None } else { cx.step5_unsettled() };
    let early = match m {
        Some(Mutant::SwapSteps3And4) => step4(&cx).or_else(|| step3(&cx)).map(Derived::Settled),
        Some(Mutant::SwapSteps4And5) => step3(&cx)
            .map(Derived::Settled)
            .or_else(|| step5(&cx))
            .or_else(|| step4(&cx).map(Derived::Settled)),
        _ => step3(&cx)
            .or_else(|| step4(&cx))
            .map(Derived::Settled)
            .or_else(|| step5(&cx)),
    };
    if let Some(d) = early {
        return d;
    }
    if !skip(6) {
        if let Some(v) = cx.step6_head_not_run() {
            return Derived::Settled(v);
        }
    }
    if !skip(7) {
        if let Some(v) = cx.step7_waiting_on_owner() {
            return Derived::Settled(v);
        }
    }
    if !skip(8) {
        if let Some(v) = cx.step8_needs_review() {
            return Derived::Settled(v);
        }
    }
    Derived::Settled(Verdict::Ready)
}

/// `s ~ s'`: every failure on `head` is also on `base` and both name all of
/// their failures (design 3.2).
fn inherits(m: Option<Mutant>, head: &Signature, base: &Signature) -> bool {
    // Complete = every failure is named: the run reports a count n > 0 and
    // exactly n distinct failing-test identities (design 3.2, 7208a2e).
    let counted = |s: &Signature| {
        let ids: BTreeSet<&String> = s.tests.iter().collect();
        s.failed_count
            .is_some_and(|n| n > 0 && n == ids.len() as u64)
    };
    let complete = |s: &Signature| match m {
        Some(Mutant::InheritIgnoresStrength) => !s.tests.is_empty() && counted(s),
        Some(Mutant::InheritIgnoresCount) => s.strength == Strength::Strong && !s.tests.is_empty(),
        _ => s.strength == Strength::Strong && counted(s),
    };
    if !(complete(head) && complete(base)) {
        return false;
    }
    if m == Some(Mutant::InheritIgnoresSubset) {
        return true;
    }
    let base_set: BTreeSet<&String> = base.tests.iter().collect();
    head.tests.iter().all(|t| base_set.contains(t))
}

fn completed(o: &Obs) -> bool {
    matches!(o, Obs::Pass {} | Obs::Fail { .. })
}

impl<'a> Ctx<'a> {
    /// `obs(H, c)`; an absent entry is `Absent`, and an expired `Pending`
    /// becomes `Infra Timeout`.
    fn head(&self, c: &str) -> Obs {
        let o = self.ev.obs.head.get(c).cloned().unwrap_or(Obs::Absent {});
        if let Obs::Pending { since } = &o {
            if self.m != Some(Mutant::NoPendingExpiry) {
                let start = since
                    .as_deref()
                    .and_then(|s| parse_ts(s).ok())
                    .unwrap_or(self.now);
                if start + self.timeout() <= self.now {
                    return Obs::Infra {
                        infra_kind: InfraKind::Timeout,
                        since: since.clone(),
                    };
                }
            }
        }
        o
    }

    fn timeout(&self) -> i64 {
        i64::try_from(self.ev.timeout_minutes).unwrap_or(i64::MAX / 120) * 60
    }

    /// `obs(T, c)`: completed observation at the base tip, else nearest.
    fn tip(&self, c: &str) -> Option<&Obs> {
        if let Some(o) = self
            .ev
            .obs
            .base_tip
            .as_ref()
            .and_then(|t| t.get(c))
            .filter(|o| completed(o))
        {
            return Some(o);
        }
        self.ev
            .obs
            .base_nearest
            .get(c)
            .and_then(|n| n.as_ref())
            .map(|n| &n.obs)
            .filter(|o| completed(o))
    }

    /// `obs(M, c)`.
    fn merge_base(&self, c: &str) -> Option<&Obs> {
        self.ev.obs.merge_base.as_ref().and_then(|t| t.get(c))
    }

    fn head_passes(&self, o: &Obs) -> bool {
        match o {
            Obs::Pass {} => true,
            Obs::Absent {} | Obs::NotRun {} => self.m == Some(Mutant::AbsentIsPass),
            _ => false,
        }
    }

    fn cured(&self, c: &str) -> bool {
        if self.m == Some(Mutant::CuredDisabled) {
            return false;
        }
        match (self.head(c), self.merge_base(c), self.tip(c)) {
            (Obs::Fail { signature: h }, Some(Obs::Fail { signature: mb }), Some(Obs::Pass {})) => {
                inherits(self.m, &h, mb)
            }
            _ => false,
        }
    }

    fn inherited(&self, c: &str) -> bool {
        match (self.head(c), self.tip(c)) {
            (Obs::Fail { signature: h }, Some(Obs::Fail { signature: t })) => {
                inherits(self.m, &h, t)
            }
            _ => false,
        }
    }

    fn introduced(&self, c: &str) -> bool {
        match (self.head(c), self.tip(c)) {
            (Obs::Fail { .. }, Some(Obs::Pass {})) => !self.cured(c),
            (Obs::Fail { .. }, Some(Obs::Fail { .. })) => !self.inherited(c) && !self.cured(c),
            _ => false,
        }
    }

    /// Workflow file that produces `c`, if known.
    fn producer_workflow(&self, c: &str) -> Option<&str> {
        let r = self.ev.required.iter().find(|r| r.context == c)?;
        r.producer
            .as_ref()
            .and_then(|p| p.workflow.as_deref())
            .or(r.profile_workflow.as_deref())
    }

    /// Ruling on 3.5: the PR's diff touches the workflow that start-failed on
    /// the head, and that same workflow starts on the base tip.
    fn cannot_start(&self, c: &str) -> bool {
        if self.m == Some(Mutant::InfraBlamesPr) {
            return matches!(
                self.head(c),
                Obs::Infra {
                    infra_kind: InfraKind::StartupFailure,
                    ..
                }
            );
        }
        let Obs::Infra {
            infra_kind: InfraKind::StartupFailure,
            ..
        } = self.head(c)
        else {
            return false;
        };
        let Some(wf) = self.producer_workflow(c) else {
            return false;
        };
        self.ev.pull.files.iter().any(|f| f.filename == wf)
            && self
                .ev
                .workflow_runs
                .base_tip
                .iter()
                .any(|r| r.path == wf && !r.startup_failure)
    }

    // 1 ------------------------------------------------------------------
    fn step1_superseded(&self) -> Option<Verdict> {
        let (ev, s) = (self.ev, &self.ev.superseded_inputs);
        let why = if s.head_is_ancestor_of_tip == Some(true) {
            SupersededReason::HeadAlreadyLanded
        } else if s.tree_equals_base == Some(true) {
            SupersededReason::EmptyDiff
        } else if !s.newer_duplicate_prs.is_empty() || !s.newer_same_head_sha_prs.is_empty() {
            SupersededReason::NewerDuplicate
        } else if !ev.base.exists {
            SupersededReason::BaseBranchGone
        } else if !ev.base.is_default && !ev.base.declared_release_branch {
            SupersededReason::BaseNotDefaultOrRelease
        } else if !s.newer_bump_prs.is_empty() {
            SupersededReason::BumpSuperseded
        } else {
            return None;
        };
        let mut by: Vec<u64> = match why {
            SupersededReason::NewerDuplicate => s
                .newer_duplicate_prs
                .iter()
                .chain(&s.newer_same_head_sha_prs)
                .copied()
                .collect(),
            SupersededReason::BumpSuperseded => s.newer_bump_prs.clone(),
            _ => Vec::new(),
        };
        by.sort_unstable();
        by.dedup();
        Some(Verdict::Superseded { why, by })
    }

    // 2 ------------------------------------------------------------------
    fn step2_conflict(&self) -> Option<Verdict> {
        let p = &self.ev.pull;
        let dirty = p.mergeable_state == "dirty";
        let reason = if dirty {
            "dirty"
        } else if p.mergeable == Some(false) {
            "mergeable-false"
        } else if p.mergeable.is_none() {
            "mergeability-not-computed"
        } else {
            return None;
        };
        Some(Verdict::Conflict { reason })
    }

    // 3 ------------------------------------------------------------------
    fn step3_pr_broken(&self) -> Option<Verdict> {
        let mut introduced = Vec::new();
        let mut cannot_start = false;
        let mut note = None;
        for &c in &self.contexts {
            if self.introduced(c) {
                introduced.push(c.to_string());
                if let (Obs::Fail { signature: h }, Some(Obs::Fail { signature: t })) =
                    (self.head(c), self.tip(c))
                {
                    let weak = h.strength == Strength::Weak && t.strength == Strength::Weak;
                    if weak && h.steps.iter().any(|s| t.steps.contains(s)) {
                        note = Some("same step also red on base; weak signature");
                    }
                }
            } else if self.cannot_start(c) {
                introduced.push(c.to_string());
                cannot_start = true;
            }
        }
        if introduced.is_empty() {
            return None;
        }
        Some(Verdict::PrBroken {
            introduced,
            reason: cannot_start.then_some("workflow-cannot-start"),
            note,
        })
    }

    // 4 ------------------------------------------------------------------
    fn step4_ci_broken(&self) -> Option<Verdict> {
        // Clause order is the design's: Inherited, CuredOnBase, Phantom,
        // NeverOnBase, TriggerGap, Infra. Rank = position of the clause.
        let mut hits: Vec<(&str, u8, Option<InfraKind>)> = Vec::new();
        for &c in &self.contexts {
            let h = self.head(c);
            let req = self.ev.required.iter().find(|r| r.context == c);
            let producer = req.and_then(|r| r.producer.as_ref());
            let rank_infra = if let Obs::Infra { infra_kind, .. } = h {
                (!self.cannot_start(c)).then_some(infra_kind)
            } else {
                None
            };
            let rank = if self.inherited(c) {
                Some((0, None))
            } else if self.cured(c) {
                Some((1, None))
            } else if producer.is_some_and(|p| !p.exists) {
                Some((2, None))
            } else if matches!(h, Obs::Fail { .. }) && self.tip(c).is_none() {
                Some((3, None))
            } else if matches!(h, Obs::NotRun {} | Obs::Absent {})
                && matches!(self.tip(c), Some(Obs::Pass {}))
                && producer.is_some_and(|p| p.conditional)
            {
                Some((4, None))
            } else {
                rank_infra.map(|k| (5, Some(k)))
            };
            if let Some((r, k)) = rank {
                hits.push((c, r, k));
            }
        }
        let &(_, rank, infra) = hits.iter().min_by_key(|(_, r, _)| *r)?;
        let cause = [
            BrokenCause::Inherited,
            BrokenCause::CuredOnBase,
            BrokenCause::Phantom,
            BrokenCause::NeverOnBase,
            BrokenCause::TriggerGap,
            BrokenCause::Infra,
        ][usize::from(rank)];
        // A NeverOnBase head is a Fail with no base observation; a phantom or
        // trigger-gap head is not.
        Some(Verdict::CiBroken {
            cause,
            infra: infra.filter(|_| cause == BrokenCause::Infra),
            checks: hits.iter().map(|(c, _, _)| (*c).to_string()).collect(),
            action: (cause == BrokenCause::CuredOnBase).then_some("update-branch"),
        })
    }

    // 5 ------------------------------------------------------------------
    fn step5_unsettled(&self) -> Option<Derived> {
        let mut waiting = Vec::new();
        let mut oldest: Option<i64> = None;
        for &c in &self.contexts {
            if let Obs::Pending { since } = self.head(c) {
                waiting.push(c.to_string());
                let start = since
                    .as_deref()
                    .and_then(|s| parse_ts(s).ok())
                    .unwrap_or(self.now);
                oldest = Some(oldest.map_or(start, |o| o.min(start)));
            }
        }
        let start = oldest?;
        Some(Derived::Unsettled(Unsettled {
            kind: "Unsettled",
            waiting_on: waiting,
            deadline: fmt_ts(start + self.timeout()),
        }))
    }

    // 6 ------------------------------------------------------------------
    fn step6_head_not_run(&self) -> Option<Verdict> {
        let checks: Vec<String> = self
            .contexts
            .iter()
            .filter(|c| !self.head_passes(&self.head(c)))
            .map(|c| (*c).to_string())
            .collect();
        if checks.is_empty() {
            return None;
        }
        Some(Verdict::CiBroken {
            cause: BrokenCause::HeadNotRun,
            infra: None,
            checks,
            action: None,
        })
    }

    // 7 ------------------------------------------------------------------
    fn step7_waiting_on_owner(&self) -> Option<Verdict> {
        let p = &self.ev.pull;
        let mut act: Vec<String> = Vec::new();
        if p.draft {
            act.push("mark-ready-for-review".into());
        }
        if !p.touches_gate_files.is_empty() && !p.labels.iter().any(|l| l == GATE_APPROVED_LABEL) {
            act.push("apply-gate-change-approved".into());
        }
        for a in &p.owner_acts {
            if !act.contains(a) {
                act.push(a.clone());
            }
        }
        (!act.is_empty()).then_some(Verdict::WaitingOnOwner { act })
    }

    // 8 ------------------------------------------------------------------
    fn step8_needs_review(&self) -> Option<Verdict> {
        let p = &self.ev.pull;
        let mut blockers = Vec::new();
        if p.changes_requested {
            blockers.push(ReviewBlocker::ChangesRequested);
        }
        if p.requires_thread_resolution {
            match &p.review_threads {
                None => blockers.push(ReviewBlocker::ThreadsUnknown),
                Some(t) if t.unresolved > 0 => blockers.push(ReviewBlocker::UnresolvedThreads),
                Some(t) if t.truncated => blockers.push(ReviewBlocker::ThreadsUnknown),
                Some(_) => {}
            }
        }
        if p.approvals < p.required_approvals {
            blockers.push(ReviewBlocker::ApprovalsMissing);
        }
        if blockers.is_empty() && p.mergeable_state == "blocked" {
            blockers.push(ReviewBlocker::BlockedUnexplained);
        }
        (!blockers.is_empty()).then_some(Verdict::NeedsReview { blockers })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_round_trip_and_add() {
        let t = parse_ts("2026-11-30T12:10:00Z").unwrap();
        assert_eq!(fmt_ts(t), "2026-11-30T12:10:00Z");
        assert_eq!(fmt_ts(t + 180 * 60), "2026-11-30T15:10:00Z");
        assert_eq!(parse_ts("1970-01-01T00:00:00Z").unwrap(), 0);
        // leap day and a year rollover
        assert_eq!(
            fmt_ts(parse_ts("2028-02-28T23:59:59Z").unwrap() + 1),
            "2028-02-29T00:00:00Z"
        );
        assert_eq!(
            fmt_ts(parse_ts("2026-12-31T23:00:00Z").unwrap() + 7_200),
            "2027-01-01T01:00:00Z"
        );
        assert!(parse_ts("2026-13-01T00:00:00Z").is_err());
        assert!(parse_ts("nonsense").is_err());
    }

    #[test]
    fn fractional_seconds_are_accepted() {
        assert_eq!(
            parse_ts("2026-11-30T12:10:00.123Z").unwrap(),
            parse_ts("2026-11-30T12:10:00Z").unwrap()
        );
    }
}
