    use super::*;
    use crate::models::Who;
    use crate::plex::{Group, Selection};
    use crate::scene::{Find, Mode};

    #[test]
    fn the_chat_holds_the_map_keys_that_write() {
        use winit::keyboard::{Key, NamedKey};
        let ch = |c: &str| Key::Character(c.into());
        let named = Key::Named;
        // Held while typing in the chat: undo, writing keys, Ctrl+arrows.
        for key in [ch("z"), ch("Z"), ch("l"), ch(";"), ch(":"), ch("/"), ch("?"), named(NamedKey::ArrowLeft), named(NamedKey::ArrowRight), named(NamedKey::ArrowUp), named(NamedKey::ArrowDown)] {
            assert!(held_in_chat(&key, true), "{key:?}");
            assert!(!held_in_chat(&key, false), "plain {key:?} is the chat's or the map's");
        }
        // Still the map's: finding, moving, opening on purpose, holding.
        for key in [ch("k"), ch("m"), ch("n"), ch("c"), ch("o"), ch("e"), named(NamedKey::Enter), named(NamedKey::Backspace), named(NamedKey::Home)] {
            assert!(!held_in_chat(&key, true), "{key:?}");
        }
    }

    /// Library › Topic › Claim (with a child and a jump), a page an agent
    /// made with Opus, and one far away. Nothing here is ever called.
    fn library(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("chat-{name}"));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
        let pages = [
            ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n"),
            ("claim", "---\ntitle: The claim\nkind: claim\nlabel: DOCUMENTED\nparents:\n  - topic\nchildren:\n  - evidence | agent claude/claude-sonnet-5-5: DISPUTED\njumps:\n  - other\n---\nThe claim.\n"),
            ("evidence", "---\ntitle: Evidence\nkind: claim\nfrom: agent\nmodel: claude/claude-opus-5-5\n---\n"),
            ("other", "---\ntitle: Other\n---\n"),
            ("far", "---\ntitle: Far away\n---\n"),
        ];
        for (id, text) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
        }
        dir
    }

    /// A scene on `library(name)` that keeps calls instead of making them.
    fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = library(name);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.dry = Some(Dry::default());
        scene.lens_file = dir.join("state/lens");
        scene.motion = false;
        (scene, dir)
    }

    fn type_and_send(scene: &mut Scene, text: &str) -> bool {
        scene.chat.as_mut().unwrap().input.set_text(text);
        scene.chat_send()
    }

    fn done(text: &str) -> Vec<Event> {
        vec![Event::Text(text.into()), Event::Done { model: "claude/claude-sonnet-5-5".into() }]
    }

    /// At 560 × 480 the chat leaves the die its hub alone: a selected child
    /// can't stay selected unseen (it would go with the message, and Enter
    /// would open it), and a reply's SELECT can't pick a hidden one.
    #[test]
    fn a_hidden_side_holds_no_selection() {
        let (mut scene, _dir) = scene("hidden");
        scene.go("claim", Instant::now(), true);
        scene.resize(560.0, 480.0, 1.0);
        assert!(scene.select(Group::Children, "evidence"), "seen without the chat");
        scene.toggle_chat();
        assert!(scene.layout.hidden.iter().any(|(g, _)| *g == Group::Children), "the hub alone");
        assert_eq!(scene.selection, Selection::Center, "the unseen child is let go");
        assert!(!scene.select(Group::Children, "evidence"), "and can't be picked while hidden");
    }

    /// The box's text is reading text (Nov 29 2026): it follows the reading
    /// size, not the UI's, and the box grows with it (36 at 100%).
    #[test]
    fn the_box_follows_the_reading_size() {
        let (mut scene, dir) = scene("input-size");
        scene.resize(1440.0, 900.0, 1.0);
        const { assert!(INPUT_LOOK.reading) };
        assert_eq!((scene.px(INPUT_LOOK).size, scene.chat_input_h()), (15.0, 36.0), "as before at 100%");
        scene.settings.reading_size = 160;
        scene.apply_sizes();
        assert_eq!((scene.px(INPUT_LOOK).size, scene.chat_input_h()), (24.0, 45.0));
        // A larger UI alone doesn't change the box's text.
        scene.settings.reading_size = 100;
        scene.settings.ui_size = 150;
        scene.apply_sizes();
        assert_eq!(scene.px(INPUT_LOOK).size, 15.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One key through the chat's typing keys, as the window sends it.
    fn chat_key(scene: &mut Scene, key: winit::keyboard::Key) -> Option<super::super::side_pane::PaneTook> {
        let no_paste = || None;
        let press = super::super::side_pane::PanePress { key: &key, text: None, ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &no_paste, add: crate::app::add_text };
        scene.chat_typing_key(&press)
    }

    fn said(scene: &Scene) -> String {
        scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
    }

    /// Dec 8 2026: Esc steps back one thing at a time (a reply on
    /// its way, then what's typed), and then leaves the chat. An empty
    /// chat closes at once; a chat with something said asks for a second
    /// Esc, since closing throws it away.
    #[test]
    fn esc_steps_back_then_closes_the_chat() {
        use winit::keyboard::{Key, NamedKey};
        let esc = || Key::Named(NamedKey::Escape);

        // 1. Nothing said, nothing typed: one Esc closes.
        let (mut scene, _dir) = scene("esc-empty");
        scene.toggle_chat();
        assert!(chat_key(&mut scene, esc()).is_some(), "Esc is the chat's");
        assert!(!scene.chat_open(), "an empty chat closes on the first Esc");

        // 2. Typed, nothing said: Esc clears the box, the next closes.
        scene.toggle_chat();
        scene.chat.as_mut().unwrap().input.set_text("half a question");
        assert!(chat_key(&mut scene, esc()).is_some());
        assert!(scene.chat_open() && scene.chat.as_ref().unwrap().input.is_empty(), "the first Esc clears what's typed");
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open(), "then Esc closes the empty chat");

        // 3. A reply on its way: Esc stops it; then a chat with something
        // said asks first, and the second Esc closes.
        scene.toggle_chat();
        assert!(type_and_send(&mut scene, "What's here?"));
        assert!(scene.chat_waiting());
        chat_key(&mut scene, esc());
        assert!(scene.chat_open() && !scene.chat_waiting(), "the first Esc stops the reply");
        chat_key(&mut scene, esc());
        assert!(scene.chat_open(), "a chat with something said doesn't close on one Esc");
        assert!(said(&scene).contains("Esc again closes the chat"), "Just changed says so: {:?}", said(&scene));
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open(), "the second Esc closes it");

        // 4. Any other key between the two cancels the ask.
        scene.toggle_chat();
        assert!(type_and_send(&mut scene, "What's here?"));
        scene.chat_feed(done("Two pages."), Instant::now());
        assert!(!scene.chat_waiting());
        chat_key(&mut scene, esc());
        assert!(scene.chat_open());
        chat_key(&mut scene, Key::Named(NamedKey::ArrowLeft));
        assert!(!said(&scene).contains("Esc again"), "the cancelled ask isn't left on screen");
        chat_key(&mut scene, esc());
        assert!(scene.chat_open(), "an arrow between the two Escs starts the ask again");
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open());

        // 5. Typed text in a chat with something said: Esc clears it first,
        // without counting as the ask.
        scene.toggle_chat();
        assert!(type_and_send(&mut scene, "What's here?"));
        scene.chat_feed(done("Two pages."), Instant::now());
        scene.chat.as_mut().unwrap().input.set_text("and below?");
        chat_key(&mut scene, esc());
        assert!(scene.chat_open() && scene.chat.as_ref().unwrap().input.is_empty());
        chat_key(&mut scene, esc());
        assert!(scene.chat_open(), "clearing the box wasn't the first of the two");
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open());
        assert!(!said(&scene).contains("Esc again"), "the closed chat's ask leaves Just changed");

        // 6. The ask holds only while its line shows: timed out (or
        // replaced), the next Esc asks again.
        scene.toggle_chat();
        assert!(type_and_send(&mut scene, "What's here?"));
        scene.chat_feed(done("Two pages."), Instant::now());
        chat_key(&mut scene, esc());
        scene.said = None;
        chat_key(&mut scene, esc());
        assert!(scene.chat_open(), "an ask whose line is gone doesn't close");
        assert!(said(&scene).contains("Esc again closes the chat"), "it asks again");
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open());

        // 7. Dictation between the two (no key): Esc clears the box, and
        // the ask and its line go with it.
        scene.toggle_chat();
        assert!(type_and_send(&mut scene, "What's here?"));
        scene.chat_feed(done("Two pages."), Instant::now());
        chat_key(&mut scene, esc());
        scene.chat.as_mut().unwrap().input.set_text("dictated");
        chat_key(&mut scene, esc());
        assert!(scene.chat_open() && scene.chat.as_ref().unwrap().input.is_empty());
        assert!(!said(&scene).contains("Esc again"), "the used-up ask isn't left on screen");
        chat_key(&mut scene, esc());
        assert!(scene.chat_open(), "this Esc asks again");
        chat_key(&mut scene, esc());
        assert!(!scene.chat_open());
    }

    #[test]
    fn ctrl_j_opens_a_fresh_chat_and_closes_it() {
        let (mut scene, dir) = scene("open");
        assert!(!scene.chat_open());
        scene.toggle_chat();
        assert!(scene.chat_open());
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-sonnet-5-5", "Sonnet by default");
        assert!(type_and_send(&mut scene, "What's here?"));
        assert!(scene.chat_waiting());
        // Closing stops the call on its way (a real one is dropped, which
        // stops it) and brings the notes back.
        scene.toggle_chat();
        assert!(!scene.chat_open() && !scene.chat_waiting());
        scene.toggle_chat();
        assert!(scene.chat.as_ref().unwrap().chat.turns.is_empty(), "each open starts fresh");
        // Nothing typed: Enter isn't the chat's (it opens the selection).
        assert!(!scene.chat_send());
        // The editor shares the panel: refused while the chat is open.
        scene.go("claim", Instant::now(), true);
        scene.start_edit();
        assert!(scene.edit.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closing_the_chat_ends_a_real_call() {
        let (mut scene, dir) = scene("close-real");
        scene.toggle_chat();
        // A harmless process standing in for a model's CLI, started the
        // way a real call is (its own group), mid-reply.
        let run = models::stand_in("sleep 30");
        let group = run.group();
        scene.chat.as_mut().unwrap().pending = Some(Pending { run: Some(run), events: Vec::new(), step: None });
        assert!(scene.chat_waiting() && models::group_alive(group));
        let at = Instant::now();
        scene.toggle_chat();
        assert!(at.elapsed() < Duration::from_secs(1), "closing doesn't hold the window: {:?}", at.elapsed());
        assert!(!scene.chat_open());
        let until = Instant::now() + Duration::from_secs(3);
        while models::group_alive(group) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!models::group_alive(group), "the process is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reply_ending_under_an_open_box_names_its_moves_instead() {
        let (mut scene, dir) = scene("held");
        let now = Instant::now();
        scene.go("topic", now, true);
        scene.toggle_chat();
        // Find opened while the reply streamed: nothing moves under it.
        type_and_send(&mut scene, "Take me to the claim");
        scene.find = Some(Find::with_query(Mode::Go, "evid"));
        scene.chat_feed(done("Going there.\nGO claim\nFIND vatican council"), now);
        assert_eq!(scene.focus, "topic");
        assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("evid"), "user's box kept");
        let last = scene.chat.as_ref().unwrap().chat.turns.last().unwrap().text.clone();
        assert_eq!(last, "Not played, because a box was open: go to \"The claim\" · find \"vatican council\".");
        // The Expand box with its model list open: GO would move the
        // centre under it, so Enter would expand another page.
        scene.find = None;
        scene.start_expand();
        scene.open_picker(Picking::Expand);
        type_and_send(&mut scene, "And there?");
        scene.chat_feed(done("GO claim"), now);
        assert_eq!(scene.focus, "topic");
        assert!(scene.picker.is_some() && scene.box_picking() == Some(Picking::Expand));
        // With nothing open, the moves play.
        scene.picker = None;
        scene.find = None;
        type_and_send(&mut scene, "Now?");
        scene.chat_feed(done("GO claim"), now);
        assert_eq!(scene.focus, "claim");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_message_goes_with_the_page_and_the_selection() {
        let (mut scene, dir) = scene("send");
        let now = Instant::now();
        scene.go("topic", now, true);
        scene.go("claim", now, true);
        assert!(scene.select(Group::Children, "evidence"));
        scene.toggle_chat();
        type_and_send(&mut scene, "  Is the evidence solid?  ");
        let dry = scene.dry.as_ref().unwrap();
        let (call, model) = &dry.calls[0];
        assert_eq!(model.name(), "claude/claude-sonnet-5-5");
        assert_eq!(call.mode, models::Mode::Chat);
        assert!(call.context.starts_with("The user is on: \"The claim\" [claim]"), "{}", call.context);
        assert!(call.context.contains("Trail: Library [library] › Topic [topic] › The claim [claim]"), "the window's trail: {}", call.context);
        assert!(call.context.contains("Selected: \"Evidence\" [evidence]"), "{}", call.context);
        assert_eq!(call.transcript.last().map(|t| (&t.who, t.text.as_str())), Some((&Who::User, "Is the evidence solid?")));
        assert!(scene.chat.as_ref().unwrap().input.is_empty(), "the box empties once sent");
        // A second message while the first is on its way is held back.
        assert!(type_and_send(&mut scene, "And?"));
        assert_eq!(scene.dry.as_ref().unwrap().calls.len(), 1);
        assert_eq!(scene.chat.as_ref().unwrap().input.as_str(), "And?", "kept in the box");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reply_streams_in_then_its_moves_are_played() {
        let (mut scene, dir) = scene("moves");
        let now = Instant::now();
        scene.go("topic", now, true);
        scene.toggle_chat();
        type_and_send(&mut scene, "Take me to the claim");
        // Streaming: the words show as they come, the move lines don't.
        scene.chat_feed(vec![Event::Step("delve show topic".into()), Event::Text("Going there.\nGO cla".into())], now);
        assert!(scene.chat_waiting());
        assert_eq!(scene.chat.as_ref().unwrap().streamed(), "Going there.");
        scene.chat_feed(vec![Event::Text("im\nSELECT evidence\n".into()), Event::Done { model: "claude/claude-sonnet-5-5".into() }], now);
        assert!(!scene.chat_waiting());
        assert_eq!(scene.focus, "claim", "GO zooms there like a click");
        assert_eq!(scene.history.last().map(String::as_str), Some("topic"), "in history, so Backspace comes back");
        assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("evidence"), "SELECT after the GO");
        let turns = &scene.chat.as_ref().unwrap().chat.turns;
        assert_eq!(turns.last().unwrap().text, "Going there.");

        // Refused moves move nothing and say so in the chat; FIND opens Find.
        type_and_send(&mut scene, "And the Vatican page?");
        scene.chat_feed(done("Not here.\nGO vatican\nSELECT far\nFIND vatican council"), now);
        assert_eq!(scene.focus, "claim");
        let notes: Vec<String> = scene.chat.as_ref().unwrap().chat.turns.iter().filter(|t| t.who == Who::Note).map(|t| t.text.clone()).collect();
        assert_eq!(notes, ["No page called 'vatican'; nothing moved", "\"Far away\" isn't on the map around \"The claim\"; nothing selected"]);
        assert_eq!(scene.find.as_ref().map(|f| (f.mode, f.query())), Some((Mode::Go, "vatican council")));

        // An error is Delve's own line, in words.
        scene.find = None;
        type_and_send(&mut scene, "Hello?");
        scene.chat_feed(vec![Event::Error("no answer after 5 minutes; stopped".into())], now);
        assert_eq!(scene.chat.as_ref().unwrap().chat.turns.last().unwrap().text, "claude/claude-sonnet-5-5 stopped: no answer after 5 minutes; stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn esc_stops_a_reply_and_keeps_what_came() {
        let (mut scene, dir) = scene("stop");
        scene.toggle_chat();
        assert!(!scene.chat_stop(), "nothing to stop");
        type_and_send(&mut scene, "Tell me everything");
        scene.chat_feed(vec![Event::Text("First,\nGO claim".into())], Instant::now());
        assert!(scene.chat_stop());
        assert!(!scene.chat_waiting());
        let turns: Vec<(Who, String)> = scene.chat.as_ref().unwrap().chat.turns.iter().map(|t| (t.who.clone(), t.text.clone())).collect();
        assert_eq!(turns[1..], [(Who::Model(navigator::default_model()), "First,".to_string()), (Who::Note, "Stopped.".to_string())]);
        assert_eq!(scene.focus, "library", "a stopped reply plays no moves");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_swap_keeps_the_chat_and_the_next_message_goes_to_the_new_model() {
        let (mut scene, dir) = scene("swap");
        scene.toggle_chat();
        type_and_send(&mut scene, "What's missing?");
        // No swap while a reply is on its way.
        scene.next_model(Picking::Chat);
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-sonnet-5-5");
        scene.chat_feed(done("A source."), Instant::now());
        // Ctrl+M: the next model that can be picked (Opus, after Sonnet).
        scene.next_model(Picking::Chat);
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-opus-5-5");
        type_and_send(&mut scene, "Which one?");
        let (call, model) = scene.dry.as_ref().unwrap().calls.last().unwrap();
        assert_eq!(model.name(), "claude/claude-opus-5-5");
        let said: Vec<&str> = call.transcript.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(said, ["What's missing?", "A source.", "Now talking to claude/claude-opus-5-5", "Which one?"]);
        // Round the list, skipping what can't be picked: Haiku, then back to Sonnet.
        scene.chat_feed(done("The minutes."), Instant::now());
        scene.next_model(Picking::Chat);
        scene.next_model(Picking::Chat);
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-sonnet-5-5");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_locked_backends_can_be_picked_in_the_window() {
        let (mut scene, dir) = scene("pick");
        scene.shot_sign_ins();
        scene.toggle_chat();
        let offers = scene.offers(Picking::Chat);
        assert_eq!(offers.iter().filter(|o| o.pickable()).map(|o| o.model.backend).collect::<Vec<_>>(), [Backend::Claude; 3]);
        let why = |b: Backend| offers.iter().find(|o| o.model.backend == b).and_then(|o| o.why.clone()).unwrap();
        assert_eq!(why(Backend::Codex), "not signed in: codex login");
        assert_eq!(why(Backend::Gemini), "closed: web search can't be turned off");
        assert_eq!(why(Backend::Grok), "not proved yet");
        // A greyed one can't be picked, by click or by Enter: it says why.
        assert!(!scene.pick_model(Picking::Chat, ModelId::new(Backend::Codex, "gpt-5.5")));
        scene.open_picker(Picking::Chat);
        let codex = offers.iter().position(|o| o.model.backend == Backend::Codex).unwrap();
        scene.picker_choose(Some(codex));
        assert!(scene.picker.is_some(), "still open");
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-sonnet-5-5");
        scene.picker_choose(Some(1));
        assert!(scene.picker.is_none());
        assert_eq!(scene.picked(Picking::Chat).name(), "claude/claude-opus-5-5");
        // The models can't ask past their sign-in: a chat on a backend
        // that isn't signed in is refused in the chat, and nothing goes out.
        scene.sign_ins.got.insert(Backend::Claude, SignIn::NeedsSignIn(Backend::Claude.sign_in_hint().into()));
        type_and_send(&mut scene, "Hi");
        assert!(scene.dry.as_ref().unwrap().calls.is_empty());
        assert!(scene.chat.as_ref().unwrap().chat.turns.last().unwrap().text.contains("not signed in: claude auth login"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_and_ask_run_on_the_picked_model() {
        let (mut scene, dir) = scene("runs");
        scene.go("claim", Instant::now(), true);
        // Ctrl+Shift+E opens its box on Opus; Ctrl+M steps; Enter starts.
        scene.start_expand();
        assert_eq!(scene.box_picking(), Some(Picking::Expand));
        assert_eq!(scene.picked(Picking::Expand).name(), "claude/claude-opus-5-5");
        scene.next_model(Picking::Expand);
        scene.find_choose(Instant::now());
        // The ? box keeps its own model (Opus).
        scene.start_ask_box();
        assert_eq!(scene.box_picking(), Some(Picking::Ask));
        scene.find.as_mut().unwrap().set_query("Who paid for it?");
        scene.find_choose(Instant::now());
        // Not Expand's limits: refused, never run.
        assert!(!scene.pick_model(Picking::Expand, ModelId::new(Backend::Grok, models::DEFAULT)));
        let runs: Vec<(String, String)> = scene.dry.as_ref().unwrap().runs.iter().map(|(what, m)| (what.clone(), m.name())).collect();
        assert_eq!(runs, [("expand".to_string(), "claude/claude-sonnet-5-5".to_string()), ("ask: Who paid for it?".to_string(), "claude/claude-opus-5-5".to_string())]);
        // Past the window's picker too: the agents refuse a model that
        // isn't locked for research, before anything starts or is written.
        let agents = dir.join("agents");
        scene.board.agents = crate::agents::Agents::new(agents.clone(), dir.to_path_buf());
        for model in [ModelId::new(Backend::Codex, "gpt-5.5"), ModelId::new(Backend::Grok, models::DEFAULT), ModelId::new(Backend::Gemini, models::DEFAULT)] {
            assert!(!models::locked(model.backend, models::Mode::Expand));
            let refused = scene.board.agents.start_expand_on(&model, "claim", "The claim");
            assert!(refused.is_err(), "{} ran an Expand", model.name());
            assert!(scene.board.agents.start_ask_on(&model, "Who?", "claim", "The claim").is_err(), "{} ran an Ask", model.name());
        }
        assert!(std::fs::read_dir(&agents).map(|d| d.count() == 0).unwrap_or(true), "no run folder made");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_and_ask_offer_opus_and_sonnet_and_the_chat_haiku_too() {
        let (mut scene, dir) = scene("haiku");
        let claude = |picking: Picking, scene: &Scene| scene.offers(picking).into_iter().filter(|o| o.model.backend == Backend::Claude).map(|o| o.model.name()).collect::<Vec<_>>();
        for picking in [Picking::Expand, Picking::Ask] {
            assert_eq!(claude(picking, &scene), ["claude/claude-opus-5-5", "claude/claude-sonnet-5-5"]);
            assert!(!scene.pick_model(picking, ModelId::new(Backend::Claude, HAIKU)), "Haiku refused for {picking:?}");
            assert_eq!(scene.picked(picking).name(), "claude/claude-opus-5-5");
            // Ctrl+M goes round the two.
            scene.next_model(picking);
            assert_eq!(scene.picked(picking).name(), "claude/claude-sonnet-5-5");
            scene.next_model(picking);
            assert_eq!(scene.picked(picking).name(), "claude/claude-opus-5-5");
        }
        scene.toggle_chat();
        assert_eq!(claude(Picking::Chat, &scene), ["claude/claude-sonnet-5-5", "claude/claude-opus-5-5", "claude/claude-haiku-5-5"]);
        assert!(scene.pick_model(Picking::Chat, ModelId::new(Backend::Claude, HAIKU)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lens_by_model_and_one_for_user() {
        let (mut scene, dir) = scene("lens");
        let rows = scene.find_results_for(Mode::Lens, "");
        let made: Vec<&str> = rows.iter().filter(|(id, _)| id.starts_with(super::super::LENS_MODEL)).map(|(_, title)| title.as_str()).collect();
        assert_eq!(made, ["Made by you", "Made by opus 5.5", "Made by sonnet 5.5"]);
        let page = |scene: &Scene, id: &str| scene.in_lens(scene.graph.get(id).unwrap());
        scene.set_lens(Some("model:claude/claude-opus-5-5".into()));
        assert!(page(&scene, "evidence") && !page(&scene, "claim") && !page(&scene, "other"));
        // A label a model set counts as its, on the page that holds it.
        scene.set_lens(Some("model:claude/claude-sonnet-5-5".into()));
        assert!(page(&scene, "claim") && !page(&scene, "evidence"));
        scene.set_lens(Some(super::super::LENS_USER.into()));
        assert!(page(&scene, "other") && !page(&scene, "evidence") && !page(&scene, "claim"));
        // Kept like any lens, and named in words.
        assert_eq!(crate::scene::read_lens(&scene.lens_file).as_deref(), Some("model:user"));
        assert_eq!(super::super::lens_name("model:claude/claude-opus-5-5"), "made by opus 5.5");
        // The review list names the model that set each label.
        let rows = scene.review_label_rows();
        assert_eq!(rows.iter().map(|r| r.model.as_deref()).collect::<Vec<_>>(), [Some("claude/claude-sonnet-5-5")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_names() {
        assert_eq!(short_model("claude/claude-opus-5-5"), "opus 5.5");
        assert_eq!(short_model("claude/claude-sonnet-5-5"), "sonnet 5.5");
        assert_eq!(short_model("codex/gpt-5.5"), "gpt-5.5");
        assert_eq!(short_model("grok/default"), "grok");
        assert_eq!(short_model("gemini/default"), "gemini");
        assert_eq!(spoken(&ModelId::new(Backend::Claude, SONNET)), "Sonnet 5.5");
    }

    #[test]
    fn only_locked_backends_can_be_picked() {
        let codex = SignIn::NeedsSignIn(Backend::Codex.sign_in_hint().into());
        for mode in [models::Mode::Chat, models::Mode::Expand, models::Mode::Ask] {
            for backend in Backend::ALL {
                // Signed in or not checked yet: pickable exactly when locked.
                assert_eq!(why_not(backend, mode, Some(&SignIn::Ready)).is_none(), models::locked(backend, mode), "{backend:?} {mode:?}");
                assert_eq!(why_not(backend, mode, None).is_none(), models::locked(backend, mode));
            }
        }
        use models::Mode::{Chat, Expand};
        assert_eq!(why_not(Backend::Gemini, Chat, Some(&SignIn::Ready)).as_deref(), Some("closed: web search can't be turned off"));
        assert_eq!(why_not(Backend::Codex, Chat, Some(&codex)).as_deref(), Some("not signed in: codex login"));
        assert_eq!(why_not(Backend::Codex, Chat, Some(&SignIn::Ready)).as_deref(), Some("not proved yet"));
        assert_eq!(why_not(Backend::Grok, Expand, Some(&SignIn::Ready)).as_deref(), Some("closed: can't be held to Expand's limits"));
        assert_eq!(why_not(Backend::Claude, Chat, Some(&SignIn::Missing)).as_deref(), Some("not installed"));
        // Every backend is listed, Sonnet first for the chat, Opus for Expand.
        let chat = offered(Chat);
        assert_eq!(chat[0].name(), "claude/claude-sonnet-5-5");
        assert_eq!(offered(Expand)[0].name(), "claude/claude-opus-5-5");
        for backend in Backend::ALL {
            assert!(chat.iter().any(|m| m.backend == backend));
        }
    }
