//! Made-up agent cards for shots and tests (`shot --card`, `shot --busy`):
//! nothing runs and nothing is written.

use super::*;

impl Scene {
    /// `shot --card WHAT`: a made-up card (and record) on the board, for a
    /// picture. Nothing runs and nothing is written.
    pub fn fake_card(&mut self, what: &str) -> Result<(), String> {
        let (mode, state) = what.split_once('-').ok_or(format!("--card needs expand-, ask- or agent- then running or done, not '{what}'"))?;
        let focus = self.focus.clone();
        let title = self.thought().title.clone();
        let mode = match mode {
            "expand" => agents::RunMode::Expand,
            "ask" => agents::RunMode::Ask { question: "Did the early church read this as one God?".into() },
            "agent" => agents::RunMode::Free,
            _ => return Err(format!("--card needs expand, ask or agent, not '{mode}'")),
        };
        let running = match state {
            "running" => true,
            "done" => false,
            _ => return Err(format!("--card needs running or done, not '{state}'")),
        };
        let now = agents::now();
        let id = format!("shot-{}-{}", self.board.agents.cards.len(), what);
        // The pages it "made": the centre's first children, so the card has names.
        let pages: Vec<String> = self.neighbours.children.iter().take(3).map(|n| n.id.clone()).collect();
        let request = match &mode {
            agents::RunMode::Ask { question } => question.clone(),
            agents::RunMode::Expand => format!("Expand \"{title}\""),
            agents::RunMode::Free => "Find who first argued this and add them".into(),
            agents::RunMode::Garden => agents::GARDEN_REQUEST.into(),
            agents::RunMode::Hunt => format!("Hunt \"{title}\""),
        };
        // Made-up, but only models that may run it: Opus, or Sonnet for an Ask.
        let model = Some(if matches!(mode, agents::RunMode::Ask { .. }) { "claude/claude-sonnet-5-5" } else { "claude/claude-opus-5-5" }.to_string());
        let card = agents::Card {
            id: id.clone(),
            mode: mode.clone(),
            model: model.clone(),
            request: request.clone(),
            focus: focus.clone(),
            started: now.saturating_sub(if running { 252 } else { 410 }),
            ended: (!running).then_some(now),
            state: if running { State::Running } else { State::Done },
            doing: "reading \"The Early Church\" (Chadwick, ch. 2)".into(),
            added: if running { Vec::new() } else { pages.clone() },
            touched: Vec::new(),
            summary: (!running).then(|| "Added 3 pages".into()),
            // Made up: a done run's figure as Claude Code gives it.
            cost: (!running).then_some(crate::cost::Usage { input: 66, output: 24_284, cache_read: 1_340_640, cache_write: 59_096, cost: Some(1.1723805) }),
        };
        self.board.agents.cards.insert(0, card);
        if !running && mode != agents::RunMode::Free {
            let files = pages
                .iter()
                .map(|p| agents::RunFile { id: p.clone(), path: PathBuf::from(format!("pages/{p}.md")), before: None, after: String::new(), now: agents::FileNow::Stands, only_kept: false })
                .collect();
            let labels = pages.iter().take(2).map(|p| agents::RunLabel { page: p.clone(), other: Some(focus.clone()), label: Label::Documented, waiting: true }).collect();
            let record = Record { run: id.clone(), mode, model, request, focus, focus_title: title, started: now.saturating_sub(410), ended: Some(now), running: false, pages, changed: Vec::new(), labels, links: Vec::new(), files };
            self.board.records.insert(id, record);
        }
        self.relayout();
        Ok(())
    }

    /// `shot --busy`: the user's board on a busy day (retro Nov 29 2026): three
    /// finished runs with their labels waiting, and an agent running.
    /// Made up; nothing runs and nothing is written.
    pub fn shot_busy(&mut self) -> Result<(), String> {
        // The newest first on the board: the agent at work, over the three done.
        for card in ["expand-done", "ask-done", "expand-done", "agent-running"] {
            self.fake_card(card)?;
        }
        Ok(())
    }
}
