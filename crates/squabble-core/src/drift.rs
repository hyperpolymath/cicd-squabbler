// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! Caller drift: compare a repository's workflow callers with the layer-3
//! templates (CI programme W49, work package S9, design section 2, layer 5).
//!
//! Pure: it takes file contents and returns findings. It reads no file, makes
//! no call and writes nothing; the CLI gathers the inputs and the caller of this
//! module decides what to do with a finding. It never proposes or applies a fix.
//!
//! # How a caller is compared
//!
//! A template names its reusable workflow in a `uses: <owner/repo>/<path>@__PLACEHOLDER__`
//! line. A repository workflow *is that caller* when it has a `uses:` line for
//! the same `<owner/repo>/<path>`. The template is rendered by putting the
//! caller's own pin (and, for the umbrella caller, the tag in its trailing
//! comment) where the placeholders are, and the bytes are compared:
//!
//! * equal: clean;
//! * different, and the pin is the latest known pin: the caller was **edited**
//!   (the template at that pin *is* the latest template);
//! * different, and the pin is older: the bytes differ from the *latest*
//!   template, but whether the caller was edited or the template changed since
//!   its pin cannot be told here (the template at the old pin is not
//!   available), so the finding says [`Certainty::UnknownCause`] and does not guess.
//!
//! # What is and is not checked
//!
//! Four drift kinds (S9 done-criteria): edited caller, stale pin, leftover
//! guard caller, missing lock entry; plus a pin that is not a full SHA, since
//! it cannot be rendered or compared to a release. What a lock record *contains*
//! is not judged (that is the lock gate's job); only whether a record exists.
//! Anything it could not check is listed in [`Report::not_checked`], never
//! silently passed.

use serde::Serialize;
use std::collections::BTreeSet;

/// Placeholder for the suite pin in every gate caller template.
pub const SUITE_SHA: &str = "__CICD_SUITE_SHA__";
/// Placeholders in the umbrella (`proven.yml`) caller template.
pub const PROVEN_SHA: &str = "__PROVEN_SHA__";
pub const PROVEN_TAG: &str = "__PROVEN_TAG__";

/// A file with its repository-relative path.
#[derive(Debug, Clone)]
pub struct File {
    pub path: String,
    pub text: String,
}

/// Everything the comparison needs, already read.
#[derive(Debug, Clone)]
pub struct Inputs<'a> {
    /// The repository's `.github/workflows/*.yml|yaml` files.
    pub workflows: &'a [File],
    /// Templates, by file name (`ci-gate-caller.yml`).
    pub templates: &'a [File],
    /// `.github/workflows/actions.lock`, if the repository carries one.
    pub lock: Option<&'a str>,
    /// Newest known suite pin (the SHA the templates were taken at).
    pub latest_suite_sha: Option<&'a str>,
    /// Newest known umbrella (`proven.yml`) release pin.
    pub latest_proven_sha: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Certainty {
    /// The pin is the latest, so the template compared against is the right one.
    Certain,
    /// The pin is older; an edit and a template change since the pin look the same.
    UnknownCause,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
pub enum Finding {
    /// The caller's bytes differ from its template rendered with its own pin.
    EditedCaller {
        file: String,
        template: String,
        certainty: Certainty,
        /// 1-based first differing line, so a reviewer can start there.
        first_diff_line: usize,
    },
    /// Rendering is impossible and drift cannot be judged: the pin is a branch,
    /// a tag or a short SHA, not a full 40-hex SHA.
    NotFullShaPin {
        file: String,
        template: String,
        pin: String,
    },
    /// The caller's pin is behind the latest known pin.
    StalePin {
        file: String,
        template: String,
        pinned: String,
        latest: String,
    },
    /// A retired tamper-guard caller is still present.
    LeftoverGuardCaller { file: String, reason: String },
    /// The repository carries an `actions.lock` but it has no record for this workflow.
    MissingLockEntry { file: String },
    /// A gate caller whose template says it is DE-ONBOARDED from `actions.lock`
    /// (owner ruling 2026-11-30: "keep them out of the lock, follow the template")
    /// still has leaf records in the lock. De-onboarded means the file's key is
    /// present with an empty list, so a missing key is [`Finding::MissingLockEntry`]
    /// instead. NOTE: a repository whose `check-lock-sync.sh` enforces "every
    /// `uses:` is locked under its own workflow" will fail that gate on the
    /// de-onboarded shape; the two rules conflict until the owner resolves it.
    OnboardedGateCaller {
        file: String,
        template: String,
        leaves: Vec<String>,
    },
}

/// What was found for one caller, whether or not it drifted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallerStatus {
    pub file: String,
    pub template: String,
    pub pin: Option<String>,
    pub clean: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub callers: Vec<CallerStatus>,
    pub findings: Vec<Finding>,
    /// Checks that could not run, with the reason. Never read this as "passed".
    pub not_checked: Vec<String>,
}

impl Report {
    pub fn drifted(&self) -> bool {
        !self.findings.is_empty()
    }
}

/// One `uses: owner/repo/path@ref # comment` line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Use {
    target: String,
    reference: String,
    comment: Option<String>,
}

fn parse_use(line: &str) -> Option<Use> {
    let rest = line
        .trim_start()
        .trim_start_matches("- ")
        .trim_start()
        .strip_prefix("uses:")?;
    let rest = rest.trim();
    let (spec, comment) = match rest.split_once(" #") {
        Some((s, c)) => (s.trim(), Some(c.trim().to_string())),
        None => (rest, None),
    };
    let (target, reference) = spec.split_once('@')?;
    Some(Use {
        target: target.trim().trim_matches(['"', '\'']).to_string(),
        reference: reference.trim().trim_matches(['"', '\'']).to_string(),
        comment,
    })
}

fn uses_of(text: &str) -> Vec<Use> {
    text.lines().filter_map(parse_use).collect()
}

fn is_full_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A template that is a caller: its `uses:` lines carry a placeholder pin.
fn caller_target(template: &str) -> Option<String> {
    uses_of(template)
        .into_iter()
        .find(|u| u.reference.starts_with("__"))
        .map(|u| u.target)
}

fn first_diff_line(a: &str, b: &str) -> usize {
    let (mut la, mut lb) = (a.lines(), b.lines());
    let mut n: usize = 0;
    loop {
        n += 1;
        match (la.next(), lb.next()) {
            (Some(x), Some(y)) if x == y => continue,
            // Same lines throughout but different bytes (e.g. a trailing newline):
            // point at the last line.
            (None, None) => return n - 1,
            _ => return n,
        }
    }
}

/// Render `template` with the caller's own pin and tag.
fn render(template: &str, pin: &str, tag: &str) -> String {
    template
        .replace(SUITE_SHA, pin)
        .replace(PROVEN_SHA, pin)
        .replace(PROVEN_TAG, tag)
}

/// The workflow file name of a repository path (`.github/workflows/x.yml` -> `x.yml`).
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The marker every de-onboarded template carries in its header comment.
pub const DE_ONBOARDED_MARKER: &str = "DE-ONBOARDED from actions.lock";

/// The key of a lock line: a quoted (or bare) path followed by `:`.
fn lock_key(line: &str) -> Option<&str> {
    let t = line.trim();
    match t.chars().next() {
        Some(q @ ('\'' | '"')) => t[1..]
            .split_once(q)
            .and_then(|(k, rest)| rest.starts_with(':').then_some(k)),
        _ => t.split_once(':').map(|(k, _)| k),
    }
}

/// The leaf records the lock lists for workflow `path`: `None` if the lock has
/// no key for it, `Some(vec![])` for the empty entry (`'<file>': []`), else the
/// listed pins. Only this one workflow's list is read, not what the pins mean.
pub fn lock_record(lock: &str, path: &str) -> Option<Vec<String>> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut lines = lock.lines();
    let key_line = lines.by_ref().find(|l| lock_key(l) == Some(path))?;
    let key_indent = indent(key_line);
    let mut leaves = Vec::new();
    for l in lines {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        // The next key (or any line at the key's own indent or shallower) ends the list.
        if indent(l) <= key_indent {
            break;
        }
        if let Some(item) = t.strip_prefix("- ") {
            leaves.push(item.trim().trim_matches(['\'', '"']).to_string());
        }
    }
    Some(leaves)
}

/// Does `.github/workflows/actions.lock` hold a record for `path`?
///
/// The lock maps each workflow path (quoted, under `workflows:`) to its pins.
/// Only the key's presence is read here, not what it lists.
pub fn lock_has_record(lock: &str, path: &str) -> bool {
    lock_record(lock, path).is_some()
}

/// Findings, caller statuses and unrun checks collected while analysing.
#[derive(Default)]
struct Acc {
    callers: Vec<CallerStatus>,
    findings: Vec<Finding>,
    not_checked: Vec<String>,
}

impl Acc {
    /// Record a check that could not run, once.
    fn skip(&mut self, msg: String) {
        if !self.not_checked.contains(&msg) {
            self.not_checked.push(msg);
        }
    }
}

/// The template's newest-known pin: umbrella callers use the umbrella pin.
fn latest_for<'a>(tpl: &File, inp: &Inputs<'a>) -> Option<&'a str> {
    if tpl.text.contains(PROVEN_SHA) {
        inp.latest_proven_sha
    } else {
        inp.latest_suite_sha
    }
}

/// A retired tamper-guard caller, by file name or by calling a tamper-guard reusable.
fn check_guard(wf: &File, uses: &[Use], acc: &mut Acc) {
    let by_name = file_name(&wf.path).contains("tamper-guard");
    let by_use = uses.iter().any(|u| u.target.contains("tamper-guard"));
    if !(by_name || by_use) {
        return;
    }
    let trigger = if wf.text.contains("pull_request_target") {
        "; it triggers on pull_request_target"
    } else {
        ""
    };
    acc.findings.push(Finding::LeftoverGuardCaller {
        file: wf.path.clone(),
        reason: format!("retired tamper-guard caller still present{trigger}"),
    });
}

/// Stale-pin finding, or a note that it could not be checked.
fn check_stale(wf: &File, tpl: &File, pin: &str, latest: Option<&str>, acc: &mut Acc) -> bool {
    match latest {
        Some(l) if is_full_sha(pin) && l != pin => {
            acc.findings.push(Finding::StalePin {
                file: wf.path.clone(),
                template: tpl.path.clone(),
                pinned: pin.to_string(),
                latest: l.to_string(),
            });
            false
        }
        None => {
            let which = if tpl.text.contains(PROVEN_SHA) {
                "latest umbrella (proven.yml) pin"
            } else {
                "latest suite pin"
            };
            acc.skip(format!("stale-pin check for {}: no {which} given", wf.path));
            true
        }
        _ => true,
    }
}

/// A gate caller whose template is DE-ONBOARDED must have no leaf record in the
/// lock. A missing key is [`Finding::MissingLockEntry`], reported by [`check_lock`];
/// with no lock at all there is nothing to check (and `check_lock` says so).
fn check_deonboarded(wf: &File, tpl: &File, inp: &Inputs, acc: &mut Acc) -> bool {
    let Some(lock) = inp.lock else { return true };
    if !tpl.text.contains(DE_ONBOARDED_MARKER) {
        return true;
    }
    match lock_record(lock, &wf.path) {
        Some(leaves) if !leaves.is_empty() => {
            acc.findings.push(Finding::OnboardedGateCaller {
                file: wf.path.clone(),
                template: tpl.path.clone(),
                leaves,
            });
            false
        }
        _ => true,
    }
}

/// One workflow that calls the template's reusable: pin, edit and staleness.
fn check_caller(wf: &File, tpl: &File, mine: &[&Use], inp: &Inputs, acc: &mut Acc) {
    let first = mine[0];
    let pin = first.reference.clone();
    let tag = first.comment.clone().unwrap_or_default();
    let mixed = mine.iter().any(|u| u.reference != pin);
    let latest = latest_for(tpl, inp);
    let at_latest = latest.is_some_and(|l| l == pin);
    let mut clean = true;

    if tpl.text.contains(PROVEN_TAG) {
        acc.skip(format!(
            "tag comment of {}: taken from the caller itself, not checked against its SHA",
            wf.path
        ));
    }

    if !is_full_sha(&pin) {
        clean = false;
        acc.findings.push(Finding::NotFullShaPin {
            file: wf.path.clone(),
            template: tpl.path.clone(),
            pin: pin.clone(),
        });
    }

    // The comment tag is only a placeholder for the umbrella template.
    let rendered = render(&tpl.text, &pin, &tag);
    if rendered != wf.text || mixed {
        clean = false;
        let certain = at_latest && !mixed;
        acc.findings.push(Finding::EditedCaller {
            file: wf.path.clone(),
            template: tpl.path.clone(),
            certainty: if certain {
                Certainty::Certain
            } else {
                Certainty::UnknownCause
            },
            first_diff_line: first_diff_line(&rendered, &wf.text),
        });
    }

    clean &= check_stale(wf, tpl, &pin, latest, acc);
    clean &= check_deonboarded(wf, tpl, inp, acc);
    acc.callers.push(CallerStatus {
        file: wf.path.clone(),
        template: tpl.path.clone(),
        pin: Some(pin),
        clean,
    });
}

/// Templates with no pin placeholder: compared byte for byte with a workflow of the same name.
fn check_exact_copies(inp: &Inputs, caller_names: &BTreeSet<&str>, acc: &mut Acc) {
    for tpl in inp
        .templates
        .iter()
        .filter(|t| !caller_names.contains(t.path.as_str()))
    {
        let Some(wf) = inp
            .workflows
            .iter()
            .find(|w| file_name(&w.path) == file_name(&tpl.path))
        else {
            continue;
        };
        let same = wf.text == tpl.text;
        if !same {
            acc.findings.push(Finding::EditedCaller {
                file: wf.path.clone(),
                template: tpl.path.clone(),
                certainty: Certainty::UnknownCause,
                first_diff_line: first_diff_line(&tpl.text, &wf.text),
            });
        }
        acc.callers.push(CallerStatus {
            file: wf.path.clone(),
            template: tpl.path.clone(),
            pin: None,
            clean: same,
        });
    }
}

/// Lock records: only meaningful if the repository carries a lock.
fn check_lock(inp: &Inputs, acc: &mut Acc) {
    let Some(lock) = inp.lock else {
        acc.skip("lock records: repository has no .github/workflows/actions.lock".into());
        return;
    };
    for wf in inp
        .workflows
        .iter()
        .filter(|w| !lock_has_record(lock, &w.path))
    {
        acc.findings.push(Finding::MissingLockEntry {
            file: wf.path.clone(),
        });
    }
    acc.skip("lock record contents: only presence of a record per workflow is checked".into());
}

/// Compare a repository's workflows with the templates.
pub fn analyse(inp: &Inputs) -> Report {
    let mut acc = Acc::default();
    let caller_templates: Vec<(&File, String)> = inp
        .templates
        .iter()
        .filter_map(|t| caller_target(&t.text).map(|target| (t, target)))
        .collect();

    for wf in inp.workflows {
        let uses = uses_of(&wf.text);
        check_guard(wf, &uses, &mut acc);
        for (tpl, target) in &caller_templates {
            let mine: Vec<&Use> = uses.iter().filter(|u| &u.target == target).collect();
            if !mine.is_empty() {
                check_caller(wf, tpl, &mine, inp, &mut acc);
            }
        }
    }

    let caller_names: BTreeSet<&str> = caller_templates
        .iter()
        .map(|(t, _)| t.path.as_str())
        .collect();
    check_exact_copies(inp, &caller_names, &mut acc);
    check_lock(inp, &mut acc);

    acc.callers.sort_by(|a, b| a.file.cmp(&b.file));
    acc.findings.sort_by_key(|f| format!("{f:?}"));
    Report {
        callers: acc.callers,
        findings: acc.findings,
        not_checked: acc.not_checked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const TPL: &str = "# header\nname: Gate\njobs:\n  gate:\n    uses: o/r/.github/workflows/gate.yml@__CICD_SUITE_SHA__ # cicd-suite main\n";

    fn f(path: &str, text: &str) -> File {
        File {
            path: path.into(),
            text: text.into(),
        }
    }

    fn run(wf: &str, latest: Option<&str>, lock: Option<&str>) -> Report {
        let wfs = [f(".github/workflows/gate.yml", wf)];
        let tpls = [f("gate-caller.yml", TPL)];
        analyse(&Inputs {
            workflows: &wfs,
            templates: &tpls,
            lock,
            latest_suite_sha: latest,
            latest_proven_sha: None,
        })
    }

    #[test]
    fn a_caller_equal_to_its_rendered_template_at_the_latest_pin_is_clean() {
        let r = run(&TPL.replace(SUITE_SHA, SHA_A), Some(SHA_A), None);
        assert!(!r.drifted(), "{:?}", r.findings);
        assert!(r.callers[0].clean);
    }

    #[test]
    fn an_edit_at_the_latest_pin_is_certain() {
        let edited = TPL
            .replace(SUITE_SHA, SHA_A)
            .replace("name: Gate", "name: Gate2");
        let r = run(&edited, Some(SHA_A), None);
        assert_eq!(
            r.findings,
            vec![Finding::EditedCaller {
                file: ".github/workflows/gate.yml".into(),
                template: "gate-caller.yml".into(),
                certainty: Certainty::Certain,
                first_diff_line: 2
            }]
        );
    }

    #[test]
    fn an_old_pin_with_identical_bytes_is_only_stale() {
        let r = run(&TPL.replace(SUITE_SHA, SHA_B), Some(SHA_A), None);
        assert_eq!(r.findings.len(), 1);
        assert!(
            matches!(&r.findings[0], Finding::StalePin { pinned, latest, .. } if pinned == SHA_B && latest == SHA_A)
        );
    }

    #[test]
    fn an_old_pin_with_different_bytes_is_stale_and_edited_of_unknown_cause() {
        let r = run(
            &TPL.replace(SUITE_SHA, SHA_B)
                .replace("name: Gate", "name: X"),
            Some(SHA_A),
            None,
        );
        assert!(r
            .findings
            .iter()
            .any(|x| matches!(x, Finding::StalePin { .. })));
        assert!(r.findings.iter().any(|x| matches!(
            x,
            Finding::EditedCaller {
                certainty: Certainty::UnknownCause,
                ..
            }
        )));
    }

    #[test]
    fn a_branch_pin_is_flagged_and_still_compared() {
        let r = run(&TPL.replace(SUITE_SHA, "main"), Some(SHA_A), None);
        assert!(r
            .findings
            .iter()
            .any(|x| matches!(x, Finding::NotFullShaPin { pin, .. } if pin == "main")));
        assert!(
            !r.findings
                .iter()
                .any(|x| matches!(x, Finding::EditedCaller { .. })),
            "unedited bytes must not read as edited"
        );
    }

    #[test]
    fn two_uses_lines_with_different_pins_are_an_edit() {
        let two = format!(
            "{}    uses: o/r/.github/workflows/gate.yml@{SHA_B} # cicd-suite main\n",
            TPL.replace(SUITE_SHA, SHA_A)
        );
        let r = run(&two, Some(SHA_A), None);
        assert!(r.findings.iter().any(|x| matches!(
            x,
            Finding::EditedCaller {
                certainty: Certainty::UnknownCause,
                ..
            }
        )));
    }

    #[test]
    fn without_a_latest_pin_staleness_is_not_checked_and_says_so() {
        let r = run(&TPL.replace(SUITE_SHA, SHA_A), None, None);
        assert!(!r.drifted());
        assert!(
            r.not_checked.iter().any(|m| m.contains("stale-pin check")),
            "{:?}",
            r.not_checked
        );
    }

    #[test]
    fn a_lock_without_a_record_for_the_workflow_is_a_finding() {
        let lock = "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/other.yml': []\n";
        let r = run(&TPL.replace(SUITE_SHA, SHA_A), Some(SHA_A), Some(lock));
        assert_eq!(
            r.findings,
            vec![Finding::MissingLockEntry {
                file: ".github/workflows/gate.yml".into()
            }]
        );
        let lock = "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/gate.yml': []\n";
        assert!(!run(&TPL.replace(SUITE_SHA, SHA_A), Some(SHA_A), Some(lock)).drifted());
    }

    #[test]
    fn a_tamper_guard_caller_is_a_leftover_by_name_or_by_use() {
        let guard = "on:\n  pull_request_target:\njobs:\n  g:\n    uses: o/r/.github/workflows/ci-gate-tamper-guard.yml@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n";
        let wfs = [
            f(".github/workflows/ci-gate-tamper-guard-caller.yml", guard),
            f(".github/workflows/x.yml", guard),
        ];
        let r = analyse(&Inputs {
            workflows: &wfs,
            templates: &[],
            lock: None,
            latest_suite_sha: None,
            latest_proven_sha: None,
        });
        let guards: Vec<_> = r.findings.iter().filter(|x| matches!(x, Finding::LeftoverGuardCaller { reason, .. } if reason.contains("pull_request_target"))).collect();
        assert_eq!(guards.len(), 2);
    }

    #[test]
    fn the_lock_reader_matches_a_whole_path_only() {
        let lock = "workflows:\n    '.github/workflows/gate.yml.bak':\n        - 'a/b@c'\n";
        assert!(!lock_has_record(lock, ".github/workflows/gate.yml"));
        assert!(lock_has_record(lock, ".github/workflows/gate.yml.bak"));
    }

    const DE_TPL: &str = "# DE-ONBOARDED from actions.lock, deliberately\nname: Gate\njobs:\n  gate:\n    uses: o/r/.github/workflows/gate.yml@__CICD_SUITE_SHA__ # cicd-suite main\n";
    const GATE_PATH: &str = ".github/workflows/gate.yml";

    fn run_de(template: &str, lock: Option<&str>) -> Report {
        let wfs = [f(GATE_PATH, &template.replace(SUITE_SHA, SHA_A))];
        let tpls = [f("gate-caller.yml", template)];
        analyse(&Inputs {
            workflows: &wfs,
            templates: &tpls,
            lock,
            latest_suite_sha: Some(SHA_A),
            latest_proven_sha: None,
        })
    }

    #[test]
    fn the_lock_reader_distinguishes_absent_empty_and_leaf_records() {
        let lock = "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/a.yml': []\n    '.github/workflows/b.yml':\n        - 'o/r@aaaa'\n        - 'p/q@v1'\n    '.github/workflows/c.yml':\n        - 'x/y@z'\ndependencies:\n    'o/r@aaaa': {}\n";
        assert_eq!(lock_record(lock, ".github/workflows/a.yml"), Some(vec![]));
        assert_eq!(
            lock_record(lock, ".github/workflows/b.yml"),
            Some(vec!["o/r@aaaa".to_string(), "p/q@v1".to_string()])
        );
        assert_eq!(
            lock_record(lock, ".github/workflows/c.yml"),
            Some(vec!["x/y@z".to_string()])
        );
        assert_eq!(lock_record(lock, ".github/workflows/missing.yml"), None);
        assert!(lock_has_record(lock, ".github/workflows/a.yml"));
    }

    #[test]
    fn a_de_onboarded_gate_caller_with_a_leaf_record_is_a_finding() {
        let lock = "workflows:\n    '.github/workflows/gate.yml':\n        - 'o/r@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'\n";
        let r = run_de(DE_TPL, Some(lock));
        assert_eq!(
            r.findings,
            vec![Finding::OnboardedGateCaller {
                file: GATE_PATH.into(),
                template: "gate-caller.yml".into(),
                leaves: vec!["o/r@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()],
            }]
        );
        assert!(!r.callers[0].clean);
    }

    #[test]
    fn the_empty_entry_is_the_de_onboarded_shape_and_is_clean() {
        let lock = "workflows:\n    '.github/workflows/gate.yml': []\n";
        let r = run_de(DE_TPL, Some(lock));
        assert!(!r.drifted(), "{:?}", r.findings);
    }

    #[test]
    fn an_absent_key_is_a_missing_entry_not_an_onboarded_caller() {
        let lock = "workflows:\n    '.github/workflows/other.yml': []\n";
        let r = run_de(DE_TPL, Some(lock));
        assert_eq!(
            r.findings,
            vec![Finding::MissingLockEntry {
                file: GATE_PATH.into()
            }]
        );
    }

    #[test]
    fn a_template_without_the_marker_may_keep_its_leaf_record() {
        let lock = "workflows:\n    '.github/workflows/gate.yml':\n        - 'o/r@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'\n";
        let r = run_de(TPL, Some(lock));
        assert!(!r.drifted(), "{:?}", r.findings);
    }
}
