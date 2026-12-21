    use super::*;
    use winit::keyboard::{NamedKey, SmolStr};

    fn at(name: &str, w: f32, h: f32, at: &str) -> (Scene, delve::testdir::TestDir) {
        at_with(name, w, h, at, &[])
    }

    /// `at`, with a `stops:` line (step 6.9) on each (page, reason),
    /// after its `when:` line.
    fn at_with(name: &str, w: f32, h: f32, at: &str, stops: &[(&str, &str)]) -> (Scene, delve::testdir::TestDir) {
        let dir = delve::testdir::TestDir::unmade(&format!("lineage-view-{name}"));
        delve::lineage::write_fixture(&dir).unwrap();
        for (id, reason) in stops {
            let path = dir.join(format!("pages/{id}.md"));
            let text = std::fs::read_to_string(&path).unwrap();
            let line = text.find("\nwhen: ").unwrap_or_else(|| panic!("{id} has no when:"));
            let end = line + 1 + text[line + 1..].find('\n').unwrap() + 1;
            std::fs::write(&path, format!("{}stops: {reason}\n{}", &text[..end], &text[end..])).unwrap();
        }
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = false;
        scene.settings_file = dir.join("state/settings");
        scene.pulse_file = dir.join("state/pulse");
        scene.dry = Some(Default::default());
        scene.resize(w, h, 1.0);
        scene.go(at, Instant::now(), true);
        (scene, dir)
    }

    fn named(k: NamedKey) -> Key {
        Key::Named(k)
    }

    fn l() -> Key {
        Key::Character(SmolStr::new("l"))
    }

    /// Rule 8: L opens the view on the centre; L, Backspace or Esc goes
    /// back to the same centre; Enter or a click on a page makes it the
    /// centre and goes back to the map.
    #[test]
    fn l_swaps_and_back_keeps_the_centre_and_enter_or_a_click_centres() {
        let now = Instant::now();
        let (mut scene, _dir) = at("keys", 1440.0, 900.0, "prop");
        scene.toggle_lineage(now);
        assert!(scene.lineage_open());
        assert_eq!(scene.lineage_view().unwrap().data.centre, "prop");
        assert!(scene.lineage_key(&l(), false, false, false, now));
        assert!(!scene.lineage_open());
        assert_eq!(scene.focus, "prop");
        for back in [NamedKey::Backspace, NamedKey::Escape] {
            scene.toggle_lineage(now);
            assert!(scene.lineage_open());
            assert!(scene.lineage_key(&named(back), false, false, false, now));
            assert!(!scene.lineage_open(), "{back:?} goes back");
            assert_eq!(scene.focus, "prop");
        }
        // → chooses the oldest page; Enter makes it the centre, on the map.
        scene.toggle_lineage(now);
        assert!(scene.lineage_key(&named(NamedKey::ArrowRight), false, false, false, now));
        assert_eq!(scene.lineage_view().unwrap().chosen.as_deref(), Some("crowd"));
        assert!(scene.lineage_key(&named(NamedKey::ArrowRight), false, false, false, now));
        assert_eq!(scene.lineage_view().unwrap().chosen.as_deref(), Some("hidden"));
        assert!(scene.lineage_key(&named(NamedKey::Enter), false, false, false, now));
        assert!(!scene.lineage_open());
        assert_eq!(scene.focus, "hidden");
        // A click on a page's cell: the same.
        scene.go("prop", now, true);
        scene.toggle_lineage(now);
        let cells = scene.lineage_cells();
        let (_, r) = cells.iter().find(|(id, _)| id == "war").expect("war's cell is laid out").clone();
        let s = scene.scale;
        scene.click((r.x + r.w / 2.0) * s, (r.y + 10.0) * s, now);
        assert!(!scene.lineage_open());
        assert_eq!(scene.focus, "war");
    }

    /// Review fixes: no right-click menu over the view; a root says it's
    /// a root; a reload builds the view again; strands wider than the
    /// window open scrolled to the page on the right.
    #[test]
    fn the_view_keeps_the_map_hidden_and_follows_the_library() {
        let now = Instant::now();
        let (mut scene, dir) = at("review", 1440.0, 900.0, "prop");
        scene.toggle_lineage(now);
        let s = scene.scale;
        let r = scene.lineage_rect();
        scene.right_click((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, now);
        assert!(scene.menu.is_none(), "no menu for a page under the view");
        // A root with only influence children: it says it's a root.
        scene.lineage_key(&l(), false, false, false, now);
        scene.go("crowd", now, true);
        scene.toggle_lineage(now);
        assert!(scene.lineage_open());
        let (_, rest, _) = scene.lineage_top_words().unwrap();
        assert!(rest.starts_with("a root"), "{rest}");
        assert!(scene.said_text().is_some_and(|t| t.contains("a root")), "{:?}", scene.said_text());
        // A reload rebuilds it; the page gone closes it.
        scene.lineage_key(&l(), false, false, false, now);
        scene.go("prop", now, true);
        scene.toggle_lineage(now);
        let before = scene.lineage_view().unwrap().data.links.len();
        scene.reload();
        assert_eq!(scene.lineage_view().map(|v| v.data.links.len()), Some(before), "the same links after a reload");
        std::fs::remove_file(dir.join("pages/prop.md")).unwrap();
        scene.reload();
        assert!(!scene.lineage_open(), "its page gone: back on the map");
        // Wider than the window: opened at the right end.
        let (mut scene, _dir) = at("wide", 820.0, 900.0, "prop");
        scene.toggle_lineage(now);
        let v = scene.lineage_view().unwrap();
        assert!(v.scroll_x_max > 0.0, "the fixture's strands are wider than 820");
        assert_eq!(v.scroll_x, v.scroll_x_max);
    }

    /// Space (a character since winit 0.31) scrolls the view as Page Down.
    #[test]
    fn space_scrolls_the_view_as_page_down() {
        let now = Instant::now();
        let (mut scene, _dir) = at("space", 1440.0, 900.0, "prop");
        scene.toggle_lineage(now);
        scene.lineage_view_mut().unwrap().scroll_max = 10_000.0;
        assert!(scene.lineage_key(&named(NamedKey::PageDown), false, false, false, now));
        let page = scene.lineage_view().unwrap().scroll;
        assert!(page > 0.0, "Page Down scrolls");
        scene.lineage_scroll(-f32::MAX);
        assert!(scene.lineage_key(&Key::Character(SmolStr::new(" ")), false, false, false, now));
        assert_eq!(scene.lineage_view().unwrap().scroll, page, "Space scrolls a page");
    }

    /// Rule 9: with no influence link to or from the centre, L is dimmed
    /// and its key says why.
    #[test]
    fn l_is_dimmed_where_there_are_no_influence_links() {
        let now = Instant::now();
        let (mut scene, _dir) = at("dim", 1440.0, 900.0, "plain");
        let groups = scene.bar_groups();
        let cap = groups.iter().flat_map(|g| g.buttons()).find(|b| b.keys.first().map(String::as_str) == Some("L")).expect("an L cap on the map");
        assert!(cap.dim);
        assert!(scene.refused_cap(&l(), false, false, false).is_some());
        scene.toggle_lineage(now);
        assert!(!scene.lineage_open());
        assert_eq!(scene.said_text(), Some(delve::lineage::NO_LINKS));
        // On a page with lines, lit.
        scene.go("prop", now, true);
        let groups = scene.bar_groups();
        let cap = groups.iter().flat_map(|g| g.buttons()).find(|b| b.keys.first().map(String::as_str) == Some("L")).unwrap();
        assert!(!cap.dim);
    }

    /// Rule 10: under 800 px wide, the view is the line list.
    #[test]
    fn under_800_wide_the_view_is_the_list() {
        let now = Instant::now();
        let (mut scene, _dir) = at("small", 560.0, 480.0, "prop");
        scene.toggle_lineage(now);
        assert!(scene.lineage_open());
        assert!(scene.lineage_as_list());
        // Every page is an item, oldest first.
        let ids: Vec<String> = scene.lineage_cells().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["crowd", "hidden", "herd", "war", "manuf", "eng", "prop"]);
        let (mut wide, _dir) = at("wide", 1440.0, 900.0, "prop");
        wide.toggle_lineage(now);
        assert!(!wide.lineage_as_list());
    }

    /// Review fixes, round 2: a clicked line's sentence reads whole in
    /// Just changed (the counts get what's left); a backward link is said
    /// in the top bar; no pointer ripple on the hidden map.
    #[test]
    fn a_clicked_line_reads_whole_and_the_hidden_map_stays_still() {
        let now = Instant::now();
        let (mut scene, _dir) = at("whole", 2548.0, 1402.0, "torch");
        scene.toggle_lineage(now);
        // Click the eng → torch line's words.
        let sentence = scene.lineage_sentence("eng", "torch");
        assert!(sentence.starts_with("Line: "), "{sentence}");
        scene.say(sentence.clone(), false);
        // Just changed's screen at the user's size: about 280 px, 4 lines.
        let lines = scene.lineage_screen_lines(280.0, 4).unwrap();
        let joined: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert!(!joined.iter().any(|l| l.ends_with('…')), "the line is cut: {joined:?}");
        assert_eq!(joined.join(" ").split_whitespace().collect::<Vec<_>>().join(" ").get(..sentence.len()), Some(sentence.as_str()), "{joined:?}");
        // One line: the sentence's start, not the counts.
        let one = scene.lineage_screen_lines(280.0, 1).unwrap();
        assert!(one[0].text.starts_with("Line: "), "{:?}", one[0].text);
        // The backward link (late → cpi), said in the top bar.
        scene.lineage_key(&l(), false, false, false, now);
        scene.go("cpi", now, true);
        scene.toggle_lineage(now);
        let (_, rest, _) = scene.lineage_top_words().unwrap();
        assert!(rest.contains("1 link runs backward in time, not drawn"), "{rest}");
        // Ripples on, motion on: none while the view hides the map.
        scene.motion = true;
        scene.ambient = true;
        scene.settings.ripple = crate::settings::Style::Ripple;
        assert!(!scene.ripple_on(now), "no ripple under the lineage view");
        scene.lineage_key(&l(), false, false, false, now);
        assert!(scene.ripple_on(now) || scene.zooming(now), "back on the map, ripples may show");
    }

    /// The view's text reads 4.5:1 and its marks 3:1 in both palettes.
    #[test]
    fn the_views_words_and_marks_read_in_both_palettes() {
        for t in [Theme::dark(), Theme::light()] {
            let list = contrasts(&t);
            assert!(list.len() >= 10, "every ink is checked");
            for (what, ratio, need) in list {
                assert!(ratio >= need, "{:?} {what}: {ratio:.2} < {need}", t.palette);
            }
        }
    }

    /// No two cells or plates overlap, nothing sits outside the content,
    /// and every plate sits between its two cells, at the user's size and the
    /// laptop's, on a page and a hub.
    #[test]
    fn nothing_overlaps_and_plates_sit_in_their_gaps() {
        let now = Instant::now();
        for (w, h) in [(2548.0, 1402.0), (1440.0, 900.0), (1440.0, 700.0)] {
            for id in ["prop", "hub", "torch", "loopkid"] {
                let (mut scene, _dir) = at(&format!("overlap-{w}-{id}"), w, h, id);
                scene.toggle_lineage(now);
                let plan = scene.lineage_plan();
                let mut boxes: Vec<(String, Rect)> = plan.cells.iter().map(|c| (c.id.clone(), c.rect)).collect();
                boxes.extend(plan.plates.iter().map(|p| (format!("{}>{}", p.from, p.to), p.rect)));
                for (i, (a, ra)) in boxes.iter().enumerate() {
                    assert!(ra.x >= 0.0 && ra.right() <= plan.w + 0.5 && ra.y >= 0.0 && ra.bottom() <= plan.h, "{a} outside at {w}");
                    for (b, rb) in &boxes[i + 1..] {
                        let overlap = ra.x < rb.right() && rb.x < ra.right() && ra.y < rb.bottom() && rb.y < ra.bottom();
                        assert!(!overlap, "{a} and {b} overlap at {w}x{h} on {id}");
                    }
                }
                for p in &plan.plates {
                    let (x0, x1, wy) = p.wire;
                    assert!(p.rect.x >= x0 && p.rect.right() <= x1, "{}>{} out of its gap", p.from, p.to);
                    assert!(p.rect.bottom() <= wy, "{}>{} under its wire", p.from, p.to);
                }
            }
        }
    }

    // ---- why a line stops (step 6.9) ----

    const LE_BON: &str = "Le Bon names no source";

    /// Each root cell's stop words as drawn, joined, by page.
    fn root_stops(scene: &mut Scene) -> Vec<(String, String)> {
        let plan = scene.lineage_plan();
        let mut out: Vec<(String, String)> = plan.cells.iter().filter(|c| c.root).map(|c| (c.id.clone(), c.stop.join(" "))).collect();
        out.extend(plan.items.iter().filter(|i| !i.stop.is_empty()).map(|i| (i.id.clone(), i.stop.join(" "))));
        out
    }

    fn stop_of(stops: &[(String, String)], id: &str) -> String {
        stops.iter().find(|(i, _)| i == id).map(|(_, s)| s.clone()).unwrap_or_else(|| panic!("no stop words on {id}: {stops:?}"))
    }

    /// 6.9 test 3: on a root with `stops:`, the root cell draws the
    /// reason, not `ROOT_STOP`, on the hub (the Try it) and on a page.
    #[test]
    fn a_roots_cell_says_its_own_reason() {
        let now = Instant::now();
        for (w, h, id) in [(2548.0, 1402.0, "hub"), (2560.0, 1400.0, "prop"), (1440.0, 900.0, "hub")] {
            let (mut scene, _dir) = at_with(&format!("stops-cell-{w}-{id}"), w, h, id, &[("crowd", LE_BON)]);
            scene.toggle_lineage(now);
            let stops = root_stops(&mut scene);
            assert_eq!(stop_of(&stops, "crowd"), format!("LINE STOPS: {LE_BON}"), "{w}x{h} on {id}");
        }
    }

    /// 6.9 test 4: the same root's top-bar words, Just changed and the
    /// small window's list each say the reason.
    #[test]
    fn a_roots_reason_is_said_in_the_top_bar_just_changed_and_the_list() {
        let now = Instant::now();
        // The top bar ("a root: …"), with the root as the centre.
        let (mut scene, _dir) = at_with("stops-top", 1440.0, 900.0, "crowd", &[("crowd", LE_BON)]);
        scene.toggle_lineage(now);
        let (_, rest, _) = scene.lineage_top_words().unwrap();
        assert_eq!(rest, format!("a root: {LE_BON}"));
        // Just changed: "Lineage: a root, …".
        assert_eq!(scene.said_text(), Some(format!("Lineage: a root, {LE_BON} · L: the map").as_str()));
        // The small window's list: "The line stops here: …".
        let (mut small, _dir) = at_with("stops-list", 560.0, 480.0, "prop", &[("crowd", LE_BON)]);
        small.toggle_lineage(now);
        assert!(small.lineage_as_list());
        assert_eq!(stop_of(&root_stops(&mut small), "crowd"), format!("The line stops here: {LE_BON}"));
    }

    /// 6.9 test 6 (lineage): a root with no `stops:` says `ROOT_STOP` in
    /// its cell, the top bar, Just changed and the list, as before.
    #[test]
    fn a_root_with_no_reason_says_the_general_sentence_everywhere() {
        let now = Instant::now();
        let (mut scene, _dir) = at_with("stops-none-cell", 2548.0, 1402.0, "hub", &[("crowd", LE_BON)]);
        scene.toggle_lineage(now);
        let stops = root_stops(&mut scene);
        for root in ["hidden", "war"] {
            assert_eq!(stop_of(&stops, root), format!("LINE STOPS: {}", delve::lineage::ROOT_STOP), "{root}");
        }
        let (mut scene, _dir) = at_with("stops-none-top", 1440.0, 900.0, "war", &[("crowd", LE_BON)]);
        scene.toggle_lineage(now);
        let (_, rest, _) = scene.lineage_top_words().unwrap();
        assert_eq!(rest, format!("a root: {}", delve::lineage::ROOT_STOP));
        assert_eq!(scene.said_text(), Some(format!("Lineage: a root, {} · L: the map", delve::lineage::ROOT_STOP).as_str()));
        let (mut small, _dir) = at_with("stops-none-list", 560.0, 480.0, "prop", &[("crowd", LE_BON)]);
        small.toggle_lineage(now);
        let stops = root_stops(&mut small);
        for root in ["hidden", "war"] {
            assert_eq!(stop_of(&stops, root), format!("The line stops here: {}", delve::lineage::ROOT_STOP), "{root}");
        }
    }

    /// Gemini's review of 6.9: in the small window's list a reason that
    /// wraps stays inside its shaded box. The box runs from 18 px into the
    /// item to 18 px short of its right edge, and its words start 28 px in,
    /// so each line has the item's width less 64 px.
    #[test]
    fn a_long_reason_stays_inside_the_lists_stop_box() {
        let long = "at Le Bon. He names no source for the hypnosis findings he leans on; Lippmann's claim that he \"elaborates\" Hobbes is an inference, and Hobbes is a plain root.";
        let (mut scene, _dir) = at_with("stops-box", 560.0, 480.0, "prop", &[("crowd", long)]);
        scene.toggle_lineage(Instant::now());
        assert!(scene.lineage_as_list());
        let plan = scene.lineage_plan();
        let item = plan.items.iter().find(|i| i.id == "crowd").expect("crowd in the list");
        assert!(item.stop.len() > 1, "the reason wraps: {:?}", item.stop);
        let room = item.rect.w - 64.0;
        for line in &item.stop {
            let w = scene.measure(line, LOOK_SMALL);
            assert!(w <= room + 0.5, "{line:?} is {w} px, the box holds {room}");
        }
    }

    /// 6.9 test 9 (lineage): a reason longer than the cell's four lines
    /// ends there in "…"; choosing the root (← →) says it whole in Just
    /// changed, ahead of the counts.
    #[test]
    fn a_long_reason_is_cut_in_its_cell_and_whole_when_chosen() {
        let long = "at Le Bon. He names no source for the hypnosis findings he leans on; Lippmann's claim that he \"elaborates\" Hobbes is an inference, and Hobbes is a plain root, so the line traced here stops at the crowd book itself.";
        let now = Instant::now();
        let (mut scene, _dir) = at_with("stops-long", 1440.0, 900.0, "hub", &[("crowd", long)]);
        scene.toggle_lineage(now);
        let cell = stop_of(&root_stops(&mut scene), "crowd");
        assert!(cell.ends_with('…'), "cut in the cell: {cell}");
        assert!(format!("LINE STOPS: {long}").starts_with(cell.trim_end_matches('…').trim_end()), "{cell}");
        // The row grows for it: the root's title stays whole above it.
        for (w, h) in [(1440.0, 900.0), (2548.0, 1402.0)] {
            let (mut scene, _dir) = at_with(&format!("stops-title-{w}"), w, h, "hub", &[("crowd", long)]);
            scene.toggle_lineage(now);
            let plan = scene.lineage_plan();
            let title = plan.cells.iter().find(|c| c.root && c.id == "crowd").map(|c| c.title.join(" ")).unwrap();
            assert!(!title.ends_with('…'), "{w}x{h}: the title is cut: {title}");
        }
        let now = Instant::now();
        // → chooses the oldest page, crowd: Just changed says the reason whole.
        assert!(scene.lineage_key(&named(NamedKey::ArrowRight), false, false, false, now));
        assert_eq!(scene.lineage_view().unwrap().chosen.as_deref(), Some("crowd"));
        let said = scene.said_text().unwrap_or_default().to_string();
        assert!(said.contains(long), "{said}");
        let lines = scene.lineage_screen_lines(420.0, 8).unwrap();
        let joined = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        // (The counts take what's left after it, and may be cut.)
        assert!(joined.contains(long), "read whole: {joined}");
    }

    /// 6.9 test 7: `ROOT_STOP` is named only in `src/lineage.rs`; every
    /// other place asks `lineage::stop_words` (comments and tests aside).
    #[test]
    fn root_stop_is_named_only_in_lineage_rs() {
        let mut found = Vec::new();
        for (file, code) in crate::scene::layer_guard::sources() {
            if file == "src/lineage.rs" || crate::scene::layer_guard::is_test_file(&file) {
                continue;
            }
            for (n, line) in code.lines().enumerate() {
                if line.contains("ROOT_STOP") && !line.trim_start().starts_with("//") {
                    found.push(format!("{file}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(found.is_empty(), "ROOT_STOP named outside src/lineage.rs; call lineage::stop_words:\n{}", found.join("\n"));
    }
