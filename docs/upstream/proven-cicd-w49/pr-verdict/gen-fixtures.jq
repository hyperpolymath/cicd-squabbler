# SPDX-License-Identifier: MPL-2.0
# gen-fixtures.jq - the S2 golden corpus of the PR verdict (CI programme W49, design section 3.3 and 3.6).
# Emits ONE JSON array of fixtures; gen-fixtures.sh splits it into fixtures/<name>.json and
# tests/pr-verdict-fixtures.sh fails when the committed files differ from this program's output.
#
# A fixture is {name, description, covers, evidence, expected}. `evidence` is a complete
# proven/pr-evidence/v1 record; `expected` is the verdict the DESIGN says it must receive. The expected
# values are written from section 3.3 by hand, not computed by a second implementation: the single
# implementation is squabble-core's verdict module (S3), and any disagreement between it and this corpus
# is a bug in one of them, found by S3's conformance test.
#
# covers tags: arm:<VERDICT>, cause:<BrokenCause or Infra kind>, prop:<n> (section 3.6 property n,
# counter-example or witness), step:<n> (the derivation step that decides the case).

def H: "a" * 40; def T: "b" * 40; def M: "c" * 40; def B1: "d" * 40; def TH: "1" * 40; def TT: "2" * 40;
def passed: {state: "Pass", source: "check_run", conclusions: ["success"]};
def notrun: {state: "NotRun", source: "check_run", conclusions: ["skipped"]};
# design 3.2 (7208a2e): strong only when COMPLETE: failed_count n > 0 and exactly n distinct identities.
def complete($tests): {failed_count: ($tests | length), strength: "strong", steps: ["cargo test"], messages: [], tests: $tests};
def strong($t): complete([$t]);
def weak: {failed_count: null, strength: "weak", steps: ["cargo test"], messages: [], tests: []};
def partial($n; $tests): {failed_count: $n, strength: "weak", steps: ["cargo test"], messages: [], tests: $tests};
def generic_only: {failed_count: null, strength: "weak", steps: ["cargo test"], messages: ["tests failed"], tests: []};
def failed($sg): {state: "Fail", source: "check_run", check_run_id: 1, signature: $sg};
def infra($k): {state: "Infra", infra_kind: $k};
def req($c): {context: $c, sources: ["ruleset"], ruleset_id: 1, integration_id: 15368, profile_workflow: null, producer: null};
def nearest($o): {sha: T, obs: $o};

def base: {
  schema: "proven/pr-evidence/v1", repo: "o/r", pr: 5, evidence_at: "2026-11-30T13:00:00Z",
  proven_cicd_sha: ("e" * 40), timeout_minutes: 180,
  head: {sha: H, tree: TH, ref: "feature", repo: "o/r"},
  base: {ref: "main", exists: true, default_branch: "main", is_default: true, declared_release_branch: false,
         tip: T, tip_tree: TT, merge_base: M, ahead_by: 1, behind_by: 0, compare_status: "ahead"},
  pull: {draft: false, author: "alice", author_is_bot: false, title: "Fix widget", labels: [],
         mergeable: true, mergeable_state: "clean", changes_requested: false, approvals: 1, reviewers: [],
         required_approvals: 1, requires_thread_resolution: true,
         review_threads: {total: 0, unresolved: 0, truncated: false}, review_threads_error: null,
         files: [{filename: "src/lib.rs", status: "modified"}], touches_gate_files: [], owner_acts: []},
  superseded_inputs: {head_is_ancestor_of_tip: false, tree_equals_base: false,
                      newer_duplicate_prs: [], newer_same_head_sha_prs: [], newer_bump_prs: []},
  required: [req("build"), req("test")],
  obs: {head: {build: passed, test: passed}, base_tip: {build: passed, test: passed},
        merge_base: {build: passed, test: passed},
        base_nearest: {build: nearest(passed), test: nearest(passed)}},
  workflow_runs: {head: [], base_tip: []},
  producers: null,
  limitations: ["fixture"]
};
def run($path; $id; $startup): {id: $id, name: ($path | split("/") | last), path: $path, event: "pull_request",
  status: "completed", conclusion: (if $startup then "startup_failure" else "success" end), run_attempt: 1,
  created_at: "2026-11-30T12:00:00Z", startup_failure: $startup};
# head observation of `test` and the base picture around it
def with_test($head; $tip; $mb): .obs.head.test = $head | .obs.base_tip.test = $tip | .obs.merge_base.test = $mb
  | .obs.base_nearest.test = (if $tip.state == "Absent" then null else nearest($tip) end);
def fx($name; $covers; $desc; patch; $expected):
  {name: $name, description: $desc, covers: $covers, evidence: (base | patch), expected: $expected};

[
# ---------------- READY and its negative counterparts ----------------
fx("ready-clean"; ["arm:READY", "step:9", "prop:6"];
   "Every required check passes on the head, mergeable, not a draft, approved, no threads: the merge button works now.";
   .; {verdict: "READY"}),
fx("ready-on-declared-release-branch"; ["arm:READY", "step:1"];
   "Base is not the default branch but is a declared release branch: not SUPERSEDED/CONFUSED.";
   .base.ref = "release/1.x" | .base.is_default = false | .base.declared_release_branch = true; {verdict: "READY"}),
fx("ready-unresolved-threads-not-required"; ["arm:READY", "step:8"];
   "Unresolved review threads do not block when the ruleset does not require resolution.";
   .pull.requires_thread_resolution = false | .pull.review_threads = {total: 2, unresolved: 2, truncated: false}; {verdict: "READY"}),
fx("ready-gate-files-with-label-applied"; ["arm:READY", "step:7"];
   "Gate files are touched but the owner's gate-change-approved label stands: not an owner act any more.";
   .pull.touches_gate_files = [".github/workflows/ci-gate.yml"] | .pull.labels = ["gate-change-approved"]; {verdict: "READY"}),

# ---------------- SUPERSEDED/CONFUSED ----------------
fx("superseded-head-already-landed"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "The head is an ancestor of the base tip: the content already landed.";
   .superseded_inputs.head_is_ancestor_of_tip = true | .base.compare_status = "behind"; {verdict: "SUPERSEDED/CONFUSED", why: "head-already-landed"}),
fx("superseded-empty-diff"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "The head tree equals the base tree: nothing to merge.";
   .superseded_inputs.tree_equals_base = true | .head.tree = TT; {verdict: "SUPERSEDED/CONFUSED", why: "empty-diff"}),
fx("superseded-newer-pr-same-branch"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "A newer open PR has the same head branch.";
   .superseded_inputs.newer_duplicate_prs = [9]; {verdict: "SUPERSEDED/CONFUSED", why: "newer-duplicate", by: [9]}),
fx("superseded-newer-pr-same-head-sha"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "A newer open PR has the very same head commit (hence tree).";
   .superseded_inputs.newer_same_head_sha_prs = [9]; {verdict: "SUPERSEDED/CONFUSED", why: "newer-duplicate", by: [9]}),
fx("superseded-base-branch-deleted"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "The base branch no longer exists.";
   .base.exists = false | .base.tip = null | .base.tip_tree = null | .base.merge_base = null | .base.ahead_by = null | .base.behind_by = null
   | .base.compare_status = null | .obs.base_tip = null | .obs.merge_base = null | .obs.base_nearest = {build: null, test: null}
   | .superseded_inputs.head_is_ancestor_of_tip = null | .superseded_inputs.tree_equals_base = null;
   {verdict: "SUPERSEDED/CONFUSED", why: "base-branch-gone"}),
fx("superseded-base-not-default-not-release"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "Base is neither the default branch nor a declared release branch.";
   .base.ref = "wip/old" | .base.is_default = false; {verdict: "SUPERSEDED/CONFUSED", why: "base-not-default-or-release"}),
fx("superseded-bot-bump-replaced"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "A dependency bump from a bot, replaced by a newer bump of the same dependency.";
   .pull.author = "dependabot[bot]" | .pull.author_is_bot = true | .pull.title = "Bump serde from 1.0.1 to 1.0.2" | .superseded_inputs.newer_bump_prs = [8];
   {verdict: "SUPERSEDED/CONFUSED", why: "bump-superseded", by: [8]}),
fx("superseded-outranks-conflict"; ["arm:SUPERSEDED/CONFUSED", "step:1"];
   "Step 1 precedes step 2: a landed head that also shows dirty is a close-list candidate, not a CONFLICT.";
   .superseded_inputs.head_is_ancestor_of_tip = true | .pull.mergeable = false | .pull.mergeable_state = "dirty"; {verdict: "SUPERSEDED/CONFUSED", why: "head-already-landed"}),

# ---------------- CONFLICT ----------------
fx("conflict-dirty"; ["arm:CONFLICT", "step:2"];
   "mergeable_state dirty.";
   .pull.mergeable = false | .pull.mergeable_state = "dirty"; {verdict: "CONFLICT", reason: "dirty"}),
fx("conflict-mergeable-false"; ["arm:CONFLICT", "step:2"];
   "mergeable false.";
   .pull.mergeable = false | .pull.mergeable_state = "unknown"; {verdict: "CONFLICT", reason: "mergeable-false"}),
fx("conflict-mergeability-not-computed"; ["arm:CONFLICT", "step:2", "prop:1"];
   "GitHub never finished computing (null after the two re-reads): a bounded, NAMED fallback, never an unknown verdict.";
   .pull.mergeable = null | .pull.mergeable_state = "unknown"; {verdict: "CONFLICT", reason: "mergeability-not-computed"}),
fx("conflict-outranks-red-check"; ["arm:CONFLICT", "step:2"];
   "Step 2 precedes step 3: a conflicted PR with an introduced failure is CONFLICT first.";
   .pull.mergeable = false | .pull.mergeable_state = "dirty" | with_test(failed(strong("t1")); passed; passed); {verdict: "CONFLICT", reason: "dirty"}),

# ---------------- PR-BROKEN ----------------
fx("pr-broken-new-failure"; ["arm:PR-BROKEN", "step:3"];
   "test fails on the head and passes on the base tip: introduced by the PR.";
   with_test(failed(strong("t1")); passed; passed); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-new-failure-inside-red-check"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "test is red on the base with ANOTHER strong signature: a new failure inside an already-red check blocks the author.";
   with_test(failed(strong("t-new")); failed(strong("t-old")); failed(strong("t-old"))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-weak-signature-never-inherited"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "Both head and base are red with WEAK signatures (step names only): inheritance cannot be shown, so it counts as introduced, and the note says so.";
   with_test(failed(weak); failed(weak); failed(weak)); {verdict: "PR-BROKEN", introduced: ["test"], note: "same step also red on base; weak signature"}),
fx("pr-broken-weak-head-strong-base"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "Strong signature on the base, weak on the head: either weak side defeats inheritance.";
   with_test(failed(weak); failed(strong("t1")); failed(strong("t1"))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-same-test-failure-changed-since-merge-base"; ["arm:PR-BROKEN", "step:3"];
   "Red at the merge base with s, green at the tip, red on the head with a DIFFERENT signature s2: not cured, introduced.";
   with_test(failed(strong("s2")); passed; failed(strong("s"))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-workflow-cannot-start"; ["arm:PR-BROKEN", "step:3", "cause:StartupFailure", "prop:5"];
   "The PR edits the workflow that produces `test`, the run start-failed, and the same workflow starts on the base: the author's break (ruling on 3.5).";
   .pull.files += [{filename: ".github/workflows/test.yml", status: "modified"}]
   | .required[1].profile_workflow = ".github/workflows/test.yml"
   | .obs.head.test = infra("StartupFailure")
   | .workflow_runs.head = [run(".github/workflows/test.yml"; 11; true)]
   | .workflow_runs.base_tip = [run(".github/workflows/test.yml"; 12; false)];
   {verdict: "PR-BROKEN", introduced: ["test"], reason: "workflow-cannot-start"}),
fx("pr-broken-outranks-ci-broken"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "build is inherited-red (CI-BROKEN material) while test is newly red: PR-BROKEN wins, the author's part is actionable now.";
   .obs.head.build = failed(strong("b1")) | .obs.base_tip.build = failed(strong("b1")) | .obs.merge_base.build = failed(strong("b1")) | .obs.base_nearest.build = nearest(failed(strong("b1")))
   | with_test(failed(strong("t1")); passed; passed); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-outranks-infra"; ["arm:PR-BROKEN", "step:3", "prop:5"];
   "build hit a billing failure while test is newly red: the introduced failure decides; Infra is not blamed on the PR but does not hide its failure.";
   .obs.head.build = infra("Billing") | with_test(failed(strong("t1")); passed; passed); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("monotone-introduced-failure-fixed"; ["arm:READY", "prop:7"];
   "Witness for monotonicity: pr-broken-new-failure with the failing head observation turned into Pass is READY (never worse).";
   with_test(passed; passed; passed); {verdict: "READY"}),

# ---------------- CI-BROKEN, one per BrokenCause ----------------
fx("ci-broken-inherited"; ["arm:CI-BROKEN", "cause:Inherited", "step:4", "prop:3"];
   "Same strong signature red on head and base tip: not the author's fault.";
   with_test(failed(strong("t1")); failed(strong("t1")); failed(strong("t1"))); {verdict: "CI-BROKEN", cause: "Inherited", checks: ["test"]}),
fx("pr-broken-weak-head-names-part-of-failures"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "The head signature is weak and names only t1; the base's complete signature is {t1,t2}. t1 is on the base but the head's other failures are unnamed, so inheritance is never shown: stays PR-BROKEN (v2 corpus gap 1).";
   with_test(failed(partial(2; ["t1"])); failed(complete(["t1", "t2"])); failed(complete(["t1", "t2"]))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-strong-flag-but-count-mismatch"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "The record says strength=strong but failed_count (2) differs from the number of identities (1): a verdict function that trusts the flag would call it inherited. Completeness is count == identities, so it is incomplete and the PR is blocked (fail closed; hub, from S3).";
   with_test(failed({failed_count: 2, strength: "strong", steps: ["cargo test"], messages: [], tests: ["a"]}); failed(complete(["a"])); failed(complete(["a"]))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("ci-broken-pending-past-deadline"; ["arm:CI-BROKEN", "cause:Timeout", "step:4", "prop:2"];
   "A record that still says Pending although evidence_at is past since + timeout_minutes: the verdict function turns it into Infra Timeout from the record alone, whatever produced it (v2 corpus gap 2).";
   .obs.head.test = {state: "Pending", since: "2026-11-30T08:00:00Z"}; {verdict: "CI-BROKEN", cause: "Infra", infra: "Timeout", checks: ["test"]}),
fx("ci-broken-inherited-complete-subset"; ["arm:CI-BROKEN", "cause:Inherited", "step:4", "prop:3"];
   "Both signatures are complete and the head's failing tests {a} are a subset of the base's {a,b}: every head failure is also on the base (7208a2e).";
   with_test(failed(complete(["a"])); failed(complete(["a", "b"])); failed(complete(["a", "b"]))); {verdict: "CI-BROKEN", cause: "Inherited", checks: ["test"]}),
fx("pr-broken-new-test-in-red-check"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "Complete on both sides, but the head fails {a,b} and the base only {a}: b is a NEW failing test inside an already-red check.";
   with_test(failed(complete(["a", "b"])); failed(complete(["a"])); failed(complete(["a"]))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-count-not-identities"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "The head reports 2 failing tests but only one identity was found: the signature is incomplete (weak), so inheritance is never shown, even though the one named test is also on the base.";
   with_test(failed(partial(2; ["a"])); failed(complete(["a"])); failed(complete(["a"]))); {verdict: "PR-BROKEN", introduced: ["test"]}),
fx("pr-broken-generic-annotation-is-weak"; ["arm:PR-BROKEN", "step:3", "prop:3"];
   "Both sides carry only a generic 'tests failed' annotation: annotations alone are never strong, so the base's identical text proves nothing.";
   with_test(failed(generic_only); failed(generic_only); failed(generic_only)); {verdict: "PR-BROKEN", introduced: ["test"], note: "same step also red on base; weak signature"}),
fx("ci-broken-first-clause-order"; ["arm:CI-BROKEN", "cause:Inherited", "cause:CuredOnBase", "step:4"];
   "build is Inherited and test is CuredOnBase: the reported cause is the first matching clause in step-4 order (Inherited); `checks` lists every matching check (provisional S2-3).";
   .obs.head.build = failed(strong("b1")) | .obs.base_tip.build = failed(strong("b1")) | .obs.merge_base.build = failed(strong("b1")) | .obs.base_nearest.build = nearest(failed(strong("b1")))
   | with_test(failed(strong("t1")); passed; failed(strong("t1"))); {verdict: "CI-BROKEN", cause: "Inherited", checks: ["build", "test"]}),
fx("needs-review-threads-unknown"; ["arm:NEEDS-REVIEW", "step:8"];
   "Thread resolution is required but unreadable (GraphQL refused): never READY on absence (provisional S1-2).";
   .pull.review_threads = null | .pull.review_threads_error = "graphql not available" | .pull.mergeable_state = "blocked"; {verdict: "NEEDS-REVIEW", blockers: ["threads-unknown"]}),
fx("waiting-named-owner-act"; ["arm:WAITING-ON-OWNER", "step:7"];
   "The steward recorded an owner-only act in pull.owner_acts (here a secret change named in the PR): everything else passes (provisional S2-1).";
   .pull.owner_acts = ["secret-change"]; {verdict: "WAITING-ON-OWNER", act: ["secret-change"]}),
fx("ci-broken-cured-on-base";["arm:CI-BROKEN", "cause:CuredOnBase", "step:4", "prop:3"];
   "Red at the merge base with s and on the head with s, green at the tip: update the branch.";
   with_test(failed(strong("t1")); passed; failed(strong("t1"))); {verdict: "CI-BROKEN", cause: "CuredOnBase", checks: ["test"], action: "update-branch"}),
fx("ci-broken-phantom"; ["arm:CI-BROKEN", "cause:Phantom", "step:4"];
   "A required context that no workflow on the base produces can never pass.";
   .producers = {build: {workflow: ".github/workflows/build.yml", exists: true, conditional: false}, test: {workflow: null, exists: false, conditional: false}}
   | .required[0].producer = {exists: true, conditional: false, workflow: ".github/workflows/build.yml"}
   | .required[1].producer = {exists: false, conditional: false, workflow: null}
   | .obs.head.test = {state: "Absent"} | .obs.base_tip.test = {state: "Absent"} | .obs.merge_base.test = {state: "Absent"} | .obs.base_nearest.test = null;
   {verdict: "CI-BROKEN", cause: "Phantom", checks: ["test"]}),
fx("ci-broken-never-on-base"; ["arm:CI-BROKEN", "cause:NeverOnBase", "step:4"];
   "test fails on the head, has a producer, but no completed observation of it exists on the base (canary rule violated).";
   with_test(failed(strong("t1")); {state: "Absent"}; {state: "Absent"}); {verdict: "CI-BROKEN", cause: "NeverOnBase", checks: ["test"]}),
fx("ci-broken-trigger-gap"; ["arm:CI-BROKEN", "cause:TriggerGap", "step:4"];
   "test did not run on the head, passes on the base tip, and its workflow is path-filtered.";
   .producers = {build: {workflow: ".github/workflows/build.yml", exists: true, conditional: false}, test: {workflow: ".github/workflows/test.yml", exists: true, conditional: true}}
   | .required[0].producer = {exists: true, conditional: false, workflow: ".github/workflows/build.yml"}
   | .required[1].producer = {exists: true, conditional: true, workflow: ".github/workflows/test.yml"}
   | .obs.head.test = notrun; {verdict: "CI-BROKEN", cause: "TriggerGap", checks: ["test"]}),
fx("ci-broken-infra-startup-failure-not-pr-edit"; ["arm:CI-BROKEN", "cause:StartupFailure", "step:4", "prop:5"];
   "The producing workflow start-failed on the head but the PR does not touch it: Infra StartupFailure, never PR-BROKEN.";
   .required[1].profile_workflow = ".github/workflows/test.yml"
   | .obs.head.test = infra("StartupFailure") | .workflow_runs.head = [run(".github/workflows/test.yml"; 11; true)]
   | .workflow_runs.base_tip = [run(".github/workflows/test.yml"; 12; false)];
   {verdict: "CI-BROKEN", cause: "Infra", infra: "StartupFailure", checks: ["test"]}),
fx("ci-broken-infra-startup-failure-also-on-base"; ["arm:CI-BROKEN", "cause:StartupFailure", "step:4", "prop:5"];
   "The PR edits the workflow, but it does not start on the base tip either: the base is broken, not the PR's edit.";
   .pull.files += [{filename: ".github/workflows/test.yml", status: "modified"}]
   | .required[1].profile_workflow = ".github/workflows/test.yml"
   | .obs.head.test = infra("StartupFailure") | .workflow_runs.head = [run(".github/workflows/test.yml"; 11; true)]
   | .workflow_runs.base_tip = [run(".github/workflows/test.yml"; 12; true)];
   {verdict: "CI-BROKEN", cause: "Infra", infra: "StartupFailure", checks: ["test"]}),
fx("ci-broken-infra-billing"; ["arm:CI-BROKEN", "cause:Billing", "step:4", "prop:5"];
   "A job failed with zero steps and a spending-limit annotation: Infra Billing, never PR-BROKEN.";
   .obs.head.test = infra("Billing"); {verdict: "CI-BROKEN", cause: "Infra", infra: "Billing", checks: ["test"]}),
fx("ci-broken-infra-runner-unavailable"; ["arm:CI-BROKEN", "cause:RunnerUnavailable", "step:4", "prop:5"];
   "The runner was lost or never started the job.";
   .obs.head.test = infra("RunnerUnavailable"); {verdict: "CI-BROKEN", cause: "Infra", infra: "RunnerUnavailable", checks: ["test"]}),
fx("ci-broken-infra-rate-limited"; ["arm:CI-BROKEN", "cause:RateLimited", "step:4", "prop:5"];
   "The evidence fetch itself was rate limited for this check.";
   .obs.head.test = infra("RateLimited"); {verdict: "CI-BROKEN", cause: "Infra", infra: "RateLimited", checks: ["test"]}),
fx("ci-broken-infra-timeout"; ["arm:CI-BROKEN", "cause:Timeout", "step:4", "prop:5"];
   "A check still Pending past timeout_minutes is Infra Timeout (the one time-dependent rule, decided from evidence_at and `since`).";
   .obs.head.test = (infra("Timeout") + {since: "2026-11-30T08:00:00Z"}); {verdict: "CI-BROKEN", cause: "Infra", infra: "Timeout", checks: ["test"]}),
fx("ci-broken-head-not-run"; ["arm:CI-BROKEN", "cause:HeadNotRun", "step:6", "prop:6"];
   "test was skipped on the head although its workflow is unconditional: a gate or workflow defect, not READY.";
   .producers = {build: {workflow: ".github/workflows/build.yml", exists: true, conditional: false}, test: {workflow: ".github/workflows/test.yml", exists: true, conditional: false}}
   | .required[0].producer = {exists: true, conditional: false, workflow: ".github/workflows/build.yml"}
   | .required[1].producer = {exists: true, conditional: false, workflow: ".github/workflows/test.yml"}
   | .obs.head.test = notrun; {verdict: "CI-BROKEN", cause: "HeadNotRun", checks: ["test"]}),
fx("ci-broken-head-absent-is-not-ready"; ["arm:CI-BROKEN", "cause:HeadNotRun", "step:6", "prop:6"];
   "No observation of `test` exists on the head but it passes on the base: Absent on the head is NotRun, never a pass.";
   .obs.head.test = {state: "Absent"}; {verdict: "CI-BROKEN", cause: "HeadNotRun", checks: ["test"]}),
fx("ci-broken-outranks-pending"; ["arm:CI-BROKEN", "step:4"];
   "An inherited failure is decided now even though build is still running: step 4 precedes step 5.";
   .obs.head.build = {state: "Pending", since: "2026-11-30T12:30:00Z"}
   | with_test(failed(strong("t1")); failed(strong("t1")); failed(strong("t1"))); {verdict: "CI-BROKEN", cause: "Inherited", checks: ["test"]}),

# ---------------- Unsettled ----------------
fx("unsettled-pending-within-deadline"; ["arm:Unsettled", "step:5", "prop:1"];
   "build is still running inside its timeout: no verdict yet, with a named wait and a deadline = oldest start + timeout.";
   .obs.head.build = {state: "Pending", since: "2026-11-30T12:30:00Z"};
   {verdict: "Unsettled", waiting_on: ["build"], deadline: "2026-11-30T15:30:00Z"}),
fx("unsettled-oldest-pending-sets-deadline"; ["arm:Unsettled", "step:5", "prop:2"];
   "Two pending checks: the deadline comes from the OLDEST start, deterministically.";
   .obs.head.build = {state: "Pending", since: "2026-11-30T12:45:00Z"} | .obs.head.test = {state: "Pending", since: "2026-11-30T12:10:00Z"};
   {verdict: "Unsettled", waiting_on: ["build", "test"], deadline: "2026-11-30T15:10:00Z"}),

# ---------------- WAITING-ON-OWNER ----------------
fx("waiting-draft"; ["arm:WAITING-ON-OWNER", "step:7"];
   "Everything passes but the PR is a draft: the owner marks it ready.";
   .pull.draft = true; {verdict: "WAITING-ON-OWNER", act: ["mark-ready-for-review"]}),
fx("waiting-gate-files-need-label"; ["arm:WAITING-ON-OWNER", "step:7"];
   "Gate files touched and no gate-change-approved label: only the owner can apply it.";
   .pull.touches_gate_files = [".github/workflows/ci-gate.yml"]; {verdict: "WAITING-ON-OWNER", act: ["apply-gate-change-approved"]}),
fx("waiting-draft-and-gate-files"; ["arm:WAITING-ON-OWNER", "step:7"];
   "Both owner acts are named, in a fixed order.";
   .pull.draft = true | .pull.touches_gate_files = ["scripts/ci-gate-sweep.sh"]; {verdict: "WAITING-ON-OWNER", act: ["mark-ready-for-review", "apply-gate-change-approved"]}),

# ---------------- NEEDS-REVIEW ----------------
fx("needs-review-changes-requested"; ["arm:NEEDS-REVIEW", "step:8"];
   "A CHANGES_REQUESTED review stands (the #188 shape).";
   .pull.changes_requested = true | .pull.mergeable_state = "blocked" | .pull.reviewers = [{login: "bob", state: "CHANGES_REQUESTED"}]; {verdict: "NEEDS-REVIEW", blockers: ["changes-requested"]}),
fx("needs-review-unresolved-threads"; ["arm:NEEDS-REVIEW", "step:8"];
   "Unresolved review threads where the ruleset requires resolution.";
   .pull.review_threads = {total: 3, unresolved: 2, truncated: false} | .pull.mergeable_state = "blocked"; {verdict: "NEEDS-REVIEW", blockers: ["unresolved-threads"]}),
fx("needs-review-approvals-missing"; ["arm:NEEDS-REVIEW", "step:8"];
   "The ruleset requires one approval and there is none.";
   .pull.approvals = 0 | .pull.mergeable_state = "blocked"; {verdict: "NEEDS-REVIEW", blockers: ["approvals-missing"]}),
fx("needs-review-blocked-no-named-cause"; ["arm:NEEDS-REVIEW", "step:8"];
   "mergeable_state blocked with no other named cause: still a review condition, never READY.";
   .pull.mergeable_state = "blocked"; {verdict: "NEEDS-REVIEW", blockers: ["blocked-unexplained"]})
]
