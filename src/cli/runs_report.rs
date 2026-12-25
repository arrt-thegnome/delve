//! `delve runs`: its lines of the help and the report `--debrief` prints
//! (out of `cli/mod.rs` for 10.11b-1, to make room). The word checks for
//! `runs` are here too; the reports themselves are `crate::debrief`,
//! `crate::counterevidence` and `crate::claim_changes`.

use super::Options;

/// Which report `delve runs RUN --debrief` prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Debrief {
    /// One line per stop, or one stop with `--stop N` (`crate::debrief`).
    Stops,
    /// `--counterevidence`: opposing saved notes (`crate::counterevidence`).
    Counterevidence,
    /// `--claim-changes`: claims' before and after passages (`crate::claim_changes`).
    ClaimChanges,
}

impl Debrief {
    /// The flag that picks it.
    pub fn flag(self) -> &'static str {
        match self {
            Debrief::Stops => "--debrief",
            Debrief::Counterevidence => "--counterevidence",
            Debrief::ClaimChanges => "--claim-changes",
        }
    }
}

/// `--counterevidence` or `--claim-changes` (with `--debrief`, in either
/// order): one of them.
pub fn choose(report: &mut Option<Debrief>, argument: &str) -> Result<(), String> {
    let wanted = if argument == "--claim-changes" { Debrief::ClaimChanges } else { Debrief::Counterevidence };
    match report {
        Some(given) if *given != wanted => Err("runs: give one of --counterevidence or --claim-changes".into()),
        _ => {
            *report = Some(wanted);
            Ok(())
        }
    }
}

/// Whether `runs`' words and flags fit, and what it needs if not.
/// `unrelated` is any flag besides `--debrief`, a report's and `--dir`.
pub fn fits(options: &Options, report: Option<Debrief>, unrelated: bool) -> (bool, &'static str) {
    let words = options.words.len();
    match report {
        Some(Debrief::Counterevidence) if options.run_report.is_none() => (false, "--debrief with --counterevidence: delve runs RUN --debrief --counterevidence"),
        Some(Debrief::ClaimChanges) if options.run_report.is_none() => (false, "--debrief with --claim-changes: delve runs RUN --debrief --claim-changes"),
        Some(Debrief::Counterevidence) if unrelated => (false, "only --debrief and optional --dir with --counterevidence"),
        Some(Debrief::ClaimChanges) if unrelated => (false, "only --debrief and optional --dir with --claim-changes"),
        _ if options.stop.is_some() && options.run_report.is_none() => (false, "--debrief with --stop: delve runs RUN --debrief --stop N"),
        _ if options.run_report.is_some() && (options.wait || options.steps) => (false, "one of --debrief, --steps or --wait, not two"),
        _ if options.run_report.is_some() => (words == 1, "one run with --debrief"),
        _ if options.wait => (words == 1, "one run with --wait"),
        _ if options.steps => (words == 1, "one run with --steps"),
        _ => (words <= 1, "nothing, or one run"),
    }
}

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! runs_usage {
    () => {
        "\
One agent run at a time (an Expand, an Ask, or a / request; RUN is the name
of its folder in ~/.local/state/delve/agents/, like 1764170000). User-only,
not agents': refused when started by one.
  delve runs [RUN]
      Every run on this library, newest first, with what it added and
      what still waits; with RUN, its pages, labels, links and files.
  delve runs RUN --steps
      The run's steps (tool calls) by kind, from its log: research,
      reading, writing (by delve command), report. Each step re-sends the
      whole conversation, so this is what drives a run's cost.
  delve runs RUN --debrief [--stop N]
      The run's debrief, as the window grades it, in few words: one line
      per stop (its number, title, label and how its sources were read),
      then the fixes and what was left open. The closing answer is only
      counted. --stop N prints stop N in full: the why list, the agent's
      note, its follow-ups and the page's source lines; --stop 0 prints
      the closing answer. For a finished run.
  delve runs RUN --debrief --counterevidence [--dir FOLDER]
      Opposing saved notes from a finished run's own copies in after/
      (never live pages, other runs or original sources), with cruxes,
      settles lines, recorded source read levels and access gaps.
  delve runs RUN --debrief --claim-changes [--dir FOLDER]
      Claims a finished run edited: each one's first saved copy (before/)
      beside its last (after/), with id, titles, when and where, each
      copy's sources and the changed words quoted from both, in a little
      shared context. New pages, pages marked as edited by someone else
      during the run, unavailable copies and unchanged bodies are listed,
      not compared. It shows edits; it never says which copy is right.
  Keep all and Put back all are done in the window only, on the run's
  card (coming with step 2's window work); `delve keep` and `delve
  putback` say so.
  delve runs RUN --wait
      Wait until the run ends, then print its steps (as --steps) and how
      it ended. Exits 0 when it finished cleanly, 1 otherwise.
"
    };
}
