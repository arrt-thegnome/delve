//! Shot fixtures: `delve shot --answer`, `--debrief` and `--reply` set a
//! made-up finished run and its debrief up for a picture. Nothing runs
//! and nothing is written.

use super::*;

impl Scene {
    /// `delve shot --answer WHAT`: a made-up finished card on the board with
    /// its debrief open at the answer. agent: a `/` question answered in
    /// words, with links; expand: an Expand's report and the pages it
    /// wrote; failed: a run that stopped with an error. Nothing runs and
    /// nothing is written.
    pub fn shot_answer(&mut self, what: &str) -> Result<(), String> {
        let card = self.shot_card_for(what)?;
        self.board.agents.cards.insert(0, card.clone());
        self.relayout();
        if !self.open_debrief(card, Instant::now()) {
            return Err("--answer: the debrief didn't open".into());
        }
        Ok(())
    }

    /// A made-up finished card (`--answer`, `--debrief`).
    fn shot_card_for(&self, what: &str) -> Result<Card, String> {
        let title = self.thought().title.clone();
        let children: Vec<(String, String)> = self.neighbours.children.iter().take(3).filter_map(|n| self.graph.get(&n.id)).map(|p| (p.id.clone(), p.title.clone())).collect();
        let first = children.first().map(|(_, t)| t.clone()).ok_or("--answer and --debrief need a page with children (try --focus topic-faith)")?;
        let second = children.get(1).map(|(_, t)| t.clone()).unwrap_or_else(|| first.clone());
        let now = crate::agents::now();
        let (mode, request, state, summary, added) = match what {
            "agent" => (
                RunMode::Free,
                format!("Which of the pages under \"{title}\" rests on the weakest evidence, and what would settle it?"),
                State::Done,
                format!(
                    "Short answer: **[[{second}]]** is the weakest. It has one source, and that source is a later summary, not a primary document.\n\n\
                     ## Why\n\
                     - **[[{first}]]** cites the original text directly, with page numbers, so it holds up.\n\
                     - **[[{second}]]** leans on a secondary account written decades later. Nothing in it quotes the people involved.\n\
                     - Its label is still the agent's, not yours, so nobody has checked it yet.\n\n\
                     ## What would settle it\n\
                     1. The minutes or letters from the time, if they survive.\n\
                     2. A second, independent account that agrees on the facts.\n\n\
                     I changed no pages. If you want, start an `Ask` on [[{second}]] and it will look for both."
                ),
                Vec::new(),
            ),
            "expand" => (
                RunMode::Expand,
                String::new(),
                State::Done,
                format!(
                    "Added 3 pages around \"{title}\" and linked one that was already there.\n\n\
                     - **[[{first}]]**: a child, sourced to the original text.\n\
                     - **[[{second}]]**: a child, for it; one source only, so it's marked DISPUTED.\n\n\
                     I found nothing I could source against it. Two labels wait for you (Ctrl+R)."
                ),
                children.iter().map(|(id, _)| id.clone()).collect(),
            ),
            "failed" => (
                RunMode::Ask { question: format!("Who first argued \"{title}\"?") },
                format!("Who first argued \"{title}\"?"),
                State::Failed("Claude Code stopped: the usage limit for this login was reached. It resets at 9 pm.\n\nWhat it proposed before that stays on the map.".into()),
                String::new(),
                Vec::new(),
            ),
            other => return Err(format!("--answer takes agent, expand or failed, not '{other}'")),
        };
        let model = Some(if matches!(mode, RunMode::Ask { .. }) { "claude/claude-sonnet-5-5" } else { "claude/claude-opus-5-5" }.to_string());
        Ok(Card {
            id: format!("shot-answer-{what}"),
            mode,
            model,
            request,
            focus: self.focus.clone(),
            started: now.saturating_sub(380),
            ended: Some(now),
            state,
            doing: "Looking through the map".into(),
            added,
            touched: Vec::new(),
            summary: (!summary.is_empty()).then_some(summary),
            // Made up, as Claude Code gives it.
            cost: Some(crate::cost::Usage { input: 41, output: 9_812, cache_read: 512_300, cache_write: 31_550, cost: Some(if what == "failed" { 0.3104 } else { 0.8417 }) }),
        })
    }

    /// `delve shot --debrief STOP`: a made-up Expand's debrief, built by hand
    /// (a Strong, a Weak and a Follow up page from the centre's children, a
    /// fix about the centre, two follow-ups about no page), open at STOP:
    /// answer, strong, weak, refused (the Weak stop with a refused line too),
    /// followup, fix, open, or a number. The map moves
    /// to the stop's page, settled. Nothing runs and nothing is written.
    /// `STOP+STEP…` goes on from there (`shot_debrief_step`).
    pub fn shot_debrief(&mut self, what: &str, now: Instant) -> Result<(), String> {
        use crate::debrief::{Fix, FollowUp, Stop as Page};
        if let Some((stop, steps)) = what.split_once('+') {
            let outside = self.focus.clone();
            self.shot_debrief(stop, now)?;
            return steps.split('+').try_for_each(|step| self.shot_debrief_step(step, &outside, now));
        }
        if let Some(id) = what.strip_prefix("page:") {
            return self.shot_debrief_on(id, now);
        }
        if let Some(run) = what.strip_prefix("run:") {
            return self.shot_debrief_run(run, now);
        }
        let card = self.shot_card_for("expand")?;
        let pages: Vec<(String, String)> = card.added.iter().filter_map(|id| self.graph.get(id)).map(|p| (p.id.clone(), p.title.clone())).collect();
        if pages.len() < 3 {
            return Err("--debrief needs a page with 3 children (try --focus topic-faith)".into());
        }
        let page = |k: usize, grade: Grade, note: &str, why: &[&str], followups: &[&str], refused: &[&str]| Page {
            id: pages[k].0.clone(),
            title: pages[k].1.clone(),
            note: (!note.is_empty()).then(|| note.to_string()),
            grade,
            why: why.iter().map(|w| w.to_string()).collect(),
            followups: followups.iter().map(|f| f.to_string()).collect(),
            refused: refused.iter().map(|f| f.to_string()).collect(),
            reads: Vec::new(),
        };
        // `refused`: the Weak stop also carries a refused line (step 7.7a),
        // as `debrief.rs` words it; `shot.rs` then scrolls the card to it.
        let refused = "Refused (no record found): a link from the centre to the 1944 translation. No record the translators read the council's acts.";
        let weak_refused: &[&str] = if what == "refused" { &[refused] } else { &[] };
        let debrief = Debrief {
            answer: card.summary.clone().unwrap_or_default(),
            stops: vec![
                page(0, Grade::Strong, "The original text, quoted with page numbers: the claim rests on it directly, and it's where the other pages here start.", &["DOCUMENTED, yours", "source 1 read in full: a primary (the original text)", "2 sources agree"], &[], &[]),
                page(1, Grade::Weak, "It argues for the centre, but only through a summary written decades later; nobody involved is quoted.", &["one source only", "source 1 read: summary (search results only)", "agent says DISPUTED"], &["Find the 1971 original and check the quotes against it."], weak_refused),
                page(2, Grade::FollowUp, "", &["an open question this run made"], &["Was the council's record kept, and where?", "Ask a historian of the period which translation to trust."], &[]),
            ],
            fixes: vec![Fix { id: self.focus.clone(), title: self.thought().title.clone(), note: "Its text says the creed's Greek wasn't found; it's in the Council's acts (Tanner, Decrees, 1990, p. 5). Add it as a source.".into() }],
            followups: vec![FollowUp::open("The Greek text of the creed: I couldn't reach a scan of the oldest copy."), FollowUp::open("Check whether the 1944 translation matches the Greek on the key word.")],
            // Made up: the run linked its three pages under the centre (a
            // page that was there), so their stops light those links.
            links: crate::debrief::RunLinks {
                centre: self.focus.clone(),
                made: pages[..3].iter().map(|(id, _)| if *id < self.focus { (id.clone(), self.focus.clone()) } else { (self.focus.clone(), id.clone()) }).collect(),
                pages: pages[..3].iter().map(|(id, _)| id.clone()).collect(),
                copied: true,
                ..Default::default()
            },
        };
        // Fresh from the run, the pages wait for the user (in memory only;
        // nothing is written).
        for (id, _) in &pages[..3] {
            if let Some(page) = self.graph.thoughts.get_mut(id) {
                page.proposed = true;
            }
        }
        self.board.agents.cards.insert(0, card.clone());
        self.relayout();
        // Opened (and moved) a second back, so the zoom has landed.
        let then = now - std::time::Duration::from_secs(1);
        if !self.open_debrief_with(card, debrief, then) {
            return Err("--debrief: it didn't open".into());
        }
        let at = match what {
            "answer" => 0,
            "strong" => 1,
            "weak" | "refused" => 2,
            "followup" => 3,
            "fix" => 4,
            "open" => 5,
            n => n.parse().map_err(|_| format!("--debrief takes answer, strong, weak, refused, followup, fix, open or a number, not '{n}'"))?,
        };
        self.debrief_at(at, then);
        Ok(())
    }

    /// One step on from a stop: `preview` (the page the shot was focused
    /// on, outside the run), `decide` (what K says where it's refused),
    /// `back` (Esc in the preview), `list` (a narrow window's list), `long`
    /// (24 more left open, so the left side scrolls), `end` and `changed`
    /// (`shot_debrief_drawn`).
    fn shot_debrief_step(&mut self, step: &str, outside: &str, now: Instant) -> Result<(), String> {
        let then = now - std::time::Duration::from_secs(1);
        match step {
            "preview" => {
                self.go(outside, then, true);
                if self.previewing().is_none() {
                    return Err(format!("--debrief +preview: '{outside}' is the stop's own page or one of the run's (pick another --focus)"));
                }
            }
            "decide" => {
                let why = self.covered_refused().ok_or("--debrief +decide goes after +preview or +list")?;
                self.say(why, false);
            }
            "back" => self.debrief_return(then),
            "list" => self.debrief_list(true),
            // The review's end, with every stop visited.
            "finish" => {
                if let Some(pane) = self.debrief.as_mut() {
                    pane.visited.fill(true);
                }
                self.debrief_end(then);
            }
            "long" => {
                let pane = self.debrief.as_mut().ok_or("--debrief +long: no debrief is open")?;
                let left = (1..=24).map(|n| crate::debrief::FollowUp::open(format!("Archive box {n}: is the council's letter in it, and does its wording match the copy everyone quotes?")));
                pane.debrief.followups.extend(left);
                pane.visited.resize(pane.stops().len(), false);
            }
            // (After a first frame: `shot_debrief_drawn`.)
            "end" | "changed" | "tab" | "back-tab" => {}
            other => return Err(format!("--debrief STOP+STEP takes preview, decide, back, list, long, finish, end, changed, tab or back-tab, not '{other}'")),
        }
        Ok(())
    }

    /// The steps that need the stop drawn first: `end` (scrolled to its last
    /// line), `changed` (its page changed on disk since, in memory only), and
    /// `tab` and `back-tab` (the ring one on, or one back).
    pub fn shot_debrief_drawn(&mut self, what: &str) -> Result<(), String> {
        for step in what.split('+').skip(1) {
            match step {
                "end" => self.debrief_scroll(f32::MAX),
                "tab" => self.focus_step(1),
                "back-tab" => self.focus_step(-1),
                "changed" => {
                    let id = self.stop_page().map_err(|why| format!("--debrief +changed: {why}"))?;
                    if let Some(p) = self.graph.thoughts.get_mut(&id) {
                        p.body.push_str("\nA sentence added since.\n");
                    }
                    self.target_reloaded();
                    self.target_entered();
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// `--debrief run:RUN:N`: a real finished run's debrief (read from its
    /// folder under the agents' state, as `delve runs RUN --debrief` reads
    /// it) open at stop N, the map on its page. Writes no page; polling the
    /// runs may mark a run folder committed, as the window does.
    fn shot_debrief_run(&mut self, what: &str, now: Instant) -> Result<(), String> {
        let (run, at) = match what.split_once(':') {
            Some((run, n)) => (run, n.parse::<usize>().map_err(|_| format!("--debrief run:RUN:N takes a stop number, not '{n}'"))?),
            None => (what, 0),
        };
        let mut agents = crate::agents::Agents::new(crate::agents::default_root(), self.dir.clone());
        let dir = agents.folder(run)?;
        agents.poll();
        let card = agents.history().into_iter().find(|c| c.id == run).ok_or(format!("--debrief run:{run}: it's still running, or has no card"))?;
        let debrief = crate::debrief::debrief_in(&self.graph, &card, &dir);
        // On the board once (it may be there already), with its record, as
        // the window's poll reads it: the card's buttons follow it.
        self.board.agents.cards.retain(|c| c.id != card.id);
        self.board.agents.cards.insert(0, card.clone());
        self.refresh_records();
        self.relayout();
        let then = now - std::time::Duration::from_secs(1);
        if !self.open_debrief_with(card, debrief, then) {
            return Err("--debrief: it didn't open".into());
        }
        self.debrief_at(at, then);
        Ok(())
    }

    /// `--debrief page:ID`: a made-up `/` run's debrief with one Weak stop
    /// on ID, with a long note (it scrolls), shown with the map there.
    fn shot_debrief_on(&mut self, id: &str, now: Instant) -> Result<(), String> {
        use crate::debrief::Stop as Page;
        let page = self.graph.get(id).cloned().ok_or(format!("--debrief page:{id}: no page called '{id}'"))?;
        let mut card = self.shot_card_for("agent")?;
        card.added = vec![id.to_string()];
        // A made-up note, long enough to need the card's scroll.
        let note = "The main source, read where it could be reached. ".repeat(2)
            + "\n\nWhat isn't checked is the wording of the second source: only its abstract was read. The page says so in its sources, and the label stays the agent's until you keep it. \
               \n\nThe pages near it lean on this one. Read them side by side before keeping any of them.";
        // Graded as Delve grades it, from the page's file (a follow-up names it).
        let (grade, why) = crate::debrief::grade_alone(&page, true);
        let stop = Page { id: page.id.clone(), title: page.title.clone(), note: Some(note), grade, why, followups: vec!["Read the next line in the Greek, and check the paraphrase against it.".into()], refused: Vec::new(), reads: Vec::new() };
        // Made up: the run linked it under its first parent, from there.
        let parent = self.graph.neighbours(id).parents.first().map(|p| p.id.clone());
        let links = match parent {
            Some(parent) => crate::debrief::RunLinks {
                made: [if *id < *parent { (id.to_string(), parent.clone()) } else { (parent.clone(), id.to_string()) }].into_iter().collect(),
                pages: [id.to_string()].into_iter().collect(),
                centre: parent,
                copied: true,
                ..Default::default()
            },
            None => Default::default(),
        };
        let debrief = Debrief { answer: card.summary.clone().unwrap_or_default(), stops: vec![stop], fixes: Vec::new(), followups: Vec::new(), links };
        // Fresh from the run, it waits for the user (in memory only).
        if let Some(p) = self.graph.thoughts.get_mut(id) {
            p.proposed = true;
        }
        self.board.agents.cards.insert(0, card.clone());
        let then = now - std::time::Duration::from_secs(1);
        if !self.open_debrief_with(card, debrief, then) {
            return Err("--debrief: it didn't open".into());
        }
        self.debrief_at(1, then);
        if self.focus != page.id {
            self.go(&page.id, then, true);
        }
        Ok(())
    }

    /// `--debrief refused`, after a first frame laid the stop out: the card
    /// scrolled so its Refused heading is the top line (the page's text
    /// above it is long). Err when no laid-out line starts with "Refused".
    pub fn shot_debrief_to_refused(&mut self) -> Result<(), String> {
        let pane = self.debrief.as_mut().ok_or("--debrief refused: no debrief is open")?;
        let (_, pieces, _) = pane.drawn.as_ref().ok_or("--debrief refused: the stop wasn't laid out")?;
        let y = pieces
            .iter()
            .find(|p| p.lines.first().is_some_and(|l| l.text.starts_with("Refused")))
            .map(|p| p.y)
            .ok_or("--debrief refused: no Refused heading on the stop")?;
        pane.scroll = (y - 8.0).clamp(0.0, pane.scroll_max);
        Ok(())
    }

    /// `delve shot --debrief STOP --reply`: R pressed at the stop (the chat
    /// opens beside it with the debrief loaded), then a made-up question
    /// and answer in it. Nothing is called: the scene is dry.
    pub fn shot_reply(&mut self, now: Instant) -> Result<(), String> {
        use crate::models::Event;
        self.dry.get_or_insert_with(crate::scene::Dry::default);
        self.shot_sign_ins();
        self.debrief_reply();
        if !self.chat_loaded() {
            return Err("--reply: the chat didn't load the debrief".into());
        }
        if let Some(pane) = self.chat.as_mut() {
            pane.input.set_text("Is one source enough to keep this?");
        }
        self.chat_send();
        let answer = "Not on its own: the one source was read as a summary, so the label is still the agent's guess. What would settle it is the original it summarises.\n\n- **Keep** only the parts the summary quotes directly.\n- A `/` run could look for the original and read it in full.".to_string();
        self.chat_feed(vec![Event::Step("delve show".into()), Event::Text(answer), Event::Done { model: "claude/claude-sonnet-5-5".into() }], now);
        Ok(())
    }
}
