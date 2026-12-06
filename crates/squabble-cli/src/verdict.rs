// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! `squabble verdict` — replay recorded PR evidence through the verdict function.
//!
//! Offline and read-only: it reads `proven/pr-evidence/v1` records (a file, or
//! `-` for stdin; each holding one record or a JSON array of records) and prints
//! one verdict per record. It makes no API call and writes nothing, so an
//! archived record always replays to the verdict stored with it.
//!
//! Output (`--json`): a single object for a single-record input, otherwise an
//! array. Each object is the verdict (design 3.1, `{"verdict": ...}`) plus a
//! `provenance` block (repo, pr, evidence_at, head/base-tip/merge-base SHAs and
//! the proven-cicd SHA whose profile was used) so a row can be replayed.
//!
//! Exit codes: `0` every record got a verdict (including `Unsettled`);
//! `2` bad usage or any record unreadable or refused (loudly, on stderr; the
//! other records are still printed). There is no exit code for "unknown".

use serde::Serialize;
use serde_json::Value;
use squabble_core::verdict::{try_derive, Derived, Evidence, Verdict};
use std::io::Read;
use std::process::ExitCode;

pub const USAGE: &str = "usage: squabble verdict [--json] <evidence.json | ->...";

#[derive(Serialize)]
struct Provenance<'a> {
    repo: &'a str,
    pr: u64,
    evidence_at: &'a str,
    head_sha: &'a str,
    base_tip: Option<&'a str>,
    merge_base: Option<&'a str>,
    proven_cicd_sha: Option<&'a str>,
}

#[derive(Serialize)]
struct Record<'a> {
    provenance: Provenance<'a>,
    #[serde(flatten)]
    derived: Derived,
}

pub fn run(args: &[String]) -> ExitCode {
    let mut json = false;
    let mut inputs: Vec<&str> = Vec::new();
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            s if s.starts_with("--") => {
                eprintln!("squabble verdict: unknown flag {s}\n{USAGE}");
                return ExitCode::from(2);
            }
            s => inputs.push(s),
        }
    }
    if inputs.is_empty() {
        eprintln!("squabble verdict: no evidence given\n{USAGE}");
        return ExitCode::from(2);
    }

    let mut failed = false;
    let mut records: Vec<Evidence> = Vec::new();
    let mut was_array = false;
    for path in &inputs {
        match read_records(path) {
            Ok((evs, arr)) => {
                was_array |= arr;
                records.extend(evs);
            }
            Err(e) => {
                eprintln!("squabble verdict: {path}: {e}");
                failed = true;
            }
        }
    }

    let mut out: Vec<Value> = Vec::new();
    for ev in &records {
        match try_derive(ev) {
            Ok(derived) => {
                let rec = Record {
                    provenance: Provenance {
                        repo: &ev.repo,
                        pr: ev.pr,
                        evidence_at: &ev.evidence_at,
                        head_sha: &ev.head.sha,
                        base_tip: ev.base.tip.as_deref(),
                        merge_base: ev.base.merge_base.as_deref(),
                        proven_cicd_sha: ev.proven_cicd_sha.as_deref(),
                    },
                    derived,
                };
                if json {
                    match serde_json::to_value(&rec) {
                        Ok(v) => out.push(v),
                        Err(e) => {
                            eprintln!("squabble verdict: {}#{}: serialise: {e}", ev.repo, ev.pr);
                            failed = true;
                        }
                    }
                } else {
                    println!("{}#{}\t{}", ev.repo, ev.pr, summary(&rec.derived));
                }
            }
            Err(e) => {
                eprintln!("squabble verdict: {}#{}: refused: {e}", ev.repo, ev.pr);
                failed = true;
            }
        }
    }

    // Nothing on stdout when every record failed: an empty array would read as
    // "zero PRs" to a consumer, which is a silent green.
    if json && !(failed && out.is_empty()) {
        let v = if out.len() == 1 && !was_array && inputs.len() == 1 {
            out.remove(0)
        } else {
            Value::Array(out)
        };
        match serde_json::to_string_pretty(&v) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("squabble verdict: serialise: {e}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

/// Returns the records and whether the input was a JSON array.
fn read_records(path: &str) -> Result<(Vec<Evidence>, bool), String> {
    let raw = if path == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("stdin: {e}"))?;
        s
    } else {
        std::fs::read_to_string(path).map_err(|e| format!("cannot read: {e}"))?
    };
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("not JSON: {e}"))?;
    let (items, arr) = match v {
        Value::Array(a) => (a, true),
        other => (vec![other], false),
    };
    let evs = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            serde_json::from_value::<Evidence>(item)
                .map_err(|e| format!("record {i}: not a pr-evidence/v1 record: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((evs, arr))
}

fn summary(d: &Derived) -> String {
    match d {
        Derived::Unsettled(u) => format!(
            "Unsettled\twaiting on {} until {}",
            u.waiting_on.join(","),
            u.deadline
        ),
        Derived::Settled(v) => match v {
            Verdict::Ready => "READY".into(),
            Verdict::NeedsReview { blockers } => format!("NEEDS-REVIEW\t{blockers:?}"),
            Verdict::PrBroken { introduced, .. } => format!("PR-BROKEN\t{}", introduced.join(",")),
            Verdict::CiBroken { cause, checks, .. } => {
                format!("CI-BROKEN\t{cause:?}\t{}", checks.join(","))
            }
            Verdict::Conflict { reason } => format!("CONFLICT\t{reason}"),
            Verdict::WaitingOnOwner { act } => format!("WAITING-ON-OWNER\t{}", act.join(",")),
            Verdict::Superseded { why, by } => format!("SUPERSEDED/CONFUSED\t{why:?}\t{by:?}"),
        },
    }
}
