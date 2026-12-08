// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! `squabble drift` as a binary, against fixture repositories built at test time
//! from the vendored layer-3 templates (so the fixtures cannot drift from them).

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LATEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OLD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn templates() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/upstream/proven-cicd-w49/templates")
}

fn template(name: &str) -> String {
    std::fs::read_to_string(templates().join(name)).unwrap()
}

/// A fresh fixture repository holding exactly `files` (path relative to the repo root).
fn repo(case: &str, files: &[(&str, String)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("drift")
        .join(case);
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in files {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    root
}

fn drift(repo: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_squabble"))
        .arg("drift")
        .arg("--json")
        .args(["--repo", repo.to_str().unwrap()])
        .args(["--templates", templates().to_str().unwrap()])
        .args(["--latest-suite-sha", LATEST])
        .args(extra)
        .output()
        .unwrap()
}

fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&o.stdout)
        )
    })
}

fn kinds(v: &Value) -> Vec<String> {
    v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["kind"].as_str().unwrap().to_string())
        .collect()
}

fn gate(pin: &str) -> String {
    template("ci-gate-caller.yml").replace("__CICD_SUITE_SHA__", pin)
}

const GATE: &str = ".github/workflows/ci-gate.yml";

#[test]
fn a_caller_that_equals_its_rendered_template_at_the_latest_pin_is_clean() {
    let r = repo("clean", &[(GATE, gate(LATEST))]);
    let o = drift(&r, &[]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let v = json(&o);
    assert_eq!(v["drift"], false);
    assert_eq!(v["callers"][0]["clean"], true);
    assert_eq!(v["latest"]["suite_sha_source"], "flag");
}

#[test]
fn an_edited_caller_at_the_latest_pin_is_a_certain_edit() {
    let r = repo(
        "edited",
        &[(
            GATE,
            gate(LATEST).replace("name: CI gate", "name: CI gate (mine)"),
        )],
    );
    let o = drift(&r, &[]);
    assert_eq!(o.status.code(), Some(4));
    let f = &json(&o)["findings"][0];
    assert_eq!(f["kind"], "EditedCaller");
    assert_eq!(f["certainty"], "certain");
    let line = f["first_diff_line"].as_u64().unwrap() as usize;
    assert!(
        gate(LATEST)
            .lines()
            .nth(line - 1)
            .unwrap()
            .starts_with("name: CI gate"),
        "line {line}"
    );
}

#[test]
fn a_stale_pin_with_unedited_bytes_is_only_stale() {
    let r = repo("stale", &[(GATE, gate(OLD))]);
    let o = drift(&r, &[]);
    assert_eq!(o.status.code(), Some(4));
    let v = json(&o);
    assert_eq!(kinds(&v), ["StalePin"]);
    assert_eq!(v["findings"][0]["pinned"], OLD);
    assert_eq!(v["findings"][0]["latest"], LATEST);
}

#[test]
fn a_stale_and_different_caller_is_not_called_edited_for_certain() {
    let r = repo(
        "stale-edited",
        &[(GATE, gate(OLD).replace("name: CI gate", "name: Other"))],
    );
    let v = json(&drift(&r, &[]));
    assert!(kinds(&v).contains(&"StalePin".to_string()));
    let e = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "EditedCaller")
        .unwrap();
    assert_eq!(
        e["certainty"], "unknown-cause",
        "an old pin cannot tell an edit from a template change"
    );
}

#[test]
fn a_retired_guard_caller_is_reported() {
    let guard =
        "on:\n  pull_request_target:\njobs:\n  g:\n    runs-on: ubuntu-latest\n".to_string();
    let r = repo(
        "guard",
        &[
            (GATE, gate(LATEST)),
            (".github/workflows/ci-gate-tamper-guard-caller.yml", guard),
        ],
    );
    let o = drift(&r, &[]);
    assert_eq!(o.status.code(), Some(4));
    let v = json(&o);
    assert_eq!(kinds(&v), ["LeftoverGuardCaller"]);
    assert!(v["findings"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("pull_request_target"));
}

#[test]
fn a_lock_with_no_record_for_a_workflow_is_a_finding_and_a_record_clears_it() {
    let lock_without =
        "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/other.yml': []\n".to_string();
    let lock_with =
        "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/ci-gate.yml': []\n".to_string();
    let lock = ".github/workflows/actions.lock";
    let v = json(&drift(
        &repo(
            "lock-missing",
            &[(GATE, gate(LATEST)), (lock, lock_without)],
        ),
        &[],
    ));
    assert_eq!(kinds(&v), ["MissingLockEntry"]);
    assert_eq!(v["findings"][0]["file"], GATE);
    let o = drift(
        &repo("lock-present", &[(GATE, gate(LATEST)), (lock, lock_with)]),
        &[],
    );
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn without_a_lock_the_lock_check_is_listed_as_not_run_not_passed() {
    let v = json(&drift(&repo("no-lock", &[(GATE, gate(LATEST))]), &[]));
    assert_eq!(v["drift"], false);
    let nc: Vec<&str> = v["not_checked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    assert!(
        nc.iter()
            .any(|m| m.contains("no .github/workflows/actions.lock")),
        "{nc:?}"
    );
}

#[test]
fn a_branch_pin_is_flagged_and_unedited_bytes_are_not_called_edited() {
    let v = json(&drift(&repo("branch", &[(GATE, gate("main"))]), &[]));
    assert!(kinds(&v).contains(&"NotFullShaPin".to_string()));
    assert!(!kinds(&v).contains(&"EditedCaller".to_string()));
}

#[test]
fn the_umbrella_caller_is_compared_with_its_own_pin_and_tag() {
    let proven = template("proven-caller.yml")
        .replace("__PROVEN_SHA__", LATEST)
        .replace("__PROVEN_TAG__", "v0.1.2");
    let r = repo("proven", &[(".github/workflows/proven.yml", proven)]);
    // Given the latest umbrella pin: clean. Without it: not checked, and said so.
    assert_eq!(
        drift(&r, &["--latest-proven-sha", LATEST]).status.code(),
        Some(0)
    );
    let v = json(&drift(&r, &[]));
    assert!(v["not_checked"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m.as_str().unwrap().contains("umbrella")));
    assert!(v["not_checked"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m.as_str().unwrap().contains("not checked against its SHA")));
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.insert(p.clone(), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(root, &mut m);
    m
}

#[test]
fn it_writes_nothing_to_the_repository_or_the_templates() {
    let lock = ".github/workflows/actions.lock";
    let r = repo(
        "readonly",
        &[
            (GATE, gate(OLD).replace("name: CI gate", "name: X")),
            (
                ".github/workflows/ci-gate-tamper-guard-caller.yml",
                "on:\n  push:\n".into(),
            ),
            (lock, "workflows:\n".into()),
        ],
    );
    let (before_repo, before_tpl) = (snapshot(&r), snapshot(&templates()));
    let o = drift(&r, &[]);
    assert_eq!(o.status.code(), Some(4));
    assert_eq!(snapshot(&r), before_repo, "the repository was modified");
    assert_eq!(
        snapshot(&templates()),
        before_tpl,
        "the templates were modified"
    );
}

#[test]
fn bad_input_exits_2_with_nothing_on_stdout() {
    let r = repo("bad", &[(GATE, gate(LATEST))]);
    let o = Command::new(env!("CARGO_BIN_EXE_squabble"))
        .args([
            "drift",
            "--json",
            "--repo",
            r.to_str().unwrap(),
            "--templates",
            "/nonexistent/templates",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    let o = Command::new(env!("CARGO_BIN_EXE_squabble"))
        .args(["drift", "--nope"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn without_a_latest_pin_flag_stale_means_behind_vendor_time_main() {
    // No --latest-suite-sha: the default comes from the vendor README, a branch tip.
    let r = repo("vendor-default", &[(GATE, gate(OLD))]);
    let o = Command::new(env!("CARGO_BIN_EXE_squabble"))
        .args(["drift", "--json", "--repo", r.to_str().unwrap()])
        .args(["--templates", templates().to_str().unwrap()])
        .output()
        .unwrap();
    let v = json(&o);
    assert_eq!(v["latest"]["suite_sha_source"], "templates-readme");
    let means = v["latest"]["stale_pin_means"].as_str().unwrap();
    assert!(means.starts_with("behind vendor-time main"), "{means}");
    assert!(means.contains("not a release"), "{means}");
    assert!(kinds(&v).contains(&"StalePin".to_string()));
}

#[test]
fn with_a_latest_pin_flag_stale_means_behind_that_pin() {
    let v = json(&drift(&repo("flag-meaning", &[(GATE, gate(OLD))]), &[]));
    assert_eq!(v["latest"]["suite_sha_source"], "flag");
    assert!(v["latest"]["stale_pin_means"]
        .as_str()
        .unwrap()
        .contains("--latest-suite-sha"));
}

/// Every vendored template that is a gate caller and says DE-ONBOARDED.
fn de_onboarded_templates() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(templates())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (text.contains("DE-ONBOARDED from actions.lock") && text.contains("__CICD_SUITE_SHA__"))
                .then(|| (p.file_name().unwrap().to_string_lossy().into_owned(), text))
        })
        .collect();
    v.sort();
    v
}

fn lock_with(path: &str, body: &str) -> String {
    format!("version: 'v0.0.3'\nworkflows:\n    '{path}':{body}\n")
}

#[test]
fn every_de_onboarded_gate_caller_with_a_leaf_record_is_flagged_and_the_empty_entry_is_clean() {
    let templates = de_onboarded_templates();
    assert!(
        templates.len() >= 10,
        "expected the gate caller templates, found {}",
        templates.len()
    );
    for (name, text) in &templates {
        let path = format!(".github/workflows/{}", name.replace("-caller", ""));
        let caller = text.replace("__CICD_SUITE_SHA__", LATEST);
        let leaf = lock_with(
            &path,
            &format!("\n        - 'hyperpolymath/proven-cicd-and-workflows@{LATEST}'"),
        );
        let lock = ".github/workflows/actions.lock";

        let case = format!("deonb-leaf-{name}");
        let o = drift(&repo(&case, &[(&path, caller.clone()), (lock, leaf)]), &[]);
        let v = json(&o);
        let f = v["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == "OnboardedGateCaller")
            .unwrap_or_else(|| panic!("{name}: no OnboardedGateCaller in {:?}", kinds(&v)));
        assert_eq!(f["file"], path.as_str(), "{name}");
        assert_eq!(o.status.code(), Some(4), "{name}");

        let case = format!("deonb-empty-{name}");
        let o = drift(
            &repo(&case, &[(&path, caller), (lock, lock_with(&path, " []"))]),
            &[],
        );
        assert_eq!(
            o.status.code(),
            Some(0),
            "{name}: the empty entry must be clean: {:?}",
            kinds(&json(&o))
        );
    }
}

#[test]
fn the_umbrella_caller_is_not_a_de_onboarded_template_and_may_keep_its_leaf() {
    let proven = template("proven-caller.yml")
        .replace("__PROVEN_SHA__", LATEST)
        .replace("__PROVEN_TAG__", "v0.1.2");
    let lock = lock_with(
        ".github/workflows/proven.yml",
        &format!("\n        - 'hyperpolymath/proven-cicd-and-workflows@{LATEST}'"),
    );
    let r = repo(
        "umbrella-leaf",
        &[
            (".github/workflows/proven.yml", proven),
            (".github/workflows/actions.lock", lock),
        ],
    );
    let v = json(&drift(&r, &["--latest-proven-sha", LATEST]));
    assert!(
        !kinds(&v).contains(&"OnboardedGateCaller".to_string()),
        "{:?}",
        kinds(&v)
    );
}

#[test]
fn a_missing_key_is_reported_as_a_missing_entry_not_as_an_onboarded_caller() {
    let lock = "version: 'v0.0.3'\nworkflows:\n    '.github/workflows/other.yml': []\n".to_string();
    let v = json(&drift(
        &repo(
            "deonb-absent",
            &[
                (GATE, gate(LATEST)),
                (".github/workflows/actions.lock", lock),
            ],
        ),
        &[],
    ));
    assert_eq!(kinds(&v), ["MissingLockEntry"]);
}
