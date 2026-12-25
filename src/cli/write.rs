//! The commands that write or run agents (refactor 3a, Dec 3 2026: out of
//! `main.rs`): the writing commands (`change`), `report`, the runs
//! (`run_command`: runs, keep, putback, expand, ask, run, garden) and
//! `chat`.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{agent_log, read_stdin, tell_agent_log, Options};
use crate::{agents, debrief, graph, health, models, navigator, page, report, sync, write};

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! looked_usage {
    () => {
        "  delve looked TEXT\n\
            In a hunt run only: append (or update this run's) dated search note\n\
            `Looked Mon D YYYY: TEXT` as the last paragraph on the hunt's hunch.\n\
            Refused outside a hunt, with empty text, on a claim, or on conflicts.\n"
    };
}

/// Outside runs may have just a log, so the normal agent check alone cannot
/// protect them. Page and file commands check their own changes in detail.
pub fn check_logged_command(options: &Options) -> Result<(), String> {
    use super::Command;
    if let (Some(report), Some(_)) = (options.offline_report(), agent_log()) {
        return Err(format!("'runs --debrief {}' is user-only: an agent's work waits for review", report.flag()));
    }
    match options.group() {
        Command::Ingest | Command::Import if options.dry_run => Ok(()),
        Command::Runs if options.command == "runs" => Ok(()),
        Command::Init | Command::Import | Command::Runs | Command::Chat | Command::Ingest | Command::Shot | Command::Open | Command::Local => check_user_only(&options.command),
        Command::Pdf if super::pdf::read_only_may(true, options).is_err() => check_user_only("pdf"),
        Command::Write | Command::Home | Command::Files | Command::Report | Command::Pdf | Command::Web
        | Command::Scan | Command::Find | Command::Roots | Command::Health | Command::Show | Command::Cost
        | Command::Models | Command::Actions | Command::Layout | Command::Plugins | Command::Schema
        | Command::ToRead | Command::Hunches | Command::Context | Command::Relies => Ok(()),
    }
}

pub fn check_user_only(command: &str) -> Result<(), String> {
    agents::hunt::check_denied(agent_log().as_deref(), command)
}

/// The writing commands: one change to the pages, said on one line.
///
/// This is how agents write, so what it writes is marked as an agent's
/// (`write::for_review`): pages it makes say `from: agent`, labels it sets
/// say `agent: LABEL`, and long pages can't be changed. Accepting and
/// archiving are only done in the window; confirming is the user's.
pub fn change(options: &Options) -> Result<bool, String> {
    if options.command == "confirm" && std::env::var_os("DELVE_AGENT").is_some() {
        return Err("confirming a label is user-only: an agent's label waits for review".into());
    }
    let log = agent_log();
    if options.command == "confirm" && options.merge {
        agents::hunt::check_denied(log.as_deref(), "confirm --merge")?;
        // the user's write, not an agent's: the merge moves sources and links
        // and archives the page that goes (`write::confirm_merge`).
        let graph = graph::load(&options.dir);
        let change = write::confirm_merge(&options.dir, &graph, &options.words[0])?;
        println!("{}", change.what);
        return Ok(true);
    }
    write::for_review();
    let under_agent = std::env::var_os("DELVE_AGENT").is_some();
    if options.command == "page" {
        // A whole page from a here-document: checked in a scratch copy (in
        // the run's folder, under an agent), then written (`page.rs`).
        let text = read_stdin("the page")?;
        let scratch = log.as_deref().and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
        print!("{}", page::run(&options.dir, &text, under_agent, log.as_deref(), &scratch)?);
        return Ok(true);
    }
    let text = if options.command == "body" { Some(read_stdin("the text")?) } else { None };
    let call = page::Call { command: options.command.clone(), words: options.words.clone(), link: options.link.clone(), read: options.read.clone(), text, influence: options.influence.clone(), tie: options.tie.clone() };
    let done = page::apply_in(&options.dir, &call, under_agent, log.as_deref())?;
    tell_agent_log(&done.change, done.added.as_deref());
    println!("{}", done.said);
    Ok(true)
}

/// `delve report …`: one line of an agent's report, in its run's folder
/// (beside `$DELVE_AGENT_LOG`). Refused outside a run. With no words, the
/// lines come on stdin (a here-document), checked together and written
/// together.
pub fn report_command(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let log = agent_log();
    let said = match &log {
        Some(log) if options.words.is_empty() => report::run_lines(&graph, &read_stdin("the report")?, Some(log))?,
        _ => report::run(&graph, &options.words, log.as_deref())?,
    };
    println!("{said}");
    Ok(true)
}

/// `--model NAME` for `delve expand` and `delve ask`: the model, refused
/// in words when it can't be held to the mode's limits.
pub(super) fn run_model(options: &Options, mode: models::Mode) -> Result<models::ModelId, String> {
    let registry = models::ModelRegistry::load();
    let model = match &options.model {
        Some(name) => models::ModelId::parse_for_with_registry(name, mode, &registry)?,
        None => models::ModelId::research(),
    };
    match models::refusal_for_model(&model, mode, &registry) {
        Some(why) => Err(why),
        None => Ok(model),
    }
}

/// The commands about one agent run: `runs`, `keep`, `putback`, and the
/// dry runs of `expand` and `ask`. User's: `agent_may` refuses them under
/// an agent, and keeping and putting back refuse too.
pub fn run_command(options: &Options) -> Result<bool, String> {
    let w = &options.words;
    // The offline reports read only the run's own copies: before the live
    // library loads or any run is polled.
    use super::runs_report::Debrief;
    let offline = match options.offline_report() {
        Some(Debrief::Counterevidence) => Some(delve::counterevidence::report_for_run(&agents::default_root(), &options.dir, &w[0])),
        Some(Debrief::ClaimChanges) => Some(delve::claim_changes::report_for_run(&agents::default_root(), &options.dir, &w[0])),
        _ => None,
    };
    if let Some(text) = offline {
        print!("{}", text?);
        return Ok(true);
    }
    let graph = graph::load(&options.dir);
    // Absolute, as the window has it: a run's request.json names this
    // folder, and the window only shows runs on its own.
    let dir = std::fs::canonicalize(&options.dir).unwrap_or_else(|_| options.dir.clone());
    let mut agents = agents::Agents::new(agents::default_root(), dir.clone());
    match options.command.as_str() {
        "runs" if options.wait => {
            let card = agents.wait(&w[0], Duration::from_secs(1))?;
            match agents::count_steps(&agents.folder(&w[0])?) {
                Ok(steps) => print!("{}", steps.describe(&w[0])),
                Err(why) => println!("Run {}: no steps to count ({why})", w[0]),
            }
            let (clean, said) = match &card.state {
                agents::State::Done => (true, "It finished.".to_string()),
                agents::State::Failed(why) => (false, format!("It failed: {why}")),
                agents::State::Stopped => (false, "It was stopped.".to_string()),
                agents::State::Running => (false, "It's still running.".to_string()),
            };
            println!("{said}");
            return Ok(clean);
        }
        "runs" if w.is_empty() => {
            let records = agents.records();
            if records.is_empty() {
                println!("No agent runs on this library yet.");
            }
            for r in records {
                println!("{}", run_line(&r));
            }
        }
        "run" if w[0] == "start" => {
            let focus = w.get(2).cloned().unwrap_or_default();
            let focus_title = match focus.as_str() {
                "" => String::new(),
                id => graph.get(id).map(|t| t.title.clone()).ok_or(format!("there is no page '{id}' to start from"))?,
            };
            let model = options.model.clone().unwrap_or_else(|| "outside".into());
            let started = options.started.unwrap_or_else(agents::now);
            let (run, folder) = agents.start_outside(&w[1], &focus, &focus_title, &model, started)?;
            let log = folder.join("written.log");
            println!("Started run {run} (outside Delve): \"{}\".", w[1].split_whitespace().collect::<Vec<_>>().join(" "));
            println!("Put this in front of every delve command the run makes (each shell starts fresh):");
            println!("  export DELVE_AGENT_LOG={}", log.display());
            println!("Then its pages, labels and `delve report` lines are this run's. {}", agents::cap_words());
            println!("End it with:");
            println!("  delve run finish {run} <<'EOF'\n  (the closing report: the debrief's first stop)\n  EOF");
        }
        "run" => {
            agents.finish_outside(&w[1], &read_stdin("the closing report")?)?;
            let record = agents.record(&w[1])?;
            println!("Finished run {}: {}. Its debrief is in Delve's run log (Ctrl+H).", w[1], record.summary());
        }
        "runs" if options.run_report.is_some() => print!("{}", debrief_command(&graph, &mut agents, &w[0], options.stop)?),
        "runs" if options.steps => print!("{}", agents::count_steps(&agents.folder(&w[0])?)?.describe(&w[0])),
        "runs" => print!("{}", describe_record(&graph, &agents.record(&w[0])?)),
        // Window only, like accept and archive: no
        // session or script can keep or put back a run for him.
        "keep" => return Err("keeping a run is user-only, in the window (Keep all on the run's card in Delve)".into()),
        "putback" => return Err("putting back a run is user-only, in the window (Put back all on the run's card in Delve)".into()),
        "garden" => {
            if !options.dry_run && !options.start {
                return Err("garden needs --dry-run (prints what it would run) or --start (starts it, and spends money at list price)".into());
            }
            let model = run_model(options, agents::RunMode::Garden.lock())?;
            let brief = garden_brief(&graph, &options.dir);
            if options.dry_run {
                print!("{}", agents::dry_run_garden(&dir, &brief, &model)?);
                return Ok(true);
            }
            agents.poll();
            let run = agents.start_garden_on(&model, &brief)?;
            println!("Started the gardener {run} on the library ({}).", model.name());
            println!("Folder: {}", agents::default_root().join(&run).display());
            println!("It runs on after this; an open Delve shows it on its board. `delve runs {run} --wait` waits for it.");
        }
        command => {
            let id = &w[0];
            let title = graph.get(id).map(|t| t.title.clone()).ok_or(format!("there is no thought '{id}'"))?;
            if !options.dry_run && !options.start {
                return Err(format!("{command} needs --dry-run (prints what it would run) or --start (starts it, and spends money at list price); in the window, Ctrl+Shift+E for Expand, ? for Ask"));
            }
            let mode = if command == "expand" { agents::RunMode::Expand } else { agents::RunMode::Ask { question: w[1].clone() } };
            let model = run_model(options, mode.lock())?;
            if options.dry_run {
                print!("{}", agents::dry_run(&options.dir, mode, "", id, &title, &model)?);
                return Ok(true);
            }
            // The window's own start: the same folder, lock, limit and
            // 3 at once, counted from the runs there now.
            agents.poll();
            let run = match &mode {
                agents::RunMode::Ask { question } => agents.start_ask_on(&model, question, id, &title)?,
                agents::RunMode::Expand => agents.start_expand_on(&model, id, &title)?,
                agents::RunMode::Hunt => return Err("a hunt can't be started yet".into()),
                agents::RunMode::Free | agents::RunMode::Garden => unreachable!("expand or ask command"),
            };
            println!("Started {} {run} on \"{title}\" ({}).", mode.name(), model.name());
            println!("Folder: {}", agents::default_root().join(&run).display());
            println!("It runs on after this; an open Delve shows it on its board. `delve runs {run} --wait` waits for it.");
        }
    }
    Ok(true)
}

/// What the gardener's message carries: the health report's lines, with
/// fuller lists (`Health::garden_lines`).
pub(super) fn garden_brief(graph: &graph::Graph, dir: &Path) -> String {
    let now = std::time::SystemTime::now();
    let added = sync::pages_added(dir, now - health::WEEK).map(health::first_added);
    health::health(graph, now, added.as_deref()).garden_lines().join("\n")
}

/// `delve runs RUN --debrief [--stop N]`: the debrief the window shows, as
/// text (the same `debrief`, so the grades are the same).
fn debrief_command(graph: &graph::Graph, agents: &mut agents::Agents, run: &str, stop: Option<usize>) -> Result<String, String> {
    let dir = agents.folder(run)?;
    agents.poll();
    let card = agents.history().into_iter().find(|c| c.id == run).ok_or(format!("run {run} is still running: its debrief comes when it ends (delve runs {run} --wait)"))?;
    match stop {
        Some(n) => debrief::stop_text_in(graph, &card, &dir, n),
        None => Ok(debrief::compact_in(graph, &card, &dir)),
    }
}

// ---- delve chat: the Navigator without the window ----

/// How long `delve chat` waits for a reply before it stops the model.
const CHAT_WAIT: Duration = Duration::from_secs(300);

/// `delve chat "MESSAGE" --at ID [--select ID] [--model NAME] [--dry-run]`:
/// one message to the Navigator, as the window would send it. With
/// --dry-run, prints what it would send. Otherwise runs it through
/// `models::start` and prints the reply and the checked map moves (nothing
/// moves: there's no map here). The Navigator writes nothing.
pub fn chat(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let focus = options.id.clone().expect("parse wants --at");
    if graph.get(&focus).is_none() {
        return Err(format!("there is no page '{focus}'"));
    }
    if let Some(selected) = options.select.as_deref().filter(|id| graph.get(id).is_none()) {
        return Err(format!("there is no page '{selected}' to select"));
    }
    let registry = models::ModelRegistry::load();
    let model = match options.model.as_deref() {
        Some(name) => models::ModelId::parse_for_with_registry(name, models::Mode::Chat, &registry)?,
        None => navigator::default_model(),
    };
    let mut chat = navigator::Chat::with_model(options.dir.clone(), model.clone());
    let call = chat.send(&options.words[0], &graph, &focus, options.select.as_deref(), &[]);
    if options.dry_run {
        print!("{}", describe_call_with_registry(&call, &model, &registry));
        return Ok(true);
    }
    crate::app::platform::ignore_sigpipe();
    if let Some(why) = models::refusal_for_model(&model, models::Mode::Chat, &registry) {
        return Err(why);
    }
    let mut running = models::start_with_registry(call, &model, &registry)?;
    let started = Instant::now();
    let mut events = Vec::new();
    loop {
        let new = running.poll();
        let done = new.iter().any(|e| matches!(e, models::Event::Done { .. } | models::Event::Error(_)));
        events.extend(new);
        if done {
            break;
        }
        if started.elapsed() > CHAT_WAIT {
            running.stop();
            events.push(models::Event::Error(format!("no reply after {} s", CHAT_WAIT.as_secs())));
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let reply = chat.receive(&events, &graph, &focus);
    print!("{}", describe_reply(&chat, &reply, &graph));
    Ok(true)
}

/// What `delve chat --dry-run` prints: who it goes to, and the call's parts.
#[cfg(test)]
pub(super) fn describe_call(call: &models::Call, model: &models::ModelId) -> String {
    describe_call_with_registry(call, model, &models::ModelRegistry::default())
}

fn describe_call_with_registry(call: &models::Call, model: &models::ModelId, registry: &models::ModelRegistry) -> String {
    let mut out = format!("Model: {}\n", model.name());
    if model.backend == models::Backend::Custom {
        if let Some(backend) = registry.get(model.backend_word()) {
            match backend.kind {
                models::CustomBackendKind::OpenAi | models::CustomBackendKind::Ollama => {
                    if let Some(url) = backend.chat_completions_url() {
                        out.push_str(&format!("Endpoint: {url}\n"));
                    }
                    if let Some(env_name) = &backend.api_key_env {
                        let state = if backend.api_key_set() == Some(true) { "set" } else { "unset" };
                        out.push_str(&format!("Auth: env {env_name} ({state})\n"));
                    }
                }
                models::CustomBackendKind::Cli => {
                    if let Ok(argv) = models::cli_adapter::resolved_argv(backend, model) {
                        out.push_str(&format!("Argv: {:?}\n", argv));
                    }
                }
            }
        }
    }
    out.push_str(&format!("\n--- instructions ---\n{}\n\n--- page context ---\n{}\n--- chat ---\n", call.instructions, call.context));
    for turn in &call.transcript {
        out.push_str(&format!("{}: {}\n", who_name(&turn.who), turn.text));
    }
    out
}

fn who_name(who: &models::Who) -> String {
    match who {
        models::Who::User => "You".into(),
        models::Who::Model(model) => model.name(),
        models::Who::Note => "Delve".into(),
    }
}

/// The reply as `delve chat` prints it: the model's turn, the moves Delve
/// would play, and its notes.
pub(super) fn describe_reply(chat: &navigator::Chat, reply: &navigator::Reply, graph: &graph::Graph) -> String {
    let mut out = String::new();
    if let Some(turn) = chat.turns.iter().rev().find(|t| matches!(t.who, models::Who::Model(_))) {
        out.push_str(&format!("{}:\n{}\n", who_name(&turn.who), turn.text));
    }
    let title = |id: &str| graph.get(id).map_or(id.to_string(), |t| t.title.clone());
    for action in &reply.actions {
        out.push_str(&match action {
            navigator::Action::Go(id) => format!("→ GO {id} (\"{}\")\n", title(id)),
            navigator::Action::Select(id) => format!("→ SELECT {id} (\"{}\")\n", title(id)),
            navigator::Action::Find(text) => format!("→ FIND {text}\n"),
        });
    }
    if let Some(run) = &reply.run {
        let ask = run.question.as_ref().map(|q| format!(" \"{q}\"")).unwrap_or_default();
        let kind = if run.question.is_some() { "ASK" } else { "EXPAND" };
        out.push_str(&format!("→ {kind} {} (\"{}\"){ask}, proposed: the window's run card starts it (Ctrl+Y)\n", run.page, title(&run.page)));
    }
    for note in &reply.notes {
        out.push_str(&format!("Delve: {note}\n"));
    }
    out
}

/// One line of `delve runs`.
pub(super) fn run_line(r: &agents::Record) -> String {
    format!("{}  {:<6}  {}  ({})", r.run, r.mode.name(), summary_with_time(r), r.request)
}

fn summary_with_time(r: &agents::Record) -> String {
    match r.took() {
        Some(took) => format!("{} · {took}", r.summary()),
        None => r.summary(),
    }
}

/// A run's record as text, for `delve runs RUN`.
pub(super) fn describe_record(graph: &graph::Graph, r: &agents::Record) -> String {
    let title = |id: &str| graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
    let mut out = format!("{} {}: {}\n{}\n", r.mode.name(), r.run, r.request, summary_with_time(r));
    if let agents::RunMode::Ask { question } = &r.mode {
        out.push_str(&format!("Asked: {question}\n"));
    }
    for id in &r.pages {
        out.push_str(&format!("  made     {} [{id}]\n", title(id)));
    }
    for id in &r.changed {
        out.push_str(&format!("  changed  {} [{id}]\n", title(id)));
    }
    for l in &r.links {
        out.push_str(&format!("  link     {} → {} (its {}, written in {})\n", l.page, l.other, l.role.word(), l.page));
    }
    for l in &r.labels {
        let on = l.other.as_ref().map(|o| format!("{} → {o}", l.page)).unwrap_or_else(|| l.page.clone());
        out.push_str(&format!("  label    {on}: {} ({})\n", l.label.word(), if l.waiting { "waiting" } else { "no longer waiting" }));
    }
    for f in &r.files {
        let now = match f.now {
            agents::FileNow::Stands => "as the run left it",
            agents::FileNow::Changed => "changed since",
            agents::FileNow::During => "as the run left it, but someone else wrote it during the run too",
            agents::FileNow::Gone => "gone",
        };
        out.push_str(&format!("  file     {}: {now}\n", f.path.display()));
    }
    out
}
