    use super::*;
    use crate::graph;
    use std::fs;

    /// A small library: Library › Topic › Claim, with a sibling, a jump,
    /// and labels from the user, an old agent and two named models.
    fn library(name: &str) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::new(&format!("navigator-{name}"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
        let pages = [
            ("topic", "---\ntitle: Topic\nsubjects: [history]\nparents:\n  - library\n---\nA topic.\n"),
            ("claim", "---\ntitle: The claim\nkind: claim\nlabel: agent claude/claude-opus-5-5: DOCUMENTED\nmodel: claude/claude-opus-5-5\nfrom: agent\nwhen: 1950\nsources:\n  - one\n  - two\nparents:\n  - topic | for | agent: DISPUTED | 1\nchildren:\n  - evidence | against | agent codex/gpt-5.5: FALSE | 2\njumps:\n  - other | DOCUMENTED\n---\nThe claim's text.\n"),
            ("evidence", "---\ntitle: Evidence\nkind: claim\nlabel: DISPUTED\n---\n"),
            ("other", "---\ntitle: Other\n---\n"),
            ("sibling", "---\ntitle: Sibling\nkind: hunch\nparents:\n  - topic\n---\n"),
        ];
        for (id, text) in pages {
            fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
        }
        dir
    }

    fn events(text: &str) -> Vec<Event> {
        vec![Event::Step("delve show claim".into()), Event::Text(text.into()), Event::Done { model: "claude-sonnet-5-5".into() }]
    }

    #[test]
    fn a_new_chat_is_empty_and_on_sonnet() {
        let chat = Chat::new(PathBuf::from("/lib"));
        assert!(chat.turns.is_empty());
        assert_eq!(chat.model.name(), "claude/claude-sonnet-5-5");
        assert_eq!(default_model().name(), DEFAULT_MODEL);
    }

    #[test]
    fn a_swap_keeps_the_chat_and_says_so() {
        let dir = library("swap");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("What's under Topic?", &g, "topic", None, &[]);
        chat.receive(&events("Two pages."), &g, "topic");
        chat.swap(ModelId::parse("codex/gpt-5.5").unwrap());
        chat.swap(ModelId::parse("codex/gpt-5.5").unwrap());
        let call = chat.send("And the claim?", &g, "topic", None, &[]);
        let who: Vec<&Who> = call.transcript.iter().map(|t| &t.who).collect();
        assert_eq!(who, [&Who::User, &Who::Model(default_model()), &Who::Note, &Who::User], "one swap line, the same model twice is no swap");
        assert_eq!(call.transcript[2].text, "Now talking to codex/gpt-5.5");
        assert_eq!(chat.model.name(), "codex/gpt-5.5");
        assert_eq!((call.mode, call.research.clone()), (Mode::Chat, dir.to_path_buf()));
        // The reply is recorded under the model that gave it.
        chat.receive(&[Event::Text("It's documented.".into()), Event::Done { model: "gpt-5.5".into() }], &g, "topic");
        assert_eq!(chat.turns.last().unwrap().who, Who::Model(ModelId::parse("codex/gpt-5.5").unwrap()));
        // An exact name the backend gives that differs is kept.
        // The reader names it "backend/model"; no backend is added twice.
        chat.receive(&[Event::Text("Hi.".into()), Event::Done { model: "codex/gpt-5.5-2026-11".into() }], &g, "topic");
        assert_eq!(chat.turns.last().unwrap().who, Who::Model(ModelId::new(Backend::Codex, "gpt-5.5-2026-11")));
        // A name on another backend, or one that doesn't parse, falls back
        // to the chat's own model.
        let own = chat.model.clone();
        chat.receive(&[Event::Text("Hi.".into()), Event::Done { model: "claude/claude-haiku-5-5".into() }], &g, "topic");
        assert_eq!(chat.turns.last().unwrap().who, Who::Model(own.clone()));
        chat.receive(&[Event::Text("Hi.".into()), Event::Done { model: "gpt-5.5".into() }], &g, "topic");
        assert_eq!(chat.turns.last().unwrap().who, Who::Model(own));
    }

    #[test]
    fn moves_come_out_of_the_text_and_are_checked() {
        let dir = library("moves");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("Take me to the claim", &g, "topic", None, &[]);
        let reply = chat.receive(&events("Going to the claim.\n\nGO claim\nSELECT [evidence]\n  FIND  Macy conferences \nThe claim is the agent's."), &g, "topic");
        assert_eq!(reply.actions, [Action::Go("claim".into()), Action::Select("evidence".into()), Action::Find("Macy conferences".into())]);
        assert!(reply.notes.is_empty(), "{:?}", reply.notes);
        assert_eq!(chat.turns.last().unwrap().text, "Going to the claim.\n\nThe claim is the agent's.", "move lines aren't chat text");

        // An unknown id moves nothing and says so; a word that only starts
        // like a move is text; SELECT needs a card around the centre.
        let reply = chat.receive(&events("GO nowhere\nGOING somewhere is text\nSELECT other\nGO other.md"), &g, "topic");
        assert_eq!(reply.actions, [Action::Go("other".into())]);
        assert_eq!(reply.notes, ["No page called 'nowhere'; nothing moved", "\"Other\" isn't on the map around \"Topic\"; nothing selected"]);
        let tail: Vec<(&Who, &str)> = chat.turns.iter().rev().take(3).map(|t| (&t.who, t.text.as_str())).collect();
        assert_eq!(tail, [(&Who::Note, reply.notes[1].as_str()), (&Who::Note, reply.notes[0].as_str()), (&Who::Model(default_model()), "GOING somewhere is text")]);

        // At most three; the rest refused in words, in order.
        let reply = chat.receive(&events("GO claim\nGO topic\nGO claim\nGO other\nFIND x"), &g, "topic");
        assert_eq!(reply.actions.len(), MAX_ACTIONS);
        assert_eq!(reply.notes, ["Only 3 map moves per reply; skipped: GO other, FIND x"]);
        // Empty moves.
        let reply = chat.receive(&events("GO\nFIND"), &g, "topic");
        assert!(reply.actions.is_empty() && reply.notes == ["GO needs a page's id; nothing moved", "FIND needs words to look for; nothing searched"]);
    }

    #[test]
    fn an_error_is_a_note() {
        let dir = library("error");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("Hello", &g, "topic", None, &[]);
        let reply = chat.receive(&[Event::Error("not signed in".into())], &g, "topic");
        assert_eq!(reply.notes, ["claude/claude-sonnet-5-5 stopped: not signed in"]);
        assert_eq!(chat.turns.iter().map(|t| &t.who).collect::<Vec<_>>(), [&Who::User, &Who::Note], "no empty model turn");
    }

    #[test]
    fn shown_text_leaves_moves_out() {
        assert_eq!(shown("Here.\nGO claim\n"), "Here.");
        assert_eq!(shown("GO claim"), "");
    }

    #[test]
    fn the_context_knows_the_page_its_neighbours_and_whose_labels() {
        let dir = library("context");
        let g = graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let text = page_context(&g, "claim", Some("evidence"), &[]);
        for want in [
            "The user is on: \"The claim\" [claim] · claim · agent says DOCUMENTED (claude/claude-opus-5-5) · made by an agent (claude/claude-opus-5-5)\n",
            "Subjects: history\n",
            "when: 1950 · 2 sources\n",
            "Its text begins: The claim's text.\n",
            "Trail: Library [library] › Topic [topic] › The claim [claim]\n",
            "Parents (1):\n- \"Topic\" [topic] — for, link agent says DISPUTED, 1 source\n",
            "Children (1):\n- \"Evidence\" [evidence] · claim · DISPUTED — against, link agent says FALSE (codex/gpt-5.5), 1 source\n",
            "Jumps (1):\n- \"Other\" [other] — link DOCUMENTED\n",
            "Siblings (other children of its parents) (1):\n- \"Sibling\" [sibling] · hunch\n",
            "\nSelected: \"Evidence\" [evidence] · claim · DISPUTED (a child)\n",
        ] {
            assert!(text.contains(want), "missing {want:?} in:\n{text}");
        }
        // A page with nothing around it, and one that's gone.
        assert!(page_context(&g, "other", None, &[]).contains("Trail: no parent links up to Library\n"));
        assert!(page_context(&g, "gone", None, &[]).contains("isn't in the library"));
        assert!(page_context(&g, "claim", Some("other"), &[]).contains("Selected: \"Other\" [other] (a jump)"));
    }

    /// 7.6a review: the navigator words a crux link from both ends.
    #[test]
    fn the_context_words_a_crux_from_both_ends() {
        let dir = crate::testdir::TestDir::new("navigator-crux");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        fs::write(dir.join("pages/q.md"), "---\ntitle: Q?\nkind: question\nchildren:\n  - c | crux\n---\n").unwrap();
        fs::write(dir.join("pages/c.md"), "---\ntitle: C?\nkind: question\n---\n").unwrap();
        let g = graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let on_q = page_context(&g, "q", None, &[]);
        assert!(on_q.contains("Children (1):\n- \"C?\" [c]") && on_q.contains("— crux of this question\n"), "{on_q}");
        let on_c = page_context(&g, "c", None, &[]);
        assert!(on_c.contains("[q]") && on_c.contains("— a crux of it\n"), "{on_c}");
    }

    #[test]
    fn long_lists_are_cut_and_counted() {
        let dir = library("cap");
        let children: String = (0..20).map(|i| format!("  - kid-{i:02}\n")).collect();
        fs::write(dir.join("pages/other.md"), format!("---\ntitle: Other\nchildren:\n{children}---\n")).unwrap();
        for i in 0..20 {
            fs::write(dir.join(format!("pages/kid-{i:02}.md")), format!("---\ntitle: Kid {i:02}\n---\n")).unwrap();
        }
        let g = graph::load(&dir);
        let text = page_context(&g, "other", None, &[]);
        assert!(text.contains("Children (20):\n") && text.contains("[kid-14]") && !text.contains("[kid-15]"), "{text}");
        assert!(text.contains("- …and 5 more (delve show to see them all)\n"));
        let long = "word ".repeat(200);
        assert!(excerpt(&long).ends_with(" …") && excerpt(&long).chars().count() <= TEXT_CAP + 2);
    }

    #[test]
    fn the_instructions_carry_the_truth_rules_and_no_way_to_write() {
        let text = instructions(Path::new("/lib"));
        let rules = truth_rules(Path::new("/lib"));
        assert!(rules.starts_with("- Primary documents first") && rules.contains("Labels: DOCUMENTED") && !rules.contains("delve add"), "{rules}");
        assert!(text.contains(&rules));
        assert!(text.contains("You write nothing") && text.contains("delve show ID") && text.contains("GO id") && text.contains("At most 3 moves"));
        assert!(!text.contains("delve add") && !text.contains("delve label") && !text.contains("delve body"));
        // It's told about health and toread too (both only read).
        assert!(text.contains("\n- delve health ") && text.contains("\n- delve toread "), "{text}");
        let call = Chat::new(PathBuf::from("/lib")).send("Hi", &Graph::default(), "library", None, &[]);
        assert_eq!(call.instructions, text);
    }

    #[test]
    fn the_navigator_has_no_way_to_write() {
        // No call into `crate::write` from here; the window plays the moves.
        let source = include_str!("../navigator.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert!(!code.contains("write::") && !code.contains("use crate::write"));
    }

    // ---- 10.1d: the run card's reply lines ----

    /// Case 1: EXPAND and ASK lines come out of the reply's text, like the
    /// moves; a reply with GO lines and an EXPAND keeps every GO.
    #[test]
    fn run_lines_come_out_of_the_text_and_keep_the_moves() {
        let dir = library("run-lines");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("What's missing?", &g, "topic", None, &[]);
        let reply = chat.receive(&events("Nothing tests it yet.\nGO claim\nGO topic\nEXPAND claim\nGO claim\nAn Expand would propose some."), &g, "topic");
        assert_eq!(reply.actions, [Action::Go("claim".into()), Action::Go("topic".into()), Action::Go("claim".into())], "the run line isn't a move and doesn't count toward MAX_ACTIONS");
        assert!(reply.notes.is_empty(), "{:?}", reply.notes);
        assert_eq!(chat.turns.last().unwrap().text, "Nothing tests it yet.\nAn Expand would propose some.");
        assert_eq!(shown("Here.\nASK claim \"Who paid?\"\n"), "Here.");
    }

    /// Case 2: an id that isn't a page proposes nothing, and a second
    /// proposal in one reply is refused in words.
    #[test]
    fn a_run_on_no_page_or_a_second_run_is_refused_in_words() {
        let dir = library("run-refused");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("Hm?", &g, "topic", None, &[]);
        let reply = chat.receive(&events("EXPAND nisbett-wilson-replications"), &g, "topic");
        assert_eq!(reply.notes, ["No page called 'nisbett-wilson-replications'; no run proposed"]);
        let reply = chat.receive(&events("EXPAND claim\nASK topic \"Who paid?\""), &g, "topic");
        assert_eq!(reply.notes, ["One run per reply; skipped: ASK topic \"Who paid?\""]);
    }

    /// Case 3: an ASK with no quoted question, or an empty one, is
    /// refused in words.
    #[test]
    fn an_ask_needs_a_question_in_quotes() {
        let dir = library("run-ask");
        let g = graph::load(&dir);
        let mut chat = Chat::new(dir.to_path_buf());
        chat.send("Hm?", &g, "topic", None, &[]);
        for line in ["ASK claim", "ASK claim \"\"", "ASK claim   \"  \"", "ASK claim who paid"] {
            let reply = chat.receive(&events(line), &g, "topic");
            assert_eq!(reply.notes, ["ASK needs its question in quotes, like ASK id \"Who paid for it?\"; no run proposed"], "{line}");
        }
    }

    /// Case 15: the instructions give both line formats and still forbid
    /// writing.
    #[test]
    fn the_instructions_give_the_run_lines() {
        let text = instructions(Path::new("/lib"));
        assert!(text.contains("\nEXPAND id ") && text.contains("\nASK id \"question\" "), "{text}");
        assert!(text.contains("The user starts it with a key, and it costs money"), "{text}");
        assert!(!text.contains("suggest an Expand or an Ask on that page"), "the old words-only sentence is gone");
        assert!(text.contains("You write nothing"));
    }
