//! `delve query QUESTION` (step 10.1b): the pages closest to a question,
//! and a local chat model's answer from them with every cite checked, and
//! (step 10.11a-1) each claim beside the words of the note it cites.
//! Writes nothing but the meaning index (as `near` does); under
//! `DELVE_READ_ONLY` it reads the saved index and still answers.

use std::time::{Duration, Instant};

use delve::graph::{self, Graph};
use delve::local::{self, Chat, ClaimCheck, ClaimChecks, Finding, Found, Passage, Says, Sentence, SideBlock, Source, REACHED};
use serde_json::{json, Value};

use super::{current, took_words, Make, Options};

/// What makes the chat model: Ollama, or a test's fake.
pub type MakeChat<'a> = &'a dyn Fn(&str) -> Result<Box<dyn Chat>, String>;

const EMPTY: &str = "query needs a question, like delve query \"what did Bernays sell?\"";

/// A chat model on the configured endpoint, or why not.
pub fn chat_for(model: &str) -> Result<Box<dyn Chat>, String> {
    let ollama = local::Ollama::new(&local::endpoint(&delve::config::load()), model)?;
    Ok(Box::new(ollama))
}

/// Refuses an empty question, in words (`parse` and `run_in`).
pub fn question(words: &[String]) -> Result<String, String> {
    let q = words.join(" ").trim().to_string();
    if q.is_empty() { Err(EMPTY.into()) } else { Ok(q) }
}

/// The command's lines. `read_only`: the saved index only, never written.
pub fn run_in(options: &Options, read_only: bool, make: Make, make_chat: MakeChat) -> Result<Vec<String>, String> {
    let asked = question(&options.words)?;
    let dir = &options.dir;
    let model = options.model.clone().or_else(|| local::last_model(dir)).unwrap_or_else(|| local::DEFAULT_MODEL.to_string());
    let chat_model = options.local.chat.clone().unwrap_or_else(|| local::DEFAULT_CHAT_MODEL.to_string());
    let started = Instant::now();
    let graph = graph::load(dir);
    let (index, note) = current(dir, &graph, &model, read_only, make)?;
    let embedder = make(&model)?;
    embedder.ready()?;
    eprintln!("Finding pages with {model}…");
    let vector = embedder.embed(&[asked.as_str()])?.pop().ok_or("Ollama gave no vector for the question.")?;
    if vector.len() != index.dims {
        return Err(format!("{model} gave {} numbers for the question where the index has {}: run `delve index --rebuild`.", vector.len(), index.dims));
    }
    let found = local::find(&index, &graph, &vector, options.limit);
    let pages: Vec<Value> = found.iter().map(|f| page_json(&graph, f)).collect();
    if local::nothing(&found) {
        let closest = found.first().and_then(|f| graph.get(&f.page).map(|t| (t, f.score)));
        // Single quotes, so a pasted line keeps $, backticks and quotes.
        let ask = format!("delve ask {} '{}' --start", graph.home_id(), asked.replace('\'', "'\\''"));
        if options.json {
            let closest = closest.map(|(t, score)| json!({ "id": t.id, "title": t.title, "score": round(score) }));
            let mut v = json!({ "question": asked, "dir": dir, "model": model, "chat": chat_model, "nothing": true, "closest": closest, "ask": ask, "pages": pages, "answer": null, "sentences": [], "sources": [], "sides": [], "note": note, "seconds": started.elapsed().as_secs_f64() });
            add_checks(&mut v, &ClaimChecks::default(), None);
            return Ok(vec![pretty(v)?]);
        }
        let near = closest.map(|(t, score)| format!(" (closest: {} ({}), {score:.2})", t.title, t.id)).unwrap_or_default();
        let mut out = vec![format!("The library has nothing on this{near}."), format!("Ask it as a research run: {ask}")];
        out.extend(note);
        return Ok(out);
    }
    let chat = make_chat(&chat_model)?;
    chat.ready()?;
    let chat_model = chat.model().to_string();
    eprintln!("…asking {chat_model} from {} pages…", found.len());
    let prompt = local::prompt(&graph, &asked, &found, local::PAGES_BUDGET);
    let answer = chat.answer(&prompt.system, &prompt.user)?;
    let sent: Vec<String> = found.iter().map(|f| f.page.clone()).collect();
    let sentences = local::check(&answer, &sent, &graph);
    let sources = local::sources(&sentences, &graph);
    let sides = local::sides(&graph, &sent);
    let took = started.elapsed();
    let checking = Instant::now();
    let checks = if options.local.no_check { ClaimChecks::default() } else { checked(&sentences, &prompt.passages, &graph, make_chat) };
    let check_took = checking.elapsed();
    if options.json {
        let mut v = json!({ "question": asked, "dir": dir, "model": model, "chat": chat_model, "nothing": false, "closest": null, "ask": null, "pages": pages, "answer": answer, "sentences": sentences, "sources": sources, "sides": sides, "note": note, "seconds": took.as_secs_f64() });
        add_checks(&mut v, &checks, (!options.local.no_check).then_some(check_took));
        return Ok(vec![pretty(v)?]);
    }
    let mut out: Vec<String> = Vec::new();
    for (n, s) in sentences.iter().enumerate() {
        out.push(sentence_line(s));
        out.extend(checks.checks.iter().filter(|c| c.sentence == n).flat_map(check_lines));
        if checks.read_together.contains(&n) {
            out.push(read_together_line(&checks, n));
        }
    }
    out.push(String::new());
    out.extend(sources_lines(&sources));
    out.extend(sides_lines(&sides));
    out.push(String::new());
    let listed: Vec<String> = found.iter().map(|f| format!("{} {:.2}", f.page, f.score)).collect();
    out.push(format!("Pages sent: {}", listed.join(", ")));
    out.extend(note);
    out.push(format!("Answered by {chat_model} from {} pages ({}).", found.len(), took_words(took)));
    if ran(&checks) {
        let model = local::CHECK_MODEL;
        out.push(format!("Checked by {model}, a local model, against each {REACHED} ({}). It can be wrong: the note's words are there to read. Nothing was saved.", took_words(check_took)));
    }
    Ok(out)
}

/// The line under a sentence no one note backs: "each note" when every
/// note it cites backs part of it, else the ones that do.
fn read_together_line(checks: &ClaimChecks, sentence: usize) -> String {
    let mine: Vec<&ClaimCheck> = checks.checks.iter().filter(|c| c.sentence == sentence).collect();
    let part: Vec<String> = mine.iter().filter(|c| c.finding == Finding::PartlyBacked).map(|c| format!("[{}]", c.id)).collect();
    match part.split_last() {
        Some((last, rest)) if part.len() < mine.len() => format!("  {} and {last} each back part of this: read them together.", rest.join(", ")),
        _ => "  Each note backs part of this: read them together.".into(),
    }
}

/// Each claim checked against the notes it cites, by `CHECK_MODEL` whatever
/// `--chat` names.
fn checked(sentences: &[Sentence], passages: &[Passage], graph: &Graph, chat: MakeChat) -> ClaimChecks {
    let n = local::to_check(sentences);
    if n > 0 {
        eprintln!("…checking {n} cite{} against the notes with {}…", if n == 1 { "" } else { "s" }, local::CHECK_MODEL);
    }
    local::check_claims(sentences, passages, graph, &|| chat(local::CHECK_MODEL))
}

/// True when at least one claim was read beside its note.
fn ran(checks: &ClaimChecks) -> bool {
    checks.checks.iter().any(|c| c.reached.is_some())
}

/// The check's own `--json` fields. `took`: None when it was skipped.
fn add_checks(v: &mut Value, checks: &ClaimChecks, took: Option<Duration>) {
    v["checked"] = json!(ran(checks));
    v["check_model"] = json!(took.map(|_| local::CHECK_MODEL));
    v["check_seconds"] = json!(took.map(|t| t.as_secs_f64()));
    v["findings"] = json!(checks.checks);
    v["read_together"] = json!(checks.read_together);
}

/// A finding on one line with the note's label beside it, then the note's
/// words on each part and the parts the model didn't find there.
fn check_lines(c: &ClaimCheck) -> Vec<String> {
    let mut line = vec![format!("  {}", c.finding.words()), c.note.as_ref().map_or(format!("[{}]", c.id), source_words)];
    line.extend(c.reason.clone());
    line.extend(c.reached.map(str::to_string));
    line.extend(c.sources_read.as_ref().map(|w| if w == "no sources" { "it lists no sources".into() } else { format!("how its sources were read: {w}") }));
    line.extend(c.section.as_ref().map(|s| format!("only its section “{s}” was read")));
    line.extend((c.cut > 0).then(|| format!("cut to fit: its last {} characters weren't read", c.cut)));
    let mut out = vec![line.join(" · ")];
    if c.finding != Finding::NotFound {
        out.extend(c.parts.iter().map(|p| match (&p.quote, p.says) {
            (Some(quote), Says::Opposite) => format!("    on “{}”, the note's words: “{quote}”", p.part),
            (Some(quote), _) => format!("    says: “{quote}”"),
            (None, _) => format!("    not found: {}", p.part),
        }));
    }
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|l| seen.insert(l.clone()));
    out
}

fn pretty(v: Value) -> Result<String, String> {
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

fn round(score: f32) -> f64 {
    (f64::from(score) * 100.0).round() / 100.0
}

fn page_json(graph: &Graph, f: &Found) -> Value {
    let t = graph.get(&f.page);
    json!({ "id": f.page, "title": t.map(|t| t.title.as_str()), "label": t.map(|t| t.label.word()), "score": round(f.score), "heading": f.heading })
}

/// A sentence, then its marks: each cite that isn't a page sent, or the
/// model's own words.
fn sentence_line(s: &Sentence) -> String {
    let mut marks: Vec<String> = s.cites.iter().filter(|c| !c.mark.words().is_empty()).map(|c| format!("[{}: {}]", c.id, c.mark.words())).collect();
    if s.own_words {
        marks.push("(the model's own words)".into());
    }
    if marks.is_empty() { s.text.clone() } else { format!("{}  {}", s.text, marks.join(" ")) }
}

fn source_words(s: &Source) -> String {
    format!("{} [{}] · {}", s.title, s.id, s.words)
}

fn sources_lines(sources: &[Source]) -> Vec<String> {
    if sources.is_empty() {
        return vec!["Sources: no page cited".into()];
    }
    std::iter::once("Sources".to_string()).chain(sources.iter().map(|s| format!("  {}", source_words(s)))).collect()
}

/// The Sides block: each question's For and Against among the pages found,
/// from the map, and how many more each side has.
fn sides_lines(sides: &[SideBlock]) -> Vec<String> {
    if sides.is_empty() {
        return Vec::new();
    }
    let mut out = vec![String::new(), "Sides (from the map, not the model)".to_string()];
    for b in sides {
        out.push(format!("  {} [{}]", b.title, b.question));
        for (side, list) in [("for", &b.for_), ("against", &b.against)] {
            if list.is_empty() {
                out.push(format!("    {side}: none among the pages found"));
            }
            out.extend(list.iter().map(|s| format!("    {side}: {}", source_words(s))));
        }
        out.push(format!("    more in the library: {} for, {} against", b.more_for, b.more_against));
    }
    out
}

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod tests;
