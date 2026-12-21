use super::*;
use crate::debrief::{Fix, FollowUp, Stop as Page};
use crate::scene::side_pane::{pane_shows_for, DebriefState, PaneShows, PaneState};
use crate::models::Who;
use crate::scene::Dry;
use delve_render::shared_gpu::test_gpu;

impl Scene {
    pub(crate) fn review_map_marks(&self) -> (bool, bool, bool) {
        (self.stop_connects().is_some(), !self.run_pages_shown().is_empty(), self.connects_from.is_some())
    }

    /// Check the fill drawn behind the label, excluding the button outline.
    pub(crate) fn review_button_filled(&mut self, gpu: &Gpu, now: Instant, rect: Rect) -> bool {
        let at = [rect.x, rect.y, rect.w, rect.h].map(|x| (x * self.scale).round());
        let fill = self.theme.agent.map(|c| c as f32 / 255.0);
        self.frame(gpu, now).iter().any(|q| q.rect == at && q.shape[1] == 0.0 && q.tint[..3].iter().zip(fill).all(|(a, b)| (a - b).abs() < 0.002))
    }

    /// The actual cap, rather than recomputing eligibility after the frame.
    pub(crate) fn keep_all_drawn_dim(&self) -> bool {
        self.caps.iter().find(|c| c.id.label == "Shift+K").unwrap_or_else(|| panic!("no keep strong cap: {:?}", self.cap_labels(crate::scene::caps::Bar::Bottom))).dim
    }

    pub(crate) fn last_debrief_note(&self) -> &str {
        &self.chat.as_ref().unwrap().chat.turns.last().unwrap().text
    }

    pub(crate) fn add_test_chat_link(&mut self) {
        let chat = &mut self.chat.as_mut().unwrap().chat;
        chat.turns.push(crate::models::Turn { who: Who::Model(chat.model.clone()), text: "See [[The claim]].".into() });
    }

    pub(crate) fn chosen_review_rect(&self) -> Rect {
        let i = self.find.as_ref().expect("review list").chosen - self.found_first;
        let (rect, id) = &self.found[i];
        assert_eq!(id.lines().next(), Some(self.focus.as_str()));
        *rect
    }

    /// The open debrief's page stop for `id`, if it has one.
    pub(crate) fn page_stop_of(&self, id: &str) -> Option<usize> {
        let pane = self.debrief.as_ref()?;
        pane.stops().into_iter().position(|s| matches!(s, Stop::Page(_)) && pane.page_of(s) == Some(id))
    }

    /// Where the `i`th drawn row of Find's list is.
    pub(crate) fn found_spot(&self, i: usize) -> Rect {
        self.found[i].0
    }

    /// Rich text is a picture without plain words in the text log. Check
    /// the first piece against the clip actually used to draw it.
    pub(crate) fn debrief_first_piece_visible(&self) -> bool {
        let pane = self.debrief.as_ref().unwrap();
        let clip = pane.body_sel.clip;
        let first = &pane.drawn.as_ref().unwrap().1[0];
        let top = pane.body_sel.origin.1 + first.y;
        top >= clip.y && top + first.shown.h <= clip.bottom()
    }

    /// Where the reader's first piece (under the title) was drawn.
    pub(crate) fn debrief_first_piece(&self) -> Rect {
        let pane = self.debrief.as_ref().unwrap();
        let first = &pane.drawn.as_ref().unwrap().1[0];
        Rect::new(pane.body_sel.origin.0 + first.x, pane.body_sel.origin.1 + first.y, first.shown.w, first.shown.h)
    }

    /// Where the reader's last piece was drawn, as scrolled.
    pub(crate) fn debrief_last_piece(&self) -> Rect {
        let pane = self.debrief.as_ref().unwrap();
        let last = pane.drawn.as_ref().unwrap().1.last().unwrap();
        Rect::new(pane.body_sel.origin.0, pane.body_sel.origin.1 + last.y, last.shown.w, last.shown.h)
    }

    /// Where the stop's words were last drawn (and can be selected).
    pub(crate) fn debrief_words_rect(&self) -> Rect {
        self.debrief.as_ref().map_or(Rect::default(), |p| p.body_sel.clip)
    }

    /// The Markdown last laid out in the reader (it's drawn as a picture).
    pub(crate) fn debrief_markdown(&self) -> String {
        self.debrief.as_ref().and_then(|p| p.drawn.as_ref()).map(|((text, _, _), _, _)| text.clone()).unwrap_or_default()
    }

    /// The actual text lines laid out for drawing and selection.
    pub(crate) fn debrief_plain_words(&self) -> String {
        let (_, pieces, _) = self.debrief.as_ref().unwrap().drawn.as_ref().unwrap();
        pieces.iter().flat_map(|p| &p.lines).map(|line| line.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    /// The stop shown is one of the run's pages.
    pub(crate) fn at_page_stop(&self) -> bool {
        self.debrief.as_ref().is_some_and(|p| matches!(p.stop(), Stop::Page(_)))
    }

    /// Where the rows on the left were last drawn.
    pub(crate) fn debrief_rows_area(&self) -> Rect {
        self.debrief.as_ref().map_or(Rect::default(), |p| p.nav.area)
    }

    /// What's said now, whether as an error, and until when.
    pub(crate) fn said_until(&self) -> Option<(String, bool, Instant)> {
        self.said.as_ref().map(|s| (s.text.clone(), s.error, s.until))
    }

    /// Says `text` as if `ago` had passed since.
    pub(crate) fn said_before(&mut self, text: &str, error: bool, ago: std::time::Duration) {
        self.say(text.into(), error);
        self.said.as_mut().expect("just said").until -= ago;
    }

    /// How far the open debrief's stop is scrolled (0 with none open).
    pub(crate) fn debrief_scrolled(&self) -> f32 {
        self.debrief.as_ref().map_or(0.0, |p| p.scroll)
    }

    /// Whether keep, doubt and question can act now (`debrief_can`).
    pub(crate) fn decisions_on(&self) -> (bool, bool, bool) {
        self.debrief_can()
    }

    /// Where links to `id` were drawn last frame.
    pub(crate) fn link_spots(&self, id: &str) -> Vec<Rect> {
        self.note_links.hits.iter().filter(|(_, t)| matches!(t, LinkTarget::Page(p) | LinkTarget::DebriefFix { id: p, .. } if p == id)).map(|(r, _)| *r).collect()
    }

    /// Where the button of this name was drawn last frame.
    pub(crate) fn button_spot(&self, name: &str) -> Option<Rect> {
        self.buttons.iter().find(|(_, b)| format!("{b:?}") == name).map(|(r, _)| *r)
    }

    /// The rings (2 px, in the focus colour) a fresh frame draws round its
    /// buttons and the reader's links, each by what it's round: the button's
    /// name, or "link" and where it goes.
    pub(crate) fn focus_ringed(&mut self, gpu: &Gpu, now: Instant) -> Vec<String> {
        let s = self.scale;
        let [r, g, b] = self.theme.focus.map(|c| c as f32 / 255.0);
        let ring = |q: &Quad| q.picture.is_none() && q.segment.is_none() && q.shape[1] == silicon::px(2.0, s) && q.shape[2] == 0.0 && q.tint[..3].iter().zip([r, g, b]).all(|(a, b)| (a - b).abs() < 0.002);
        let rings: Vec<Rect> = self.frame(gpu, now).iter().filter(|q| ring(q)).map(|q| Rect::new(q.rect[0] / s, q.rect[1] / s, q.rect[2] / s, q.rect[3] / s)).collect();
        // (A row at the list's edge takes clicks on the part that shows.)
        let round = |ring: &Rect, r: &Rect| (ring.x - r.x).abs() <= 4.0 && (ring.right() - r.right()).abs() <= 4.0 && ((ring.y - r.y).abs() <= 4.0 || (ring.bottom() - r.bottom()).abs() <= 4.0) && ring.h >= r.h - 8.0;
        let link = |t: &LinkTarget| match t {
            LinkTarget::Page(id) | LinkTarget::DebriefFix { id, .. } => format!("link {id}"),
            LinkTarget::Url(url) => format!("link {url}"),
            LinkTarget::File(name) => format!("link {name}"),
            LinkTarget::PdfCite(_) => "link to a PDF".to_string(),
            LinkTarget::SourceLink(_) => "link to a source".to_string(),
        };
        let mut out: Vec<String> = rings.iter().filter_map(|ring| self.buttons.iter().find(|(r, _)| round(ring, r)).map(|(_, b)| format!("{b:?}")).or_else(|| self.note_links.hits.iter().find(|(r, _)| round(ring, r)).map(|(_, t)| link(t)))).collect();
        out.dedup();
        out
    }

    /// The words the last frame put inside `r`.
    pub(crate) fn drew_in(&self, r: Rect) -> Vec<String> {
        let s = self.scale;
        let inside = |at: &[f32; 4]| r.contains((at[0] + 1.0) / s, (at[1] + at[3] / 2.0) / s);
        self.made.put_at.borrow().iter().filter(|(_, at)| inside(at)).map(|(words, _)| words.clone()).collect()
    }

    /// Page is the view chosen, whether or not a debrief covers it.
    pub(crate) fn page_view(&self) -> bool {
        self.page_mode.is_some()
    }

    /// The stop Enter would go to in the list over the reader.
    pub(crate) fn debrief_chosen(&self) -> Option<usize> {
        self.debrief.as_ref().filter(|p| p.nav.list).and_then(|p| if let nav::Place::Stop(at) = p.nav.chosen { Some(at) } else { None })
    }

    /// Selects the centre's link to `id` on the map, shown or not.
    pub(crate) fn select_link(&mut self, id: &str) -> bool {
        use crate::scene::{Group, Selection};
        let at = [Group::Parents, Group::Children, Group::Jumps].into_iter().find_map(|g| Some((g, self.list(g).iter().position(|n| n.id == id)?)));
        let Some((group, index)) = at else { return false };
        self.selection = Selection::Cell(group, index);
        true
    }

    /// The label list (Ctrl+L): whose label, whether it's a link's, and
    /// where it's drawn.
    pub(crate) fn label_list(&self) -> Option<(String, bool, Rect)> {
        let m = self.menu.as_ref().filter(|m| m.label_only)?;
        Some((m.id.clone(), m.group.is_some(), self.menu_placed()?.main))
    }

    /// Why the bar's dim `key` can't act.
    pub(crate) fn bar_why(&self, key: &str) -> Option<String> {
        self.bar_groups().into_iter().flat_map(|g| g.items).find_map(|item| match item {
            crate::scene::bar::Item::Btn(b) if b.dim && b.keys.first().is_some_and(|k| k == key) => b.why,
            _ => None,
        })
    }

    /// Why K, D, Q or Shift+K can't act now.
    pub(crate) fn decision_why(&self, key: &str) -> Option<String> {
        self.decision_refused(key)
    }

    /// How many changes Ctrl+Z can undo.
    pub(crate) fn undo_count(&self) -> usize {
        self.undo.len()
    }
}

/// Every case of the side pane, as a table (retro Nov 30 2026: a
/// change to what the pane shows missed that an open chat must keep
/// it while the card takes the keys back). A change to the pane's
/// rules edits a row here, so each case is decided, not inherited.
#[test]
fn the_pane_table() {
    use PaneShows::{Chat as C, Debrief as D, Notes as N, Split as S};
    // Each row: one stop, then what the pane shows for (chat, chat_keys,
    // split_room) from (no, no, no) up to (yes, yes, yes), in binary order.
    let table: [(&str, Stop, [PaneShows; 8]); 4] = [
        ("answer", Stop::Answer, [D, D, D, D, D, S, C, S]),
        ("open", Stop::Open(0), [D, D, D, D, D, S, C, S]),
        ("page", Stop::Page(0), [D, D, D, D, D, D, C, C]),
        ("fix", Stop::Fix(0), [D, D, D, D, D, D, C, C]),
    ];
    for (name, stop, row) in table {
        for (bits, want) in row.into_iter().enumerate() {
            let (chat, chat_keys, split_room) = (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0);
            // (The chat with a column of its own: both, whoever has the keys.)
            let beside = PaneState { studio: false, settings: false, merge: false, health: false, files: false, guide: false, rules: false, web: false, chat, debrief: Some(DebriefState { stop, chat_keys, split_room, beside: true }), pdf: false };
            assert_eq!(pane_shows_for(beside), if chat { S } else { D }, "{name}, beside, chat {chat}, chat keys {chat_keys}");
            let state = PaneState { studio: false, settings: false, merge: false, health: false, files: false, guide: false, rules: false, web: false, chat, debrief: Some(DebriefState { stop, chat_keys, split_room, beside: false }), pdf: false };
            assert_eq!(pane_shows_for(state), want, "{name}, chat {chat}, chat keys {chat_keys}, room to split {split_room}");
        }
    }
    // No debrief: the chat if it's open, else the notes.
    let none = |chat| PaneState { studio: false, settings: false, merge: false, health: false, files: false, guide: false, rules: false, web: false, chat, debrief: None, pdf: false };
    assert_eq!(pane_shows_for(none(false)), N);
    assert_eq!(pane_shows_for(none(true)), C);
    // Settings, then merge, then HEALTH, then the guide, over every case above.
    for (_, stop, _) in table {
        for bits in 0..8 {
            let debrief = Some(DebriefState { stop, chat_keys: bits & 2 != 0, split_room: bits & 1 != 0, beside: false });
            for debrief in [debrief, None] {
                let base = PaneState { studio: false, settings: false, merge: false, health: false, files: false, guide: false, rules: false, web: false, chat: bits & 4 != 0, debrief, pdf: false };
                let all = PaneState { studio: true, settings: true, merge: true, health: true, files: true, guide: true, rules: true, web: true, pdf: true, ..base };
                assert_eq!(pane_shows_for(all), PaneShows::Studio);
                assert_eq!(pane_shows_for(PaneState { studio: false, ..all }), PaneShows::Settings);
                assert_eq!(pane_shows_for(PaneState { studio: false, settings: false, ..all }), PaneShows::Merge);
                assert_eq!(pane_shows_for(PaneState { studio: false, settings: false, merge: false, ..all }), PaneShows::Health);
                assert_eq!(pane_shows_for(PaneState { studio: false, settings: false, merge: false, health: false, ..all }), PaneShows::Files, "the Files pane, over the guide and the rest");
                assert_eq!(pane_shows_for(PaneState { guide: true, ..base }), PaneShows::Guide);
                // 10.8b-2: Truth rules, under the guide, over the PDF reader, chat and debrief.
                assert_eq!(pane_shows_for(PaneState { guide: true, rules: true, ..base }), PaneShows::Guide);
                assert_eq!(pane_shows_for(PaneState { rules: true, pdf: true, ..base }), PaneShows::Rules);
                assert_eq!(pane_shows_for(PaneState { rules: true, ..base }), PaneShows::Rules);
                // 10.10b-1b: the web reader, beside Truth rules: under the
                // guide, over the PDF reader, chat and debrief.
                assert_eq!(pane_shows_for(PaneState { guide: true, web: true, ..base }), PaneShows::Guide);
                assert_eq!(pane_shows_for(PaneState { web: true, pdf: true, ..base }), PaneShows::Web);
                assert_eq!(pane_shows_for(PaneState { web: true, ..base }), PaneShows::Web);
                // 10.2c-2: the PDF reader, under the guide, over the chat and a debrief.
                assert_eq!(pane_shows_for(PaneState { guide: true, pdf: true, ..base }), PaneShows::Guide);
                assert_eq!(pane_shows_for(PaneState { pdf: true, ..base }), PaneShows::Pdf);
            }
        }
    }
}

/// Library › Topic › Claim, with a child; nothing here is ever run.
fn library(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("debrief-pane-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n"),
        ("claim", "---\ntitle: The claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - evidence | agent: documented\n---\nThe claim's own notes.\n"),
        ("evidence", "---\ntitle: Evidence\nkind: claim\nlabel: agent: documented\nfrom: agent\nparents:\n  - claim\n---\n"),
        ("far", "---\ntitle: Far away\n---\n"),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

pub(crate) fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = library(name);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.lens_file = dir.join("state/lens");
    scene.motion = false;
    // Never the user's runs: an empty folder of agents.
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("claim", Instant::now(), true);
    (scene, dir)
}

pub(crate) fn card(id: &str, state: State, summary: Option<&str>) -> Card {
    Card {
        id: id.into(),
        mode: RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "What does this rest on?".into(),
        focus: "claim".into(),
        started: 100,
        ended: (state != State::Running).then_some(200),
        state,
        doing: "Reading".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: summary.map(str::to_string),
        cost: None,
    }
}

/// A debrief by hand: a Weak stop on `evidence` with a follow-up, a
/// Strong one on `far`, a fix on `claim`, one follow-up about no page.
pub(crate) fn by_hand() -> Debrief {
    let stop = |id: &str, title: &str, grade: Grade, followups: &[&str]| Page { id: id.into(), title: title.into(), note: Some("Why it matters.".into()), grade, why: vec!["one source only".into()], followups: followups.iter().map(|f| f.to_string()).collect(), refused: Vec::new(), reads: Vec::new() };
    Debrief {
        answer: "It rests on [[Evidence]].".into(),
        stops: vec![stop("far", "Far away", Grade::Strong, &[]), stop("evidence", "Evidence", Grade::Weak, &["Who first said it?"])],
        fixes: vec![Fix { id: "claim".into(), title: "The claim".into(), note: "Its date is wrong.".into() }],
        followups: vec![FollowUp::open("Check the archive.")],
        links: Default::default(),
    }
}

fn said(scene: &Scene) -> String {
    scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
}

fn file(dir: &std::path::Path, id: &str) -> String {
    std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

#[test]
fn what_a_card_has_to_debrief() {
    assert!(readable(&card("1", State::Done, Some("  It rests on [[Evidence]].\n"))));
    assert!(!readable(&card("1", State::Done, Some("  "))), "nothing said, nothing written");
    assert!(!readable(&card("1", State::Running, Some("half"))), "nothing while it runs");
    assert!(readable(&card("1", State::Failed("usage limit".into()), None)));
    let mut wrote = card("1", State::Stopped, None);
    wrote.added = vec!["evidence".into()];
    assert!(readable(&wrote), "a stopped run that wrote pages has stops");
}

#[test]
fn the_tour_goes_answer_pages_fixes_then_left_open() {
    let pane = Pane::new(card("1", State::Done, Some("x")), by_hand());
    assert_eq!(pane.stops(), vec![Stop::Answer, Stop::Page(0), Stop::Page(1), Stop::Fix(0), Stop::Open(0)]);
    assert_eq!(groups(&pane), vec![("ANSWER", 1, 0), ("STRONG", 1, 1), ("WEAK", 1, 2), ("FIXES", 1, 3), ("LEFT OPEN", 1, 4)]);
    assert_eq!(pane.page_of(Stop::Fix(0)), Some("claim"));
    assert_eq!(pane.page_of(Stop::Open(0)), None);
}

#[test]
fn stepping_stops_at_the_ends_and_moves_the_map() {
    let (mut scene, dir) = scene("step");
    let now = Instant::now();
    // Far away waits too, so no stop is stepped over.
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nfrom: agent\n---\n").unwrap();
    scene.reload();
    scene.go("topic", now, true);
    assert!(scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now));
    assert_eq!(scene.focus, "claim", "opening it goes to the run's centre");
    scene.debrief_step(-1, now);
    assert_eq!(scene.debrief.as_ref().unwrap().at, 0, "stops at the first");
    scene.debrief_step(1, now);
    assert_eq!(scene.focus, "far", "a page stop moves the map there");
    scene.debrief_step(1, now);
    assert_eq!(scene.focus, "evidence");
    scene.debrief_step(1, now);
    assert_eq!(scene.focus, "claim", "a fix goes to the page it's about");
    scene.debrief_step(1, now);
    assert_eq!(scene.focus, "claim", "left open: the map stays");
    scene.debrief_step(1, now);
    assert_eq!(scene.debrief.as_ref().unwrap().at, 4, "stops at the last");
    // Backspace comes back the way the tour went.
    scene.back(now);
    assert_eq!(scene.focus, "evidence");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_rail_counts_what_is_left_and_the_card_says_reviewed_when_none_is() {
    let (mut scene, dir) = scene("handled");
    let now = Instant::now();
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    let rail = |scene: &Scene| rail_words(scene.debrief.as_ref().unwrap(), &scene.handled()).into_iter().map(|(w, waits, _)| (w, waits)).collect::<Vec<_>>();
    let s = |w: &str, waits: bool| (w.to_string(), waits);
    // Far away was never waiting; Evidence is from an agent.
    assert_eq!(scene.handled(), vec![Some(Handled::Kept), None]);
    assert_eq!(rail(&scene), vec![s("ANSWER", false), s("STRONG 1 DONE", false), s("WEAK 1", true), s("FIXES 1", true), s("LEFT OPEN 1", true)]);
    assert!(!scene.reviewed("1"));
    scene.debrief_at(2, now);
    scene.debrief_keep();
    assert_eq!(scene.handled(), vec![Some(Handled::Kept), Some(Handled::Kept)]);
    assert_eq!(rail(&scene)[2], s("WEAK 1 DONE", false));
    assert!(scene.reviewed("1"), "each page stop handled");
    // Ctrl+Z puts it back to waiting, and the card back to DONE.
    scene.undo();
    assert_eq!(scene.handled()[1], None);
    assert!(!scene.reviewed("1"));
    scene.debrief_doubt();
    assert_eq!(scene.handled()[1], Some(Handled::Doubted));
    scene.undo();
    scene.debrief_question();
    assert_eq!(scene.handled()[1], Some(Handled::Questioned));
    // Closed, the board card still knows.
    scene.close_debrief();
    assert!(scene.reviewed("1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_merge_mark_keeps_its_stop_waiting() {
    let (mut scene, dir) = scene("merge-waits");
    let now = Instant::now();
    // The gardener marked the user's "far" to merge into "claim": both of
    // its pages wait until he decides, though neither is an agent's.
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nmerge: agent: claim\n---\n").unwrap();
    scene.reload();
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    assert_eq!(scene.handled()[0], None, "the mark waits");
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\n---\n").unwrap();
    scene.reload();
    assert_eq!(scene.handled()[0], Some(Handled::Kept), "taken away, it's handled");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keep_all_keeps_the_strong_leaves_weak_doubted_and_questioned() {
    use winit::keyboard::Key;
    let (mut scene, dir) = scene("keepall");
    let now = Instant::now();
    // Far (strong) and a new strong "near", both from an agent and
    // linked to each other with agent labels; Evidence is weak.
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nkind: claim\nfrom: agent\njumps:\n  - near | agent: documented\n---\n").unwrap();
    std::fs::write(dir.join("pages/near.md"), "---\ntitle: Near\nkind: claim\nlabel: agent: documented\nfrom: agent\nparents:\n  - topic\njumps:\n  - far | agent: documented\n---\n").unwrap();
    scene.reload();
    let mut debrief = by_hand();
    let mut near = debrief.stops[0].clone();
    (near.id, near.title) = ("near".into(), "Near".into());
    debrief.stops.insert(1, near);
    // A Follow up page (not strong, something left open about it).
    std::fs::write(dir.join("pages/mid.md"), "---\ntitle: Mid\nfrom: agent\nparents:\n  - topic\n---\n").unwrap();
    scene.reload();
    let mut mid = debrief.stops[0].clone();
    (mid.id, mid.title, mid.grade) = ("mid".into(), "Mid".into(), Grade::FollowUp);
    debrief.stops.push(mid);
    scene.open_debrief_with(card("1", State::Done, Some("x")), debrief, now);
    let (evidence, claim, far, near, mid) = (file(&dir, "evidence"), file(&dir, "claim"), file(&dir, "far"), file(&dir, "near"), file(&dir, "mid"));
    let plan = scene.keep_all_plan();
    assert_eq!(plan.keep, vec!["far".to_string(), "near".to_string()]);
    assert_eq!(plan.left, vec![("evidence".to_string(), Held::Weak), ("mid".to_string(), Held::FollowUp)]);
    // Shift+K, from any stop (the answer here): both kept, one undo.
    assert!(scene.debrief_key(&Key::Character("K".into()), false, true, false, now));
    assert!(said(&scene).starts_with("Kept 2 pages from this run, 3 agent labels confirmed; left 2 waiting: 1 weak, 1 follow up"), "{}", said(&scene));
    assert_eq!(scene.debrief.as_ref().unwrap().at, 3, "the tour goes to the first page still waiting (Evidence)");
    assert!(!file(&dir, "far").contains("agent") && !file(&dir, "near").contains("agent"), "{}\n{}", file(&dir, "far"), file(&dir, "near"));
    assert_eq!((file(&dir, "evidence"), file(&dir, "claim"), file(&dir, "mid")), (evidence.clone(), claim.clone(), mid), "weak and follow-up pages wait");
    assert!(scene.keep_all_plan().keep.is_empty());
    assert!(scene.debrief_key(&Key::Character("K".into()), false, true, false, now));
    assert!(said(&scene).contains("Nothing for keep strong: left 2 waiting: 1 weak, 1 follow up"), "{}", said(&scene));
    assert_eq!(scene.debrief.as_ref().unwrap().at, 3, "at a page that waits, it stays");
    scene.undo();
    assert_eq!((file(&dir, "far"), file(&dir, "near")), (far, near), "one Ctrl+Z puts both back");
    // Doubted or questioned by the user: left too, even when strong.
    scene.debrief_at(1, now);
    scene.debrief_doubt();
    scene.debrief_at(3, now);
    scene.debrief_question();
    let left = scene.keep_all_plan().left;
    assert!(left.contains(&("far".to_string(), Held::Doubted)), "{left:?}");
    assert!(left.contains(&("evidence".to_string(), Held::Questioned)), "{left:?}");
    assert_eq!(scene.keep_all_plan().keep, vec!["near".to_string()]);
    // Plain K still keeps only the one stop.
    assert_eq!(scene.focus, "mid", "Q goes forward before wrapping to Near");
    scene.debrief_at(3, now);
    assert!(scene.debrief_key(&Key::Character("k".into()), false, false, false, now));
    assert!(said(&scene).starts_with("Kept \"Evidence\""), "{}", said(&scene));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn decisions_advance_to_waiting_pages_and_undo_returns_to_each() {
    for key in ["k", "d", "q"] {
        let (mut scene, dir) = scene(&format!("advance-{key}"));
        std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nfrom: agent\n---\n").unwrap();
        scene.reload();
        let now = Instant::now();
        scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
        scene.debrief_at(2, now);
        scene.debrief_key(&winit::keyboard::Key::Character(key.into()), false, false, false, now);
        assert_eq!(scene.focus, "far", "{key} wraps to the earlier waiting page");
        assert!(said(&scene).contains("Evidence"), "{key} leaves confirmation visible");
        scene.debrief_keep();
        assert!(scene.debrief_ended(), "last decision shows progress");
        scene.undo();
        assert!(!scene.debrief_ended());
        assert_eq!(scene.focus, "far");
        scene.undo();
        assert_eq!(scene.focus, "evidence");
    }
}

#[test]
fn keep_doubt_and_question_write_and_undo_in_one_step_each() {
    let (mut scene, dir) = scene("act");
    let now = Instant::now();
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    // At the answer, nothing is written; it says why.
    scene.debrief_keep();
    assert!(said(&scene).contains("This is the answer"), "{}", said(&scene));
    scene.debrief_at(2, now);
    assert_eq!(scene.focus, "evidence");
    let (evidence, claim) = (file(&dir, "evidence"), file(&dir, "claim"));
    // Keep: the page accepted (no longer from an agent), its own label
    // and the link's in the other page's file confirmed, as one change.
    scene.debrief_keep();
    assert!(said(&scene).starts_with("Kept \"Evidence\" (yours now, 2 agent labels confirmed)"), "{}", said(&scene));
    assert!(file(&dir, "evidence").contains("label: documented\n") || file(&dir, "evidence").contains("label: DOCUMENTED\n"), "{}", file(&dir, "evidence"));
    assert!(!file(&dir, "evidence").contains("agent"), "{}", file(&dir, "evidence"));
    assert!(!file(&dir, "claim").contains("agent:"), "{}", file(&dir, "claim"));
    assert!(scene.review_rows().is_empty());
    assert!(scene.graph.get("evidence").is_some_and(|p| !p.proposed), "accepted");
    assert!(!scene.debrief_can().0, "nothing left to keep");
    scene.undo();
    assert_eq!((file(&dir, "evidence"), file(&dir, "claim")), (evidence.clone(), claim.clone()), "one Ctrl+Z puts both back");
    assert!(scene.graph.get("evidence").is_some_and(|p| p.proposed));
    // A page from an agent with no label waiting is still kept (accepted).
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nfrom: agent\n---\n").unwrap();
    scene.reload();
    scene.debrief_at(1, now);
    // This write-only fixture has no renderer. Deliver its draw event
    // explicitly, after checking that mere navigation cannot approve it.
    assert!(!scene.debrief_can().0);
    scene.target_drawn();
    assert!(scene.debrief_can().0);
    scene.debrief_keep();
    assert!(said(&scene).starts_with("Kept \"Far away\" (yours now)"), "{}", said(&scene));
    assert!(!file(&dir, "far").contains("from: agent"));
    // Again: nothing waits.
    assert_eq!(scene.focus, "evidence");
    scene.debrief_at(1, now);
    scene.debrief_keep();
    assert!(said(&scene).contains("isn't waiting for review"), "{}", said(&scene));
    scene.undo();
    assert!(file(&dir, "far").contains("from: agent"), "undo gives it back");
    // A link label in the page's own file comes with accept.
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nfrom: agent\njumps:\n  - topic | agent: documented\n---\n").unwrap();
    scene.reload();
    // (Changed on disk while its stop was open: shown again first.)
    scene.debrief_keep();
    assert!(said(&scene).contains("changed on disk"), "{}", said(&scene));
    assert_eq!(scene.focus, "far", "refused decision stays put");
    scene.debrief_at(0, now);
    scene.debrief_at(1, now);
    assert!(!scene.debrief_can().0);
    scene.target_drawn();
    scene.debrief_keep();
    assert!(said(&scene).starts_with("Kept \"Far away\" (yours now, 1 agent label confirmed)"), "{}", said(&scene));
    assert!(!file(&dir, "far").contains("agent"), "{}", file(&dir, "far"));
    scene.undo();
    // One write fails (a sync took the link's agent mark off claim.md
    // since the last reload): the page is kept, the count says one.
    scene.debrief_at(2, now);
    std::fs::write(dir.join("pages/claim.md"), claim.replace("agent: ", "")).unwrap();
    scene.debrief_keep();
    assert!(said(&scene).starts_with("Kept \"Evidence\" (yours now, 1 agent label confirmed), but not all of it"), "{}", said(&scene));
    assert!(!scene.debrief_ended() && scene.focus == "evidence", "partial keep stays put");
    assert!(!file(&dir, "evidence").contains("agent"));
    scene.debrief_step(1, now);
    assert_eq!(scene.focus, "claim");
    scene.undo();
    assert_eq!(scene.focus, "evidence", "undo returns even after a partial keep");
    assert_eq!(file(&dir, "evidence"), evidence);
    std::fs::write(dir.join("pages/claim.md"), &claim).unwrap();
    scene.reload();
    scene.debrief_at(2, now);
    // Doubt: DISPUTED, the user's.
    scene.debrief_doubt();
    assert!(scene.graph.get("evidence").is_some_and(|p| p.label == Label::Disputed && !p.label_by_agent));
    scene.undo();
    assert_eq!(file(&dir, "evidence"), evidence);
    // Question: its follow-up, an open question page under it, the user's.
    scene.debrief_question();
    let kids = scene.graph.neighbours("evidence").children;
    let q = kids.iter().find_map(|k| scene.graph.get(&k.id).filter(|p| p.title == "Who first said it?")).expect("made under the page").clone();
    assert_eq!(q.question, Some(Question::Open));
    assert!(!q.proposed, "user's, not from an agent");
    // Again: it's already made.
    scene.debrief_at(2, now);
    scene.debrief_question();
    assert!(said(&scene).contains("already a question"), "{}", said(&scene));
    scene.undo();
    assert!(scene.graph.get(&q.id).is_none(), "one Ctrl+Z takes the page away");
    assert_eq!(file(&dir, "evidence"), evidence, "and the link to it");
    // The keys do the same, through the debrief.
    use winit::keyboard::Key;
    assert!(scene.debrief_key(&Key::Character("d".into()), false, false, false, now));
    assert!(scene.graph.get("evidence").is_some_and(|p| p.label == Label::Disputed));
    assert!(scene.debrief_key(&Key::Character("z".into()), true, false, false, now));
    assert_eq!(file(&dir, "evidence"), evidence);
    // A fix and a left-open stop write nothing.
    scene.debrief_at(3, now);
    scene.debrief_doubt();
    assert!(said(&scene).contains("yours to make"), "{}", said(&scene));
    assert_eq!(file(&dir, "claim"), claim);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_slow_reload_cannot_replace_the_decision_message() {
    let (mut scene, _dir) = scene("slow-decision");
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), Instant::now());
    scene.said_before("Kept Far away", false, std::time::Duration::from_secs(1));
    scene.debrief_after_write(Some(2));
    assert_eq!(said(&scene), "Kept Far away");
}

#[test]
fn a_run_that_finishes_while_watched_says_so_and_opens_nothing() {
    let (mut scene, dir) = scene("strip");
    scene.board.agents.cards = vec![card("1", State::Running, None)];
    scene.agents_polled();
    assert!(scene.said.is_none(), "nothing while it runs");
    scene.board.agents.cards = vec![card("1", State::Done, Some("It rests on one source.\n\nA long answer."))];
    scene.agents_polled();
    assert_eq!(said(&scene), "The agent answered · click its card for the debrief · Ctrl+Shift+A");
    assert!(!scene.debrief_open(), "never opens on its own");
    // A failed one says so, as an error.
    scene.board.agents.cards = vec![card("2", State::Running, None)];
    scene.agents_polled();
    scene.board.agents.cards = vec![card("2", State::Failed("usage limit".into()), None)];
    scene.agents_polled();
    assert!(said(&scene).starts_with("The agent stopped with an error · click its card"));
    assert!(scene.said.as_ref().unwrap().error);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clicking_a_card_opens_and_closes_its_debrief() {
    let (mut scene, dir) = scene("click");
    let now = Instant::now();
    scene.board.agents.cards = vec![card("1", State::Done, Some("It rests on [[Evidence]]."))];
    scene.card_clicked("1", now);
    assert!(scene.debrief_open());
    assert_eq!(scene.focus, "claim", "the run's centre, where the map was");
    scene.card_clicked("1", now);
    assert!(!scene.debrief_open(), "the card again closes it");
    // Esc closes it too.
    scene.card_clicked("1", now);
    assert!(scene.debrief_key(&winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape), false, false, false, now));
    assert!(!scene.debrief_open());
    // Ctrl+Shift+A: the newest; again closes it.
    scene.toggle_debrief(now);
    assert!(scene.debrief_open());
    scene.toggle_debrief(now);
    assert!(!scene.debrief_open());
    // A running card has nothing yet: it goes to its pages.
    let mut running = card("2", State::Running, None);
    running.added = vec!["evidence".into()];
    scene.board.agents.cards = vec![running];
    scene.card_clicked("2", now);
    assert!(!scene.debrief_open());
    assert_eq!(scene.focus, "evidence");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn putting_the_card_away_closes_its_debrief_only() {
    let (mut scene, dir) = scene("dismiss");
    let now = Instant::now();
    std::fs::create_dir_all(dir.join("agents/1")).unwrap();
    scene.board.agents.cards = vec![card("1", State::Done, Some("Answer.")), card("0", State::Done, Some("Other."))];
    scene.card_clicked("1", now);
    scene.press(super::super::Button::Close("0".into()), now);
    assert!(scene.debrief_open(), "another card going leaves it");
    scene.press(super::super::Button::Close("1".into()), now);
    assert!(!scene.debrief_open());
    // One opened from the run log stays when the board changes.
    scene.open_debrief(card("7", State::Done, Some("Old.")), now);
    scene.board.agents.cards.clear();
    scene.agents_polled();
    assert!(scene.debrief_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_chat_and_the_debrief_open_together() {
    let (mut scene, dir) = scene("chat");
    let now = Instant::now();
    scene.board.agents.cards = vec![card("1", State::Done, Some("Answer."))];
    assert!(scene.keys_to_notes());
    scene.card_clicked("1", now);
    assert!(!scene.notes_have_keys() && !scene.keys_to_notes(), "Tab can't give the notes the keys while it's open");
    // Ctrl+J beside it: both stay, the chat's box takes the keys.
    scene.toggle_chat();
    assert!(scene.chat_open() && scene.debrief_open() && scene.chat_has_keys());
    scene.chat.as_mut().unwrap().input.set_text("What's here?");
    assert!(scene.chat_send() && scene.chat_waiting());
    // A card clicked while a reply streams: no "close it first", nothing lost.
    scene.card_clicked("1", now);
    scene.card_clicked("1", now);
    assert!(scene.debrief_open() && scene.chat_waiting(), "the reply keeps coming");
    assert!(!said(&scene).contains("close it first"), "{}", said(&scene));
    assert!(!scene.chat_has_keys(), "opening the debrief gives it the keys");
    // At the answer, with the chat open, the pane splits where it's tall enough.
    scene.resize(2560.0, 1400.0, 1.0);
    assert_eq!(scene.pane_shows(), PaneShows::Split, "pane {}", scene.layout.notes.h);
    // Closing the debrief keeps the chat and what's in it.
    scene.close_debrief();
    assert!(scene.chat_open() && scene.chat_waiting() && scene.pane_shows() == PaneShows::Chat);
    scene.chat_stop();
    // And the chat closing keeps the debrief.
    scene.card_clicked("1", now);
    scene.toggle_chat();
    assert!(scene.debrief_open() && !scene.chat_open() && scene.pane_shows() == PaneShows::Debrief);
    scene.start_edit();
    assert!(!scene.debrief_open() && scene.edit.is_some());
    scene.card_clicked("1", now);
    assert!(scene.debrief_open() && scene.edit.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The test library at the user's screen, with the debrief by hand open.
pub(crate) fn wide(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = scene(name);
    scene.resize(2560.0, 1400.0, 1.0);
    scene.open_debrief_with(card("1", State::Done, Some("It rests on [[Evidence]].")), by_hand(), Instant::now());
    (scene, dir)
}

#[test]
fn every_stop_is_in_the_reader_at_every_size() {
    let (mut scene, _dir) = wide("in-the-reader");
    let now = Instant::now();
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        scene.resize(w, h, 1.0);
        for at in 0..5 {
            scene.debrief_at(at, now);
            assert_eq!(scene.pane_shows(), PaneShows::Debrief, "{w}x{h} stop {at}");
            let (reader, place) = (scene.layout.side.expect("the reader"), scene.debrief_pane_rect().expect("the stop"));
            assert!(reader.contains(place.x, place.y) && place.right() <= reader.right() && place.bottom() <= reader.bottom(), "{w}x{h} stop {at}: {place:?} in {reader:?}");
            assert_eq!(scene.fallback_words(), None, "{w}x{h} stop {at}: nowhere else it could be");
        }
        scene.debrief_at(3, now);
        assert_eq!(scene.focus, "claim", "a fix's page is the centre");
    }
}

#[test]
fn r_loads_the_debrief_into_the_chat_and_each_stop_adds_a_line() {
    let (mut scene, dir) = wide("reply");
    let now = Instant::now();
    assert!(scene.debrief_key(&winit::keyboard::Key::Character("r".into()), false, false, false, now));
    assert!(scene.chat_open() && scene.debrief_open() && scene.chat_has_keys(), "R opens the chat and gives it the keys");
    let pane = scene.chat.as_ref().unwrap();
    let loaded = pane.chat.debrief.as_ref().expect("loaded");
    assert_eq!((loaded.run.as_str(), loaded.at), ("1", 0));
    assert!(pane.chat.turns.last().is_some_and(|t| t.who == Who::Note && t.text.starts_with("Loaded the debrief of \"What does this rest on?\" (4 stops)")), "{:?}", pane.chat.turns);
    // Each stop after that is a Delve line, and the context follows.
    scene.debrief_at(1, now);
    let turns = &scene.chat.as_ref().unwrap().chat.turns;
    assert_eq!(turns.last().map(|t| t.text.as_str()), Some("Now at stop 1: Strong · Far away"));
    // A message carries the run's request, answer, stops and the stop.
    scene.chat.as_mut().unwrap().input.set_text("Why is this strong?");
    assert!(scene.chat_send());
    let context = &scene.dry.as_ref().unwrap().calls.last().unwrap().0.context;
    for part in ["Its request:\nWhat does this rest on?", "Its answer:\nIt rests on [[Evidence]].", "1. Strong · Far away [far]", "3. Proposed fix to \"The claim\" [claim]", "The user is at stop 1: Strong · Far away"] {
        assert!(context.contains(part), "{part} not in {context}");
    }
    // R again (Esc first gives the debrief the keys) doesn't load it twice.
    scene.debrief_chat_keys(false);
    let before = scene.chat.as_ref().unwrap().chat.turns.len();
    scene.debrief_reply();
    assert_eq!(scene.chat.as_ref().unwrap().chat.turns.len(), before);
    // The chat still writes nothing: its call is the read-only chat.
    assert_eq!(scene.dry.as_ref().unwrap().calls.last().unwrap().0.mode, crate::models::Mode::Chat);
    // Closing the debrief: the chat stays, no stop line after.
    scene.close_debrief();
    assert!(scene.chat_open() && !scene.chat.as_ref().unwrap().chat.debrief.as_ref().unwrap().open);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shift_enter_sends_a_slash_run_that_replies_to_the_run() {
    let (mut scene, dir) = wide("run");
    scene.toggle_chat();
    scene.chat.as_mut().unwrap().input.set_text("Find the original");
    // Not loaded: refused in words, kept in the box, nothing started.
    assert!(scene.chat_send_run());
    assert!(said(&scene).contains("press R"), "{}", said(&scene));
    assert_eq!(scene.chat.as_ref().unwrap().input.as_str(), "Find the original");
    assert!(scene.dry.as_ref().unwrap().runs.is_empty());
    scene.debrief_chat_keys(false);
    scene.debrief_reply();
    // While the Navigator still answers: refused, kept, nothing started.
    scene.chat.as_mut().unwrap().input.set_text("Ask first");
    assert!(scene.chat_send() && scene.chat_waiting());
    scene.chat.as_mut().unwrap().input.set_text("Find the original");
    assert!(scene.chat_send_run());
    assert!(said(&scene).contains("still answering"), "{}", said(&scene));
    assert!(scene.dry.as_ref().unwrap().runs.is_empty() && scene.chat.as_ref().unwrap().input.as_str() == "Find the original");
    scene.chat_stop();
    scene.dry.as_mut().unwrap().calls.clear();
    assert!(scene.chat_send_run());
    let dry = scene.dry.as_ref().unwrap();
    assert_eq!(dry.requests.len(), 1);
    let meta = &dry.requests[0];
    assert_eq!((meta["reply_to"].as_str(), meta["mode"].as_str(), meta["request"].as_str()), (Some("1"), Some("free"), Some("Find the original")));
    assert_eq!(meta["focus"].as_str(), Some("claim"));
    let (message, model) = &dry.runs[0];
    assert!(message.contains("What does this rest on?") && message.contains("It rests on [[Evidence]].") && message.ends_with("Find the original"), "{message}");
    assert_eq!(*model, crate::models::ModelId::research(), "a / run's model, not the chat's");
    assert!(dry.calls.is_empty(), "no chat call");
    let pane = scene.chat.as_ref().unwrap();
    assert!(pane.input.is_empty());
    assert!(pane.chat.turns.last().is_some_and(|t| t.text.starts_with("Sent as a / run")), "{:?}", pane.chat.turns);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_the_fallback_the_pane_switches_between_the_stop_and_the_chat() {
    let (mut scene, dir) = scene("fallback");
    let now = Instant::now();
    scene.resize(560.0, 480.0, 1.0);
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    scene.debrief_at(2, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
    scene.debrief_reply();
    assert_eq!(scene.pane_shows(), PaneShows::Chat, "R: the chat");
    scene.debrief_chat_keys(false);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "Esc in its empty box: the stop again");
    // The R key on the bar is lit; with a model that can't chat, dim and why.
    let lit = |scene: &Scene| scene.bar_groups().iter().flat_map(|g| g.buttons().cloned().collect::<Vec<_>>()).find(|b| b.keys.first().is_some_and(|k| k == "R")).map(|b| !b.dim);
    assert_eq!(lit(&scene), Some(true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Drawn for real: the answer is Markdown in the notes' place, its
/// `[[link]]` and the page it wrote go to the page on a click, and the
/// debrief stays open there.
#[test]
fn its_links_go_to_the_page() {
    let Some(gpu) = test_gpu() else { return };
    let (mut scene, dir) = scene("links");
    let now = Instant::now();
    let mut done = card("1", State::Done, Some("## Short answer\n\nIt rests on **one** source: [[Far away]].\n\n- a list\n- of two"));
    done.added = vec!["evidence".into()];
    scene.board.agents.cards = vec![done];
    scene.card_clicked("1", now);
    scene.frame(&gpu, now);
    let links: Vec<String> = scene.note_links.hits.iter().filter_map(|(_, t)| match t { super::super::text_select::LinkTarget::Page(id) => Some(id.clone()), _ => None }).collect();
    assert_eq!(links, ["far", "evidence"], "the answer's link, then the page it wrote");
    let (r, _) = scene.note_links.hits[0].clone();
    let (x, y) = r.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "far");
    assert!(scene.debrief_open(), "it stays open while you follow its links");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `[far.md](far.md)` page link in the answer is drawn as a link to
/// Far away too, and goes there on a click (polish 3c).
#[test]
fn its_page_links_go_to_the_page() {
    let Some(gpu) = test_gpu() else { return };
    let (mut scene, dir) = scene("page-links");
    let now = Instant::now();
    scene.board.agents.cards = vec![card("1", State::Done, Some("## Short answer\n\nIt rests on [far.md](far.md)."))];
    scene.card_clicked("1", now);
    scene.frame(&gpu, now);
    let links: Vec<String> = scene.note_links.hits.iter().filter_map(|(_, t)| match t { super::super::text_select::LinkTarget::Page(id) => Some(id.clone()), _ => None }).collect();
    assert_eq!(links, ["far"], "the answer's page link");
    let (r, _) = scene.note_links.hits[0].clone();
    let (x, y) = r.mid();
    scene.click(x, y, now);
    assert_eq!(scene.focus, "far");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Far away" written as a claim with a body, three sources (read in
/// full, an abstract, not said), under Topic and jumping to the claim;
/// the run made both links, from Topic.
fn far_with_a_page(scene: &mut Scene, dir: &std::path::Path) {
    std::fs::write(
        dir.join("pages/far.md"),
        "---\ntitle: Far away\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - The record [primary] (read: full)\n  - A later paper (read: abstract)\n  - A blog post\nparents:\n  - topic\njumps:\n  - claim\n---\n**In plain words:** far away is far.\n\n- **The record (1):** it says so in its own words.\n",
    )
    .unwrap();
    scene.reload();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    if let Some(p) = scene.debrief.as_mut() {
        p.debrief.links = crate::debrief::RunLinks { centre: "topic".into(), made: [pair("far", "topic"), pair("claim", "far")].into_iter().collect(), pages: ["far".to_string()].into_iter().collect(), copied: true, ..Default::default() };
    }
}

/// The shown stop's text, as the card or the pane draws it.
fn stop_text(scene: &Scene) -> String {
    scene.stop_markdown(scene.debrief.as_ref().unwrap())
}

/// Where `what` starts in `text` (panics, naming it, when it isn't there).
fn at(text: &str, what: &str) -> usize {
    text.find(what).unwrap_or_else(|| panic!("no {what:?} in:\n{text}"))
}

#[test]
fn a_page_stop_shows_the_grading_then_the_page_then_the_note() {
    let (mut scene, dir) = wide("page-in-card");
    far_with_a_page(&mut scene, &dir);
    let now = Instant::now();
    scene.debrief_at(1, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
    let card = stop_text(&scene);
    // The body, its sources, the agent's note, the follow-ups, in order.
    let body = at(&card, "far away is far");
    let sources = at(&card, "1. The record [primary] (read: full)");
    assert!(card.contains("3. A blog post (read: not said)"), "each source says how it was read:\n{card}");
    let note = at(&card, "Why it matters.");
    assert!(body < sources && sources < note, "body, sources, note:\n{card}");
    // The grading before them, whole and once, with every reason; the page once.
    let grading = at(&card, "**Strong** · Why Delve graded it so: ");
    assert!(grading < body, "the grading first:\n{card}");
    assert!(card[grading..body].contains("one source only"), "every reason:\n{card}");
    assert_eq!(card.matches("Why Delve graded it so").count(), 1, "{card}");
    assert_eq!(card.matches("far away is far").count(), 1, "the page once:\n{card}");
    assert!(card.contains(grade_means(Grade::Strong)), "{card}");
    // Connects in full, after the note, with the way.
    assert!(note < at(&card, "**Connects**") && card.contains("Under [[Topic]]") && card.contains("Jumps to [[The claim]]"), "{card}");
    assert!(card.contains("**From the run's centre:** [[Topic]] › here"), "the way:\n{card}");
    assert_eq!(scene.status_words(), Some(("Your label", Some(crate::graph::Label::Documented))), "the label as it is now");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Page during a debrief: the same stop in the same reader, so it has the
/// page once, the note and the grading, as Map does. Walked off the stop's
/// page, the reader shows the page in its place.
#[test]
fn in_page_mode_a_page_stop_reads_as_in_the_map() {
    let (mut scene, dir) = wide("page-mode-stop");
    far_with_a_page(&mut scene, &dir);
    let now = Instant::now();
    scene.debrief_at(1, now);
    let (in_map, reader) = (stop_text(&scene), scene.debrief_pane_rect());
    assert!(scene.open_page_mode());
    assert!(scene.debrief_open() && scene.debrief_screen_on(), "the debrief stays open in page mode");
    assert!(!scene.page_mode_on() && scene.page_columns().is_none(), "page mode's columns are covered");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "the stop has the reader");
    assert_eq!(scene.debrief_pane_rect(), reader, "in the same place");
    let pane = stop_text(&scene);
    assert_eq!(pane, in_map, "the same words in both views");
    assert_eq!(pane.matches("far away is far").count(), 1, "the page's text, once:\n{pane}");
    assert!(pane.contains("Why it matters.") && pane.contains("Why Delve graded it so"), "the note and the grading:\n{pane}");
    // → to the next page stop: the view stays Page.
    scene.debrief_at(2, now);
    assert_eq!(scene.focus, "evidence");
    assert!(scene.page_view());
    // Walked off the stop's page: the page in its place is a preview.
    scene.go("claim", now, true);
    assert!(scene.page_view());
    assert!(scene.fallback_words().is_some_and(|w| w == "PREVIEW · THE CLAIM"), "{:?}", scene.fallback_words());
    // Back to Map on the stop's page: the stop still has the reader.
    scene.debrief_at(1, now);
    scene.close_page_mode();
    assert_eq!((scene.pane_shows(), scene.debrief_pane_rect()), (PaneShows::Debrief, reader));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_follow_up_stop_shows_its_follow_ups_after_the_note() {
    let (mut scene, dir) = wide("page-follow");
    let now = Instant::now();
    scene.debrief_at(2, now);
    let text = stop_text(&scene);
    assert!(at(&text, "Why it matters.") < at(&text, "Who first said it?"), "the note, then the follow-ups:\n{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_says_the_label_as_the_map_has_it() {
    use crate::graph::Label;
    let (mut scene, dir) = scene("strip-label");
    let now = Instant::now();
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    scene.debrief_at(2, now);
    assert!(stop_text(&scene).starts_with("**Weak** · "), "{}", stop_text(&scene));
    assert_eq!(scene.status_words(), Some(("Agent proposes", Some(Label::Documented))));
    scene.debrief_doubt();
    assert_eq!(scene.status_words(), Some(("Your label", Some(Label::Disputed))), "after D");
    scene.undo();
    assert_eq!(scene.status_words(), Some(("Agent proposes", Some(Label::Documented))), "after Ctrl+Z");
    scene.debrief_keep();
    assert_eq!(scene.status_words(), Some(("Your label", Some(Label::Documented))), "after K");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Past three sources the grading counts them by read word, `wanted` too:
/// every source is counted once.
#[test]
fn the_grading_counts_wanted_sources() {
    let (mut scene, dir) = wide("strip-wanted");
    far_with_a_page(&mut scene, &dir);
    std::fs::write(
        dir.join("pages/far.md"),
        "---\ntitle: Far away\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - The record [primary] (read: full)\n  - A later paper (read: summary)\n  - A book to borrow (read: wanted)\n  - An archive file (read: wanted)\n  - A blog post\nparents:\n  - topic\n---\nFar away is far.\n",
    )
    .unwrap();
    scene.reload();
    scene.debrief_at(1, Instant::now());
    let whole = stop_text(&scene);
    assert!(whole.contains("5 sources · read: 1 full, 1 summary, 2 wanted, 1 not said"), "{whole}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_and_the_sources_read_whole_in_a_narrow_frame() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let (mut scene, dir) = wide("strip-narrow");
    far_with_a_page(&mut scene, &dir);
    scene.resize(560.0, 480.0, 1.0);
    // (Written since it opened: read once as changed, then as it is.)
    for at in [1, 2, 1] {
        scene.debrief_at(at, Instant::now());
        let _ = scene.frame(&gpu, Instant::now());
    }
    let words = scene.drew_in(scene.layout.notes).join(" ");
    assert!(words.contains("Your label DOCUMENTED"), "{words}");
    assert!(scene.debrief_markdown().contains("3 sources · read: full, abstract, not said\n"), "{}", scene.debrief_markdown());
    let clip = scene.debrief_words_rect();
    for piece in &scene.debrief.as_ref().unwrap().drawn.as_ref().unwrap().1 {
        assert!(piece.x + piece.shown.w <= clip.w, "{} + {} is cut in {}", piece.x, piece.shown.w, clip.w);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn connects_puts_the_parent_first_and_says_new_only_for_this_run() {
    let (mut scene, dir) = wide("connects-line");
    far_with_a_page(&mut scene, &dir);
    scene.debrief_at(1, Instant::now());
    let text = stop_text(&scene);
    assert!(at(&text, "- Under [[Topic]] **(new)**") < at(&text, "- Jumps to [[The claim]] **(new)**"), "{text}");
    // No links this run: none is called new.
    if let Some(p) = scene.debrief.as_mut() {
        p.debrief.links = Default::default();
    }
    let text = stop_text(&scene);
    assert!(text.contains("Under [[Topic]]") && !text.contains("**(new)**"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_page_says_so_and_a_gone_one_has_no_status() {
    let (mut scene, dir) = wide("empty-gone");
    let now = Instant::now();
    // "Evidence" has no text.
    scene.debrief_at(2, now);
    assert!(stop_text(&scene).contains("This page has no text yet · Ctrl+E writes it"), "{}", stop_text(&scene));
    // "Far away" archived: no status, and the gone line.
    scene.debrief_at(1, now);
    std::fs::remove_file(dir.join("pages/far.md")).unwrap();
    scene.reload();
    assert_eq!(scene.status_words(), None);
    assert!(stop_text(&scene).contains("\"Far away\" is gone from the map"), "{}", stop_text(&scene));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_answer_a_fix_and_left_open_read_as_before() {
    let (mut scene, dir) = wide("unchanged");
    let now = Instant::now();
    assert_eq!(stop_text(&scene), "It rests on [[Evidence]].\n\n**Next:** → steps through its 4 stops.");
    scene.debrief_at(3, now);
    assert_eq!(stop_text(&scene), "**Proposed fix (you make it)**\n\nIts date is wrong.\n\nIt's about [[The claim]]. The agent didn't change it; Ctrl+E writes the page.");
    scene.debrief_at(4, now);
    assert_eq!(stop_text(&scene), "**Left open**\n\nCheck the archive.\n\nNo page is named for this: it's a check to make by hand.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_stop_in_a_small_window_reads_in_the_same_order() {
    let (mut scene, dir) = wide("pane-order");
    far_with_a_page(&mut scene, &dir);
    scene.resize(560.0, 480.0, 1.0);
    scene.debrief_at(1, Instant::now());
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
    let text = stop_text(&scene);
    let (body, note, why) = (at(&text, "far away is far"), at(&text, "Why it matters."), at(&text, "Why Delve graded it so"));
    assert!(why < body && body < note, "the grading, the page, then the note:\n{text}");
    assert!(note < at(&text, "**Connects**"), "{text}");
    assert!(scene.status_words().is_some(), "the label as it is now");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Drawn for real: the card's source lines point at the map's ticks
/// while the map is on the stop's page, and not once you walk off.
#[test]
fn source_lines_light_ticks_only_on_the_stops_page() {
    let Some(gpu) = test_gpu() else { return };
    let (mut scene, dir) = wide("source-rows");
    far_with_a_page(&mut scene, &dir);
    let now = Instant::now();
    scene.debrief_at(1, now);
    scene.frame(&gpu, now);
    let numbers: Vec<usize> = scene.source_rows.iter().map(|(_, n)| *n).collect();
    assert_eq!(numbers, (1..=3).collect::<Vec<usize>>(), "the page's three sources on the card");
    scene.go("claim", now, true);
    scene.frame(&gpu, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "walked off: the stop uses the pane");
    assert!(scene.source_rows.is_empty(), "no source row of Far away against the claim's ticks: {:?}", scene.source_rows);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scrolling_stays_inside_the_debrief() {
    let (mut scene, dir) = scene("scroll");
    scene.board.agents.cards = vec![card("1", State::Done, Some("Answer."))];
    scene.card_clicked("1", Instant::now());
    if let Some(p) = scene.debrief.as_mut() {
        p.scroll_max = 300.0;
    }
    scene.scroll_notes(500.0);
    assert_eq!(scene.debrief.as_ref().unwrap().scroll, 300.0, "Page Down and the wheel scroll the debrief, not the notes");
    assert_eq!(scene.notes_scroll, 0.0);
    scene.debrief_scroll(-1000.0);
    assert_eq!(scene.debrief.as_ref().unwrap().scroll, 0.0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Space (a character since winit 0.31) scrolls the stop as Page Down.
#[test]
fn space_scrolls_the_stop_as_page_down() {
    use winit::keyboard::{Key, NamedKey};
    let (mut scene, _dir) = scene("space");
    let now = Instant::now();
    scene.go("topic", now, true);
    assert!(scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now));
    if let Some(p) = scene.debrief.as_mut() {
        p.scroll_max = 3000.0;
    }
    assert!(scene.debrief_key(&Key::Named(NamedKey::PageDown), false, false, false, now));
    let page = scene.debrief_scrolled();
    assert!(page > 0.0, "Page Down scrolls");
    scene.debrief_scroll(-10_000.0);
    assert!(scene.debrief_key(&Key::Character(" ".into()), false, false, false, now));
    assert_eq!(scene.debrief_scrolled(), page, "Space scrolls a page");
}

/// Up and Down scroll the stop on the card; only Left and Right step.
#[test]
fn up_and_down_scroll_left_and_right_step() {
    use winit::keyboard::{Key, NamedKey};
    let (mut scene, dir) = scene("arrows");
    let now = Instant::now();
    scene.go("topic", now, true);
    assert!(scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now));
    if let Some(p) = scene.debrief.as_mut() {
        p.scroll_max = 300.0;
    }
    let at = |s: &Scene| s.debrief.as_ref().unwrap().at;
    assert!(scene.debrief_key(&Key::Named(NamedKey::ArrowDown), false, false, false, now));
    assert_eq!(at(&scene), 0, "Down doesn't step");
    assert_eq!(scene.debrief_scrolled(), READ_STEP, "Down scrolls one step");
    assert!(scene.debrief_key(&Key::Named(NamedKey::ArrowUp), false, false, false, now));
    assert_eq!(at(&scene), 0, "Up doesn't step");
    assert_eq!(scene.debrief_scrolled(), 0.0, "Up scrolls back");
    assert!(scene.debrief_key(&Key::Named(NamedKey::ArrowRight), false, false, false, now));
    assert!(at(&scene) > 0, "Right steps");
    assert!(scene.debrief_key(&Key::Named(NamedKey::ArrowLeft), false, false, false, now));
    assert_eq!(at(&scene), 0, "Left steps back");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the mouse walk's four fixes (Dec 1 2026: "Let's do all four fixes") ----

/// The made-up Ask's question page, and the claim it put under it (its
/// own label and its link's label the agent's), as the run left them.
const ASKED: &str = "---\ntitle: Where did it come from?\nkind: question\nfrom: agent\nparents:\n  - topic\n---\nIt came from the claim.\n";
const ANSWER: &str = "---\ntitle: The first print\nkind: claim\nlabel: agent: documented\nfrom: agent\nparents:\n  - asked | agent: documented\n---\n";

/// A finished Ask under Topic, in the scene's own agents folder (never
/// User's): it made "asked" and "answer", logged and copied as `delve`
/// does under an agent. Nothing is called.
fn ask_run(dir: &std::path::Path, run: &str) -> Card {
    let pages = dir.join("pages");
    let folder = dir.join("agents").join(run);
    std::fs::create_dir_all(folder.join("before")).unwrap();
    std::fs::create_dir_all(folder.join("after")).unwrap();
    let mut log = String::new();
    for (id, text) in [("asked", ASKED), ("answer", ANSWER)] {
        std::fs::write(pages.join(format!("{id}.md")), text).unwrap();
        std::fs::write(folder.join(format!("before/{id}.md.new")), "").unwrap();
        std::fs::write(folder.join(format!("after/{id}.md")), text).unwrap();
        log.push_str(&format!("added\t{id}\nwrote\t{}\n", pages.join(format!("{id}.md")).display()));
    }
    std::fs::write(folder.join("written.log"), log).unwrap();
    let meta = serde_json::json!({ "request": "Where did it come from?", "question": "Where did it come from?", "mode": "ask", "focus": "topic", "focus_title": "Topic", "research": dir, "started": 100 });
    std::fs::write(folder.join("request.json"), meta.to_string()).unwrap();
    std::fs::write(folder.join("exit"), "0").unwrap();
    let mut card = card(run, State::Done, Some("It came from [[The first print]]."));
    card.mode = RunMode::Ask { question: "Where did it come from?".into() };
    card.focus = "topic".into();
    card.added = vec!["asked".into(), "answer".into()];
    card
}

/// The Ask's debrief by hand: the question page (Strong) and its claim (Weak).
fn ask_debrief() -> Debrief {
    let stop = |id: &str, title: &str, grade: Grade| Page { id: id.into(), title: title.into(), note: None, grade, why: Vec::new(), followups: Vec::new(), refused: Vec::new(), reads: Vec::new() };
    Debrief { answer: "It came from [[The first print]].".into(), stops: vec![stop("asked", "Where did it come from?", Grade::Strong), stop("answer", "The first print", Grade::Weak)], fixes: Vec::new(), followups: Vec::new(), links: Default::default() }
}

#[test]
fn keep_all_stays_on_the_card_while_anything_of_the_run_waits() {
    let (mut scene, dir) = scene("keep-all-waits");
    let now = Instant::now();
    let card = ask_run(&dir, "ask-1");
    scene.reload();
    scene.board.agents.cards = vec![card.clone()];
    scene.refresh_records();
    assert!(scene.keep_all_shown("ask-1") && scene.put_back_shown("ask-1"), "fresh from the run: both");
    // K on the question page: it's accepted, and the link label written
    // in the claim's file is confirmed. No file stands as the run left it.
    scene.open_debrief_with(card, ask_debrief(), now);
    scene.debrief_at(1, now);
    scene.debrief_keep();
    scene.refresh_records();
    assert!(file(&dir, "answer").contains("label: agent: documented"), "the claim's own label still waits");
    assert!(scene.keep_all_shown("ask-1"), "the claim's own label waits: KEEP ALL stays");
    assert!(!scene.put_back_shown("ask-1"), "PUT BACK ALL keeps its rule: no file stands as the run left it");
    assert!(scene.keepable("ask-1"), "the card keeps its button row");
    // Pressing it confirms what waits.
    scene.press(super::super::Button::Keep("ask-1".into()), now);
    let answer = file(&dir, "answer");
    assert!(answer.contains("\nlabel: DOCUMENTED\n") && !answer.contains("from: agent"), "{answer}");
    // Nothing left waiting: neither button, as today.
    scene.refresh_records();
    assert!(!scene.keep_all_shown("ask-1") && !scene.put_back_shown("ask-1") && !scene.keepable("ask-1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opening_a_debrief_goes_to_the_runs_page() {
    let (mut scene, dir) = scene("asked-page");
    let now = Instant::now();
    let ask = ask_run(&dir, "ask-2");
    scene.reload();
    // The card's click: the map goes to the question page, at the answer.
    scene.board.agents.cards = vec![ask.clone()];
    scene.go("far", now, true);
    scene.card_clicked("ask-2", now);
    assert_eq!(scene.focus, "asked", "the question page is the centre, on the map and not in a fold");
    assert_eq!(scene.debrief.as_ref().unwrap().at, 0, "at the answer");
    // Ctrl+Shift+A, a new session.
    scene.close_debrief();
    scene.walked.clear();
    scene.go("far", now, true);
    scene.toggle_debrief(now);
    assert_eq!(scene.focus, "asked");
    // The run log's Enter.
    scene.close_debrief();
    scene.walked.clear();
    scene.go("far", now, true);
    scene.toggle_run_log();
    scene.run_log_enter(now);
    assert!(scene.debrief_open());
    assert_eq!(scene.focus, "asked");
    // An Expand, and a `/` run: the run's centre.
    scene.close_debrief();
    let mut expand = card("ex-1", State::Done, Some("x"));
    expand.mode = RunMode::Expand;
    expand.focus = "topic".into();
    scene.go("far", now, true);
    scene.open_debrief_with(expand, by_hand(), now);
    assert_eq!(scene.focus, "topic");
    scene.close_debrief();
    let mut free = card("free-1", State::Done, Some("x"));
    free.focus = "evidence".into();
    scene.go("far", now, true);
    scene.open_debrief_with(free, by_hand(), now);
    assert_eq!(scene.focus, "evidence");
    // Its page gone: the map stays, and Just changed says why.
    scene.close_debrief();
    let mut gone = card("gone-1", State::Done, Some("x"));
    gone.focus = "archived-long-ago".into();
    scene.go("far", now, true);
    scene.said = None;
    scene.open_debrief_with(gone, by_hand(), now);
    assert_eq!(scene.focus, "far", "the map stays");
    assert!(said(&scene).contains("gone"), "{}", said(&scene));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reopening_a_debrief_goes_to_the_first_page_still_waiting() {
    let (mut scene, dir) = scene("reopen");
    let now = Instant::now();
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nfrom: agent\n---\n").unwrap();
    scene.reload();
    let open = |scene: &mut Scene| scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    open(&mut scene);
    assert_eq!(scene.debrief.as_ref().unwrap().at, 0, "first time this session: the answer");
    scene.debrief_at(1, now);
    scene.debrief_keep();
    scene.close_debrief();
    open(&mut scene);
    assert_eq!(scene.debrief.as_ref().unwrap().at, 2, "again: the first page still waiting");
    assert_eq!(scene.focus, "evidence", "the map with it");
    scene.debrief_keep();
    scene.close_debrief();
    open(&mut scene);
    assert_eq!(scene.debrief.as_ref().unwrap().at, 0, "nothing waiting: the answer");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stepping_skips_the_stops_done_before_it_opened() {
    let (mut scene, dir) = scene("skip-done");
    let now = Instant::now();
    // Far away is the user's own page, linked by the run: done at open.
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    let groups_then = groups(scene.debrief.as_ref().unwrap());
    let at = |scene: &Scene| scene.debrief.as_ref().unwrap().at;
    scene.debrief_step(1, now);
    assert_eq!(at(&scene), 2, "→ skips Far away");
    assert_eq!(scene.focus, "evidence");
    scene.debrief_step(-1, now);
    assert_eq!(at(&scene), 0, "← skips it too, back to the answer");
    // Handled after opening: still visited.
    scene.debrief_step(1, now);
    scene.debrief_keep();
    assert!(scene.debrief_ended());
    scene.debrief_step(-1, now);
    scene.debrief_step(1, now);
    assert_eq!(at(&scene), 3, "the fix is never skipped");
    scene.debrief_step(1, now);
    assert_eq!(at(&scene), 4, "nor left open");
    scene.debrief_step(-1, now);
    scene.debrief_step(-1, now);
    assert_eq!(at(&scene), 2, "kept here, it's still visited");
    // The counts stay as today.
    assert_eq!(groups(scene.debrief.as_ref().unwrap()), groups_then);
    assert_eq!(groups_then, vec![("ANSWER", 1, 0), ("STRONG", 1, 1), ("WEAK", 1, 2), ("FIXES", 1, 3), ("LEFT OPEN", 1, 4)]);
    // Every page stop handled at open (reviewed already): nothing skipped.
    scene.close_debrief();
    scene.walked.clear();
    scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now);
    scene.debrief_step(1, now);
    assert_eq!(at(&scene), 1, "the tour walks every stop");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clear_needs_every_stop_visited_and_esc_still_only_closes() {
    use winit::keyboard::{Key, NamedKey};
    let (mut scene, dir) = scene("clear-rules");
    let now = Instant::now();
    let run = card("1", State::Done, Some("It rests on [[Evidence]]."));
    scene.board.agents.cards = vec![run.clone()];
    // Far away is already the user's (done at open, so → skips it); Evidence still waits.
    scene.open_debrief_with(run.clone(), by_hand(), now);
    assert!(scene.clear_refused().is_some(), "clear explains why before every stop is visited");
    // C before visiting every stop leaves both the debrief and the board card.
    assert!(scene.debrief_key(&Key::Character("c".into()), false, false, false, now));
    assert!(scene.debrief_open(), "C before all visited doesn't close");
    assert!(scene.board.agents.cards.iter().any(|c| c.id == "1"), "card stays on the board");
    // Step through every unskipped stop without pressing K, D or Q:
    // 0 (Answer) -> 2 (Evidence, skipping 1 done_at_open) -> 3 (Fix) -> 4 (Left open).
    scene.debrief_step(1, now);
    assert!(scene.clear_refused().is_some(), "still two stops unvisited");
    scene.debrief_step(1, now);
    assert!(scene.clear_refused().is_some(), "still one stop unvisited");
    scene.debrief_step(1, now);
    assert_eq!(scene.clear_refused(), None, "every stop visited (done-at-open skipped counts)");
    // Esc still only closes the debrief; the card stays on What's running.
    assert!(scene.debrief_key(&Key::Named(NamedKey::Escape), false, false, false, now));
    assert!(!scene.debrief_open(), "Esc closes the debrief");
    assert!(scene.board.agents.cards.iter().any(|c| c.id == "1"), "Esc never dismisses the board card");
    // Reopen, walk all stops again, and press C without K/D/Q: dismisses from board,
    // closes the debrief, and leaves unconfirmed labels waiting in Ctrl+R.
    scene.open_debrief_with(run, by_hand(), now);
    // Reopen jumped to first waiting (stop 2); answer (0) and done_at_open (1) are visited.
    scene.debrief_step(1, now);
    scene.debrief_step(1, now);
    assert_eq!(scene.clear_refused(), None);
    assert!(scene.debrief_key(&Key::Character("c".into()), false, false, false, now));
    assert!(!scene.debrief_open(), "C closes the debrief");
    assert!(!scene.board.agents.cards.iter().any(|c| c.id == "1"), "C dismisses the card from What's running");
    assert!(scene.board.agents.history().iter().any(|c| c.id == "1"), "the run stays in the run log");
    assert!(scene.graph.get("evidence").unwrap().proposed, "unconfirmed page still waits in Ctrl+R");
    assert!(said(&scene).contains("Ctrl+R"), "Just changed notes pages still wait in Ctrl+R: {}", said(&scene));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clear_button_and_edge_cases_answer_only_and_from_run_log() {
    use winit::keyboard::Key;
    let (mut scene, dir) = scene("clear-edges");
    let now = Instant::now();
    // 1. Answer-only debrief (0 page/fix/open stops) on the board: clearable immediately.
    let solo = card("solo", State::Done, Some("Answered."));
    scene.board.agents.cards = vec![solo.clone()];
    let empty = crate::debrief::debrief(&scene.graph, &solo);
    scene.open_debrief_with(solo, empty, now);
    assert_eq!(scene.clear_refused(), None, "answer-only debrief has all stops visited on open");
    scene.press(super::super::Button::DebriefDecide(super::choices::Choice::Dismiss), now);
    assert!(!scene.debrief_open(), "Clear button closes the debrief");
    assert!(!scene.board.agents.cards.iter().any(|c| c.id == "solo"), "Clear button dismisses the card");
    assert!(!said(&scene).contains("Ctrl+R"), "no waiting pages: {}", said(&scene));
    // 2. Debrief opened from the run log (not on What's running): clear is dimmed even after all stops visited.
    let old = card("old", State::Done, Some("Old answer."));
    let empty2 = crate::debrief::debrief(&scene.graph, &old);
    scene.open_debrief_with(old, empty2, now);
    assert!(scene.clear_refused().is_some(), "not on What's running: nothing to clear");
    assert!(scene.debrief_key(&Key::Character("c".into()), false, false, false, now));
    assert!(scene.debrief_open(), "C doesn't close a run-log debrief");
    assert!(said(&scene).contains("Esc"), "says Esc closes: {}", said(&scene));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hidden_grading_selection_never_blocks_chat_when_chat_replaces_grading() {
    let Some(gpu) = super::super::tests::gpu() else { return };
    let (mut scene, dir) = scene("grading-vs-chat-sel");
    let now = Instant::now();
    scene.resize(1440.0, 900.0, 1.0);
    let run = card("1", State::Done, Some("It rests on [[Evidence]]."));
    scene.open_debrief_with(run, by_hand(), now);
    // Walk to the Evidence page stop: its grading is under the page and the note.
    scene.debrief_at(2, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "page stop must show its grading in the reader");
    let _ = scene.frame(&gpu, now);

    // Drag-select the grading's own line so the stop has an active clip & selection.
    let gr = scene.layout.notes;
    let words = scene.debrief_words_rect();
    let mut selected_y = None;
    for dy_off in (4..words.h as i32).step_by(8) {
        let y = words.y + dy_off as f32;
        if scene.text_mouse_down(words.x + 2.0, y, now) {
            scene.text_mouse_drag(words.x + 280.0, y);
            scene.text_mouse_up();
            scene.copied = None;
            if scene.copy_text_selection() && scene.copied.as_deref().is_some_and(|c| c.contains("Why Delve graded it so")) {
                selected_y = Some(y);
                break;
            }
        }
    }
    let selected_y = selected_y.expect("precondition: must select the grading's prose");
    let grading_text = scene.copied.clone().unwrap();

    // Open Chat over the same side-pane rect (PaneShows::Chat, replacing Grading).
    scene.toggle_chat();
    assert_eq!(scene.pane_shows(), PaneShows::Chat, "Chat must replace Grading in the side pane");
    if let Some(chat) = scene.chat.as_mut() {
        chat.chat.turns.push(crate::models::Turn {
            who: crate::models::Who::User,
            text: "Fresh chat message over grading.".into(),
        });
    }
    let _ = scene.frame(&gpu, now);

    // 1. Ctrl+C must NOT copy the now-hidden Grading selection.
    scene.copied = None;
    let copied = scene.copy_text_selection();
    assert!(
        !copied || scene.copied.as_deref() != Some(grading_text.as_str()),
        "Ctrl+C while Chat covers Grading must not copy hidden grading prose: {:?}",
        scene.copied
    );

    // 2. Pressing & dragging in Chat at the exact same y must select Chat, not stale grading_sel.
    let pad = if gr.w >= 600.0 { 28.0 } else { 16.0 };
    let mut got_chat = false;
    for dy_off in (50..=180).step_by(10) {
        let cy = gr.y + dy_off as f32;
        if scene.text_mouse_down(gr.x + pad, cy, now) {
            scene.text_mouse_drag(gr.x + pad + 320.0, cy);
            scene.text_mouse_up();
            scene.copied = None;
            if scene.copy_text_selection() && scene.copied.as_deref() == Some("Fresh chat message over grading.") {
                got_chat = true;
                break;
            }
        }
    }
    assert!(got_chat, "dragging inside Chat after Grading must select and copy Chat text (last y tested near {selected_y})");

    // Case (b) & (c): Docked debrief on a short window (< SPLIT_MIN) with body prose selected:
    // opening Settings or switching to Chat (`PaneShows::Chat`) must NOT copy or click stale `body_sel`.
    scene.toggle_chat();
    assert!(scene.chat.is_none());
    scene.resize(1440.0, 560.0, 1.0);
    scene.debrief_at(0, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "short window answer stop shows docked Debrief");
    let _ = scene.frame(&gpu, now);
    let dr = scene.layout.notes;
    assert!(dr.h < super::SPLIT_MIN, "notes height ({}) must be below SPLIT_MIN", dr.h);
    let body_clip = scene.debrief.as_ref().unwrap().body_sel.clip;
    assert!(body_clip.w > 20.0 && body_clip.h > 10.0, "docked Debrief body must have non-empty clip: {body_clip:?}");
    let body_y = body_clip.y + 8.0;
    assert!(scene.text_mouse_down(body_clip.x + 2.0, body_y, now), "press inside docked Debrief body must hit: clip={body_clip:?}");
    scene.text_mouse_drag(body_clip.x + 260.0, body_y);
    scene.text_mouse_up();
    scene.copied = None;
    assert!(scene.copy_text_selection(), "precondition: must copy docked Debrief body prose");
    let body_text = scene.copied.clone().unwrap();

    // Case (c): Settings covers docked Debrief -> must not hit stale body_sel or copy hidden body prose.
    scene.toggle_settings();
    assert_eq!(scene.pane_shows(), PaneShows::Settings);
    let _ = scene.frame(&gpu, now);
    scene.copied = None;
    assert!(
        !scene.copy_text_selection() || scene.copied.as_deref() != Some(body_text.as_str()),
        "Ctrl+C while Settings covers docked Debrief must not copy hidden body prose"
    );
    assert!(
        !scene.text_mouse_down(dr.x + 20.0, body_y, now),
        "click in Settings must not hit stale Debrief body_sel"
    );
    scene.toggle_settings();

    // Case (b): Chat open alongside docked Debrief with chat_keys = true -> PaneShows::Chat.
    // Pressing inside Chat at `body_y` must NOT hit stale body_sel and must NOT flip back to Debrief!
    let _ = scene.frame(&gpu, now);
    scene.toggle_chat();
    scene.debrief_chat_keys(true);
    assert_eq!(scene.pane_shows(), PaneShows::Chat, "short window with chat_keys=true shows Chat over docked Debrief");
    let _ = scene.frame(&gpu, now);
    scene.copied = None;
    assert!(
        !scene.copy_text_selection() || scene.copied.as_deref() != Some(body_text.as_str()),
        "Ctrl+C while Chat covers docked Debrief must not copy hidden body prose"
    );
    let _ = scene.text_mouse_down(dr.x + 20.0, body_y, now);
    assert_eq!(
        scene.pane_shows(),
        PaneShows::Chat,
        "pressing in Chat over docked Debrief must not flip pane back to Debrief"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Plan 9.3d: a double-click in a debrief or the chat still selects a word
/// there; writing (a double-click on a thought's own text) doesn't open.
#[test]
fn a_double_click_in_a_debrief_or_the_chat_only_selects_a_word() {
    let Some(gpu) = super::super::tests::gpu() else { return };
    let (mut scene, _dir) = scene("double-click-word");
    let start = Instant::now();
    scene.open_debrief_with(card("1", State::Done, Some("It rests on [[Evidence]].")), by_hand(), start);
    let _ = scene.frame(&gpu, start);
    let mut tries = 0u64;
    // A double-click somewhere in the pane that selects one word.
    let mut word_in_pane = |scene: &mut Scene| {
        let r = scene.layout.notes;
        for dy in (12..=(r.h as i32 - 12).max(12)).step_by(6) {
            for dx in [24.0, 36.0, 52.0, 80.0, 120.0] {
                tries += 1;
                let (x, y) = (r.x + dx, r.y + dy as f32);
                let t = start + std::time::Duration::from_secs(tries);
                if !scene.text_mouse_down(x, y, t) {
                    continue;
                }
                scene.text_mouse_up();
                if !scene.text_mouse_down(x, y, t + std::time::Duration::from_millis(120)) {
                    continue;
                }
                scene.text_mouse_up();
                scene.copied = None;
                if scene.copy_text_selection() && scene.copied.as_deref().is_some_and(|c| !c.is_empty() && c.chars().all(char::is_alphanumeric)) {
                    return scene.copied.clone();
                }
            }
        }
        None
    };
    assert!(word_in_pane(&mut scene).is_some(), "a word in the debrief is double-clicked");
    assert!(scene.edit.is_none(), "the debrief's word doesn't open writing");
    scene.toggle_chat();
    if let Some(chat) = scene.chat.as_mut() {
        chat.chat.turns.push(crate::models::Turn { who: Who::User, text: "Fresh chat words over here.".into() });
    }
    scene.debrief_chat_keys(true);
    let _ = scene.frame(&gpu, start);
    assert!(word_in_pane(&mut scene).is_some(), "a word in the chat is double-clicked");
    assert!(scene.edit.is_none(), "the chat's word doesn't open writing");
}

/// Step 7.7a: a stop's refused line (`delve report refused … --page`) is
/// drawn under its own Refused heading, in its sort's words, from the run's own
/// `report.jsonl`. (The card's Markdown is laid out as glyph pieces, which
/// `drew` doesn't see, so this reads the stop's Markdown as the follow-up
/// tests above do.)
#[test]
fn a_stop_draws_its_refused_line() {
    let (mut scene, dir) = scene("refused");
    scene.resize(2560.0, 1400.0, 1.0);
    let now = Instant::now();
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let report = "{\"t\":\"page\",\"id\":\"evidence\",\"note\":\"Why it matters.\"}\n{\"t\":\"refused\",\"text\":\"Lewin to engineering of consent\",\"sort\":\"no-record\",\"id\":\"evidence\"}\n";
    std::fs::write(dir.join("run/report.jsonl"), report).unwrap();
    let mut done = card("1", State::Done, Some("It rests on [[Evidence]]."));
    done.added = vec!["evidence".into()];
    let debrief = crate::debrief::debrief_in(&scene.graph, &done, &dir.join("run"));
    assert!(scene.open_debrief_with(done, debrief, now));
    scene.debrief_at(1, now);
    let text = stop_text(&scene);
    assert!(at(&text, "**Refused**") < at(&text, "- Refused (no record found): Lewin to engineering of consent"), "under its own heading:\n{text}");
    assert!(at(&text, "Why it matters.") < at(&text, "Refused (no record found)"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opens the debrief of a run that added `added` and whose `report.jsonl`
/// is `lines`, at stop `n`.
fn open_report(scene: &mut Scene, dir: &std::path::Path, added: &str, lines: &[&str], n: usize, now: Instant) {
    std::fs::create_dir_all(dir.join("run")).unwrap();
    std::fs::write(dir.join("run/report.jsonl"), lines.join("\n") + "\n").unwrap();
    let mut done = card("1", State::Done, Some("It rests on [[Evidence]]."));
    done.added = vec![added.into()];
    let debrief = crate::debrief::debrief_in(&scene.graph, &done, &dir.join("run"));
    assert!(scene.open_debrief_with(done, debrief, now));
    scene.debrief_at(n, now);
}

/// 7.7a review: a refusal is a link the run chose not to make, so Q never
/// makes it a page (that's H, in 7.7b). On a stop whose only line is a
/// refusal, Q writes nothing, says why, and its button is off.
#[test]
fn q_makes_nothing_of_a_refused_line() {
    let (mut scene, dir) = scene("q-refused");
    let now = Instant::now();
    let page = "{\"t\":\"page\",\"id\":\"evidence\",\"note\":\"Why it matters.\"}";
    let refused = "{\"t\":\"refused\",\"text\":\"Lewin to engineering of consent\",\"sort\":\"no-record\",\"id\":\"evidence\"}";
    open_report(&mut scene, &dir, "evidence", &[page, refused], 1, now);
    let before = file(&dir, "evidence");
    let kids = scene.graph.neighbours("evidence").children.len();
    assert!(!scene.debrief_can().2, "Q is off on a stop with only a refusal");
    scene.debrief_question();
    assert_eq!(scene.graph.neighbours("evidence").children.len(), kids, "no page made");
    assert_eq!(file(&dir, "evidence"), before);
    assert!(said(&scene).contains("refus"), "says why: {}", said(&scene));
    // A refusal, then a follow-up: Q makes the follow-up, never the refusal.
    let followup = "{\"t\":\"followup\",\"text\":\"Who first said it?\",\"id\":\"evidence\"}";
    open_report(&mut scene, &dir, "evidence", &[page, refused, followup], 1, now);
    assert!(scene.debrief_can().2, "Q is on: there's a follow-up");
    scene.debrief_question();
    let titles: Vec<String> = scene.graph.neighbours("evidence").children.iter().filter_map(|k| scene.graph.get(&k.id)).map(|p| p.title.clone()).collect();
    assert!(titles.iter().any(|t| t == "Who first said it?"), "{titles:?}");
    assert!(!titles.iter().any(|t| t.contains("Lewin")), "{titles:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 7.7a review: refusals are drawn under their own heading, not under
/// "Follow up (Q makes one a question under it)".
#[test]
fn a_refusal_is_drawn_apart_from_the_follow_ups() {
    let (mut scene, dir) = scene("refused-apart");
    let now = Instant::now();
    let page = "{\"t\":\"page\",\"id\":\"evidence\",\"note\":\"Why it matters.\"}";
    let refused = "{\"t\":\"refused\",\"text\":\"Lewin to engineering of consent\",\"sort\":\"no-record\",\"id\":\"evidence\"}";
    open_report(&mut scene, &dir, "evidence", &[page, refused], 1, now);
    let text = stop_text(&scene);
    assert!(!text.contains("**Follow up**"), "no follow-up heading with only a refusal:\n{text}");
    assert!(at(&text, "**Refused**") < at(&text, "- Refused (no record found): Lewin to engineering of consent"), "{text}");
    let followup = "{\"t\":\"followup\",\"text\":\"Who first said it?\",\"id\":\"evidence\"}";
    open_report(&mut scene, &dir, "evidence", &[page, refused, followup], 1, now);
    let text = stop_text(&scene);
    let (follow, refusals) = (at(&text, "**Follow up**"), at(&text, "**Refused**"));
    assert!(follow < at(&text, "- Who first said it?") && at(&text, "- Who first said it?") < refusals, "{text}");
    assert!(refusals < at(&text, "- Refused (no record found)"), "{text}");
    // The reply's context tells them apart too.
    let loaded = scene.debrief.as_ref().unwrap().loaded();
    assert!(loaded.stops[1].contains("(follow up: Who first said it?)") && loaded.stops[1].contains("(refused: Refused (no record found)"), "{:?}", loaded.stops);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 7.7a review: a refusal about a page that's there but isn't a stop is
/// left open, and both the card and the reply's context name that page.
#[test]
fn a_refusal_about_a_page_that_isnt_a_stop_names_it() {
    let (mut scene, dir) = scene("refused-elsewhere");
    let now = Instant::now();
    let page = "{\"t\":\"page\",\"id\":\"far\",\"note\":\"Why it matters.\"}";
    let refused = "{\"t\":\"refused\",\"text\":\"A tie to the CPI\",\"sort\":\"ruled-out\",\"id\":\"evidence\"}";
    open_report(&mut scene, &dir, "far", &[page, refused], 2, now);
    let text = stop_text(&scene);
    assert!(text.contains("It's about [[Evidence]], which isn't a stop in this run."), "{text}");
    assert!(!text.contains("No page is named"), "{text}");
    let loaded = scene.debrief.as_ref().unwrap().loaded();
    assert!(loaded.stops[2].contains("about \"Evidence\" [evidence], which isn't a stop in this run"), "{:?}", loaded.stops);
    // K there writes nothing and says what it's about.
    scene.debrief_keep();
    assert!(said(&scene).contains("left open about Evidence; nothing to keep"), "{}", said(&scene));
    // The card's drawn title names it too (7.7a review 2), not "about no page".
    let Some(gpu) = test_gpu() else { return };
    scene.frame(&gpu, now);
    assert!(scene.drew("Left open, about Evidence"), "{}", scene.drawn_text());
    assert!(!scene.drew("about no page"), "{}", scene.drawn_text());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The screen's words read at 4.5:1 and its marks at 3:1 in every built-in
/// theme and palette: the left side's, the row being read on its violet
/// ground included, and the stop's on the reading ground.
#[test]
fn the_screen_reads_in_every_theme() {
    let registry = crate::themes::Registry::built_in();
    let mut themes: Vec<(String, Theme)> = registry.names().into_iter().filter_map(|n| Some((n.to_string(), registry.get(n)?.theme.clone().ok()?))).collect();
    assert!(themes.len() >= 4, "{}", themes.len());
    themes.push(("base dark".into(), crate::theme::Palette::Dark.theme()));
    themes.push(("base light".into(), crate::theme::Palette::Light.theme()));
    let mut faint = Vec::new();
    for (name, theme) in &themes {
        let t = theme;
        let stop = [("agent", t.agent), ("alarm", t.alarm), ("dim", t.dim), ("ink2", t.ink2), ("ink_bright", t.ink_bright), ("label_disputed", t.label_disputed), ("label_documented", t.label_documented), ("notes", t.notes), ("link", t.link)];
        let stop = stop.map(|(what, ink)| (format!("words: the stop's {what}"), crate::theme::contrast(ink, t.screen), 4.5));
        for (what, ratio, needed) in nav_row::contrasts(theme).into_iter().chain(stop) {
            if ratio < needed {
                faint.push(format!("{name}: {what} {ratio:.2}, needs {needed}"));
            }
        }
    }
    assert!(faint.is_empty(), "{faint:#?}");
}
