// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! `squabble` — the CLI front-end to the squabbler.
//!
//! Surface: `squabble fetch <owner/repo> <pr>` turns a live PR into a gate
//! (via `gh`); `squabble diagnose <gate.json>` prints the pure engine's
//! state + proposed legitimate moves; `squabble fight` runs the shared
//! planner from `squabble-fight` (the same brain `squabble-app` serves) and,
//! with `--summon` (feature `boj`), makes live loopback HTTP calls to
//! boj-server (`BOJ_URL`, default localhost:7700) to put expert verdicts on
//! the report — the CLI's only network I/O beyond `gh`. Applying a move is
//! still the next implementation step (see docs/CHARTER.adoc) — this binary
//! fails loudly rather than pretending to land anything.
//!
//! # Exit codes
//!
//! - `0` — success.
//! - `2` — a genuine failure: bad usage, `gh` failed, unparseable input.
//! - `4` — **blocking finding** (`squabble chains` or `squabble zero-job`): a
//!   dependency cycle, a dead or moved upstream, or any observed zero-job
//!   failure candidate. Like `3`, a reportable finding, not a
//!   tool failure.
//! - `5` — **not done** (`squabble verify-satisfied`): agent items remain on
//!   the PR (unresolved threads, a failing required check, automerge unarmed…).
//! - `6` — **incomplete board** (`squabble board`): rendered and published, but
//!   a repo was unreadable or had more open PRs than one page; the gap is
//!   stated at the top of the board.
//! - `3` — **no gate**: the PR's base branch carries no `required_status_checks`
//!   ruleset rule, so there is nothing to triage.
//!
//! `3` exists because `2` used to cover both. A caller that cannot separate
//! "there is nothing here to triage" from "the tool is broken" must either mute
//! real breakage or fail the build on a true non-finding. CI callers should
//! treat `3` as a reportable finding and any other non-zero as a failure.
//!
//! Note `3` says nothing about *classic* branch protection, which lives behind
//! a different endpoint and is invisible to the rules API this binary queries.
//!
//! `squabble phase` uses only `0` (a classification was produced) and `2` (tool
//! failure). There is deliberately no exit code that means "green": it reports
//! *where* a job stopped — preflight, prerequisite, policy-reached, verified —
//! which is a diagnosis, not a gate verdict.

mod board;
#[cfg(feature = "boj")]
mod boj;
mod chains;
mod drift;
mod fetch;
mod fight;
mod inbox;
mod lock_verifier;
mod phase;
mod relock;
mod relock_gather;
mod triage;
mod verdict;
mod verify;
mod zero_job;

use squabble_core::{diagnose, gate::Gate};
use std::process::ExitCode;

/// Dispatch the requested command and return its exit code. Print the version
/// for `--version`/`-V`, or usage with exit `2` for an unrecognised command.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("diagnose") => match args.get(2) {
            Some(path) => run_diagnose(path),
            None => {
                eprintln!("squabble diagnose: missing <gate.json> argument");
                ExitCode::from(2)
            }
        },
        Some("fetch") => match (args.get(2), args.get(3)) {
            (Some(slug), Some(pr)) => run_fetch(slug, pr),
            _ => {
                eprintln!("squabble fetch: usage: squabble fetch <owner>/<repo> <pr-number>");
                ExitCode::from(2)
            }
        },
        Some("fight") => fight::run(&args[2..]),
        Some("chains") => chains::run(&args[2..]),
        Some("drift") => drift::run(&args[2..]),
        Some("zero-job") => zero_job::run(&args[2..]),
        Some("phase") => phase::run(&args[2..]),
        Some("verify-satisfied") => verify::run(&args[2..]),
        Some("board") => board::run(&args[2..]),
        Some("triage") => triage::run(&args[2..]),
        Some("verdict") => verdict::run(&args[2..]),
        Some("relock") => relock::run(&args[2..]),
        Some("inbox-sweep") => inbox::run(&args[2..]),
        Some("--version") | Some("-V") => {
            println!("squabble {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            // fight's flag list comes from fight::USAGE so the two help
            // surfaces cannot drift.
            eprintln!(
                "squabble {} — CI/CD fighter (squabble ≠ bypass)\n\n\
                 USAGE:\n  \
                 squabble fetch <owner>/<repo> <pr-number>\n  \
                 squabble diagnose <gate.json>\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble {}\n  \
                 squabble --version\n\n\
                 EXIT CODES:\n  \
                 0 ok · 2 failure · 3 no `required_status_checks` rule on the base branch · 4 chains/zero-job: blocking finding · 5 verify-satisfied: agent items remain · 6 board or inbox-sweep: incomplete\n",
                env!("CARGO_PKG_VERSION"),
                fight::USAGE.trim_start_matches("usage: squabble "),
                chains::USAGE.trim_start_matches("usage: squabble "),
                zero_job::USAGE.trim_start_matches("usage: squabble "),
                phase::USAGE.trim_start_matches("usage: squabble "),
                board::USAGE.trim_start_matches("usage: squabble "),
                inbox::USAGE.trim_start_matches("usage: squabble "),
                verify::USAGE.trim_start_matches("usage: squabble "),
                triage::USAGE.trim_start_matches("usage: squabble "),
                verdict::USAGE.trim_start_matches("usage: squabble "),
                drift::USAGE.trim_start_matches("usage: squabble "),
                relock::USAGE.trim_start_matches("usage: squabble ")
            );
            ExitCode::from(2)
        }
    }
}

fn run_fetch(slug: &str, pr: &str) -> ExitCode {
    match fetch::run(slug, pr) {
        Ok(gate) => match serde_json::to_string_pretty(&gate) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("squabble: could not serialise fetched gate: {e}");
                ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("squabble fetch: {e}");
            ExitCode::from(e.exit_code())
        }
    }
}

fn run_diagnose(path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("squabble: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    let gate: Gate = match serde_json::from_str(&text) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("squabble: `{path}` is not a valid gate: {e}");
            return ExitCode::from(2);
        }
    };

    let d = diagnose(&gate);
    println!("gate state: {:?}", d.state);
    if d.proposed.is_empty() {
        println!("no moves proposed — gate is satisfied or has no work the engine recognises.");
    } else {
        println!("proposed legitimate moves ({}):", d.proposed.len());
        for m in &d.proposed {
            println!("  - {}", m.describe());
        }
    }
    ExitCode::SUCCESS
}
