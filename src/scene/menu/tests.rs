    use super::*;
    use std::time::Duration;

    /// A scratch library: Claim with three children (Alpha DOCUMENTED, Beta
    /// DISPUTED, Gamma none), so from Alpha the other two are siblings.
    fn folder(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("menu-{name}"));
        std::fs::create_dir_all(dir.join("thoughts")).unwrap();
        std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
        std::fs::write(dir.join("thoughts/claim.md"), "---\ntitle: Claim\nchildren:\n  - alpha | DOCUMENTED\n  - beta | DISPUTED\n  - gamma\n---\nBody.\n").unwrap();
        for (id, title) in [("alpha", "Alpha"), ("beta", "Beta"), ("gamma", "Gamma")] {
            std::fs::write(dir.join(format!("thoughts/{id}.md")), format!("---\ntitle: {title}\n---\nText.\n")).unwrap();
        }
        dir
    }

    fn scene_at(dir: &std::path::Path, focus: &str, w: f32, h: f32) -> Scene {
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.motion = false;
        scene.resize(w, h, 1.0);
        scene.go(focus, Instant::now(), false);
        scene
    }

    fn file(dir: &std::path::Path, id: &str) -> String {
        std::fs::read_to_string(dir.join(format!("thoughts/{id}.md"))).unwrap_or_default()
    }

    fn named(key: NamedKey) -> Key {
        Key::Named(key)
    }

    /// The middle of a card's cell on the die.
    fn cell_mid(scene: &Scene, id: &str) -> (f32, f32) {
        scene.cell_of(id).unwrap_or_else(|| panic!("{id} is on the die")).mid()
    }

    fn said(scene: &Scene) -> String {
        scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
    }

    /// Learning curve 1, find d: on a card, Go there is the first row.
    #[test]
    fn on_a_card_the_first_row_is_go_there() {
        let dir = folder("go-first");
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let (x, y) = cell_mid(&scene, "alpha");
        scene.right_click(x, y, Instant::now());
        assert_eq!(scene.menu_rows().first().map(|r| r.item), Some(Item::Go));
    }

    /// The highlighted row when a card's menu opens is never Unlink: Enter
    /// right after a right-click goes there, and unlinks nothing.
    #[test]
    fn on_a_card_the_highlighted_row_is_never_unlink() {
        let dir = folder("no-unlink-first");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let before = file(&dir, "claim");
        let (x, y) = cell_mid(&scene, "alpha");
        scene.right_click(x, y, now);
        let chosen = scene.menu.as_ref().map(|m| m.chosen).expect("open");
        assert_ne!(scene.menu_rows()[chosen].item, Item::Unlink, "Unlink isn't the default");
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(file(&dir, "claim"), before, "nothing unlinked");
        assert_eq!(scene.focus, "alpha", "Enter went there");
        // The Menu key on a selected card: the same.
        scene.go("claim", now, false);
        scene.select(Group::Children, "beta");
        scene.menu_for_selection(now);
        let chosen = scene.menu.as_ref().map(|m| m.chosen).expect("open");
        assert_ne!(scene.menu_rows()[chosen].item, Item::Unlink);
    }

    /// The hub's menu: Copy title, Edit properties, Open file, Archive….
    #[test]
    fn the_hubs_menu_is_unchanged() {
        let dir = folder("hub-same");
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let hub = scene.layout.hub.mid();
        scene.right_click(hub.0, hub.1, Instant::now());
        assert_eq!(scene.menu_rows().iter().map(|r| r.item).collect::<Vec<_>>(), vec![Item::Copy, Item::Properties, Item::OpenFile, Item::SetHome, Item::Archive]);
        assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(0), "Copy title chosen, as before");
    }

    #[test]
    fn the_menu_key_and_shift_f10_open_it() {
        assert!(opens_menu(&named(NamedKey::ContextMenu), false));
        assert!(opens_menu(&named(NamedKey::F10), true));
        assert!(!opens_menu(&named(NamedKey::F10), false));
        assert!(!opens_menu(&named(NamedKey::Enter), true));
    }

    #[test]
    fn a_right_click_opens_it_for_the_card_its_trace_or_the_hub_and_nothing_else() {
        let dir = folder("hit");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        // A card: the menu for it, and it's selected.
        let (x, y) = cell_mid(&scene, "beta");
        scene.right_click(x, y, now);
        let m = scene.menu.clone().expect("a menu");
        assert_eq!((m.group, m.id.as_str()), (Some(Group::Children), "beta"));
        assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("beta"));
        // Its trace: the same card.
        let g = scene.layout.group(Group::Children).unwrap();
        let st = *g.stations.iter().find(|st| scene.list(Group::Children)[st.index].id == "gamma").unwrap();
        scene.right_click((st.port[0] + st.pin[0]) / 2.0, (st.port[1] + st.pin[1]) / 2.0, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.id.as_str()), Some("gamma"));
        // The hub.
        let hub = scene.layout.hub.mid();
        scene.right_click(hub.0, hub.1, now);
        assert_eq!(scene.menu.as_ref().map(|m| (m.group, m.id.as_str())), Some((None, "claim")));
        assert_eq!(scene.menu_rows().iter().map(|r| r.item).collect::<Vec<_>>(), vec![Item::Copy, Item::Properties, Item::OpenFile, Item::SetHome, Item::Archive]);
        // Empty die, the side panel, the board and the machine panel: nothing.
        let inner = scene.layout.inner;
        let mut empty = vec![(inner.x + 2.0, inner.bottom() - 2.0), scene.layout.board.mid()];
        empty.extend(scene.layout.side.map(|r| r.mid()));
        empty.push(scene.layout.panel.mid());
        for (x, y) in empty {
            scene.right_click(x, y, now);
            assert!(scene.menu.is_none(), "a menu at {x},{y}");
        }
        // In a scaled window the point is physical.
        scene.resize(2880.0, 1800.0, 2.0);
        let (x, y) = cell_mid(&scene, "alpha");
        scene.right_click(x * 2.0, y * 2.0, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.id.as_str()), Some("alpha"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_menu_while_the_zoom_runs() {
        let dir = folder("zoom");
        let start = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        scene.motion = true;
        scene.go("alpha", start, true);
        assert!(scene.zooming(start));
        let hub = scene.layout.hub.mid();
        scene.right_click(hub.0, hub.1, start);
        assert!(scene.menu.is_none());
        scene.menu_for_selection(start);
        assert!(scene.menu.is_none(), "nor from the Menu key");
        let landed = start + ZOOM_DONE;
        scene.right_click(hub.0, hub.1, landed);
        assert!(scene.menu.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    const ZOOM_DONE: Duration = Duration::from_millis(400);

    #[test]
    fn unlink_says_from_where_and_undoes_and_delete_says_the_same() {
        let dir = folder("unlink");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let (x, y) = cell_mid(&scene, "alpha");
        scene.right_click(x, y, now);
        assert_eq!(scene.menu_rows()[5].words, "Unlink \"Alpha\"", "Unlink is last");
        for _ in 0..5 {
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
        }
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(scene.menu.is_none());
        assert!(!file(&dir, "claim").contains("alpha"));
        assert_eq!(said(&scene), "Unlinked \"Alpha\" from \"Claim\" · Ctrl+Z undoes");
        scene.undo();
        assert!(file(&dir, "claim").contains("  - alpha | DOCUMENTED\n"));
        // Delete on the card: at once, the same words.
        scene.select(Group::Children, "beta");
        scene.delete_selected(now);
        assert!(!file(&dir, "claim").contains("beta"));
        assert_eq!(said(&scene), "Unlinked \"Beta\" from \"Claim\" · Ctrl+Z undoes");
        scene.undo();
        assert!(file(&dir, "claim").contains("  - beta | DISPUTED\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The pointer resting on a row doesn't snap the arrow keys back to it
    /// (the window points again after every key, at the same place).
    #[test]
    fn arrows_work_with_the_pointer_resting_on_the_menu() {
        let dir = folder("rest");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let (x, y) = cell_mid(&scene, "gamma");
        scene.right_click(x, y, now);
        let row = scene.menu_placed().unwrap().rows[0].mid();
        scene.point_at(row.0, row.1);
        assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(0));
        scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
        scene.point_at(row.0, row.1);
        assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(1), "↓ held, the pointer didn't move");
        // Moving the pointer still chooses.
        let other = scene.menu_placed().unwrap().rows[3].mid();
        scene.point_at(other.0, other.1);
        assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A box is open: the map behind it is dimmed, and a right-click
    /// neither opens a menu nor changes the selection the box will use.
    #[test]
    fn no_menu_behind_an_open_box() {
        let dir = folder("boxed");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        scene.select(Group::Children, "alpha");
        let before = scene.selection;
        scene.find = Some(crate::scene::Find::new(crate::scene::Mode::Go));
        let (x, y) = cell_mid(&scene, "beta");
        scene.right_click(x, y, now);
        assert!(scene.menu.is_none());
        assert_eq!(scene.selection, before);
        assert!(scene.find.is_some(), "the box stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn go_there_copy_title_and_a_click_on_a_row() {
        let dir = folder("go");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        // Copy title (keys): the title goes out for the clipboard.
        let (x, y) = cell_mid(&scene, "gamma");
        scene.right_click(x, y, now);
        for _ in 0..2 {
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
        }
        assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(2));
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(scene.copied.take().as_deref(), Some("Gamma"));
        assert_eq!(scene.focus, "claim");
        // Go there, by a click on its row: like a click into the page.
        scene.right_click(x, y, now);
        let row = scene.menu_placed().unwrap().rows[0].mid();
        scene.click(row.0, row.1, now);
        assert!(scene.menu.is_none());
        assert_eq!(scene.focus, "gamma");
        assert_eq!(scene.history.last().map(String::as_str), Some("claim"));
        // The hub's Copy title.
        let hub = scene.layout.hub.mid();
        scene.right_click(hub.0, hub.1, now);
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(scene.copied.as_deref(), Some("Gamma"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_label_sets_each_label_as_users_and_undoes() {
        let dir = folder("label");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let open_list = |scene: &mut Scene| {
            scene.select(Group::Children, "gamma");
            scene.menu_for_selection(now);
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
            scene.menu_key(&named(NamedKey::ArrowRight), false, false, false, now);
        };
        for (i, word) in [(0, "DOCUMENTED"), (1, "DISPUTED"), (2, "FALSE")] {
            open_list(&mut scene);
            let m = scene.menu.as_mut().expect("open");
            assert!(m.sub.is_some(), "→ opens the label list");
            m.sub = Some(i);
            scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
            assert!(scene.menu.is_none());
            assert!(file(&dir, "claim").contains(&format!("  - gamma | {word}\n")), "{word}");
        }
        // The list opens on the label it has now (FALSE), and No label takes it away.
        open_list(&mut scene);
        assert_eq!(scene.menu.as_ref().and_then(|m| m.sub), Some(2));
        scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(file(&dir, "claim").contains("  - gamma\n"));
        // One Ctrl+Z each.
        scene.undo();
        assert!(file(&dir, "claim").contains("  - gamma | FALSE\n"));
        // ← closes the list, Esc then the menu.
        open_list(&mut scene);
        scene.menu_key(&named(NamedKey::ArrowLeft), false, false, false, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.sub), Some(None));
        scene.menu_key(&named(NamedKey::ArrowRight), false, false, false, now);
        scene.menu_key(&named(NamedKey::Escape), false, false, false, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.sub), Some(None), "Esc closes the list first");
        scene.menu_key(&named(NamedKey::Escape), false, false, false, now);
        assert!(scene.menu.is_none());
        // The pointer over Set label opens the list; a click on DISPUTED sets it.
        scene.select(Group::Children, "gamma");
        scene.menu_for_selection(now);
        let row = scene.menu_placed().unwrap().rows[1].mid();
        scene.point_at(row.0, row.1);
        let (_, subs) = scene.menu_placed().unwrap().sub.expect("the list opened");
        let disputed = subs[1].mid();
        scene.click(disputed.0, disputed.1, now);
        assert!(file(&dir, "claim").contains("  - gamma | DISPUTED\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_asks_first_then_archives_and_undoes() {
        let dir = folder("archive");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        scene.go("alpha", now, true);
        let open = |scene: &mut Scene| {
            scene.selection = Selection::Center;
            scene.menu_for_selection(now);
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
            assert_eq!(scene.menu_rows()[4].item, Item::Archive);
        };
        open(&mut scene);
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(dir.join("thoughts/alpha.md").exists(), "the first only asks");
        assert!(said(&scene).starts_with("Choose Archive again to archive \"Alpha\""), "{}", said(&scene));
        open(&mut scene);
        assert_eq!(scene.menu_rows()[4].words, "Archive now");
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(!dir.join("thoughts/alpha.md").exists());
        assert_ne!(scene.focus, "alpha");
        scene.undo();
        assert!(dir.join("thoughts/alpha.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_siblings_link_items_are_grey_and_do_nothing() {
        let dir = folder("sibling");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "alpha", 1440.0, 900.0);
        let before = file(&dir, "claim");
        let (x, y) = cell_mid(&scene, "beta");
        scene.right_click(x, y, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.group), Some(Some(Group::Siblings)));
        let rows = scene.menu_rows();
        assert_eq!(rows[5].why.as_deref(), Some(SIBLING_WHY));
        assert_eq!(rows[1].why.as_deref(), Some(SIBLING_WHY));
        assert!(rows[0].why.is_none() && rows[2].why.is_none() && rows[3].why.is_none() && rows[4].why.is_none(), "Go there, Copy title, Open file, and Set as Home still work");
        // Unlink (last): says why, writes nothing, stays open.
        for _ in 0..5 {
            scene.menu_key(&named(NamedKey::ArrowDown), false, false, false, now);
        }
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(scene.menu.is_some());
        assert!(said(&scene).contains("siblings aren't linked"));
        // Set label: no list opens, by key or pointer.
        for _ in 0..4 {
            scene.menu_key(&named(NamedKey::ArrowUp), false, false, false, now);
        }
        scene.menu_key(&named(NamedKey::ArrowRight), false, false, false, now);
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.sub), Some(None));
        let row = scene.menu_placed().unwrap().rows[1].mid();
        scene.point_at(row.0, row.1);
        assert_eq!(scene.menu.as_ref().map(|m| m.sub), Some(None));
        // And Delete on it, as before.
        scene.menu = None;
        scene.delete_selected(now);
        assert_eq!(file(&dir, "claim"), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_menu_closes_on_a_click_outside_a_scroll_or_another_page() {
        let dir = folder("close");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let (x, y) = cell_mid(&scene, "alpha");
        let far = cell_mid(&scene, "gamma");
        scene.right_click(x, y, now);
        // A click on another card only closes it; it doesn't go there.
        let p = scene.menu_placed().unwrap();
        assert!(!p.main.contains(far.0, far.1), "the test needs gamma outside the menu");
        scene.click(far.0, far.1, now);
        assert!(scene.menu.is_none());
        assert_eq!(scene.focus, "claim");
        // A right-click elsewhere moves it; on empty die it just closes.
        scene.right_click(x, y, now);
        scene.right_click(far.0, far.1, now);
        assert_eq!(scene.menu.as_ref().map(|m| m.id.as_str()), Some("gamma"));
        let inner = scene.layout.inner;
        scene.right_click(inner.x + 2.0, inner.bottom() - 2.0, now);
        assert!(scene.menu.is_none());
        // The wheel, and the Menu key again.
        scene.right_click(x, y, now);
        scene.scroll_at(x, y, 1.0);
        assert!(scene.menu.is_none());
        scene.menu_for_selection(now);
        scene.menu_key(&named(NamedKey::ContextMenu), false, false, false, now);
        assert!(scene.menu.is_none());
        // Another page: it goes (its card isn't here).
        scene.right_click(x, y, now);
        scene.go("beta", now, true);
        assert!(!scene.menu_holds());
        assert!(scene.menu.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_menu_has_every_key_and_gives_them_back() {
        let dir = folder("keys");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);
        let before = file(&dir, "claim");
        // The notes had the keys: they have them again after.
        assert!(scene.keys_to_notes());
        scene.select(Group::Children, "alpha");
        scene.menu_for_selection(now);
        assert!(scene.menu.is_some());
        // Keys that write on the map do nothing in the menu.
        for key in [named(NamedKey::Delete), named(NamedKey::Backspace), Key::Character("z".into()), Key::Character("l".into()), named(NamedKey::Tab)] {
            scene.menu_key(&key, false, false, false, now);
        }
        assert_eq!(file(&dir, "claim"), before);
        assert!(scene.menu.is_some());
        scene.menu_key(&named(NamedKey::Escape), false, false, false, now);
        assert!(scene.menu.is_none());
        assert!(scene.notes_have_keys(), "the notes have the keys again");
        // The chat open: right-click still opens it, and closing leaves the chat.
        scene.keys_to_map();
        scene.dry = Some(crate::scene::Dry::default());
        scene.toggle_chat();
        assert!(scene.chat_open());
        let (x, y) = cell_mid(&scene, "beta");
        scene.right_click(x, y, now);
        assert!(scene.menu.is_some());
        scene.menu_key(&named(NamedKey::Delete), false, false, false, now);
        scene.menu_key(&named(NamedKey::Escape), false, false, false, now);
        assert!(scene.chat_open());
        assert_eq!(file(&dir, "claim"), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_menu_and_its_list_stay_inside_a_small_window() {
        let dir = folder("small");
        let now = Instant::now();
        for (w, h) in [(560.0, 480.0), (1440.0, 900.0), (2560.0, 1400.0)] {
            let mut scene = scene_at(&dir, "claim", w, h);
            let window = Rect::new(0.0, 0.0, w, h);
            let inside = |r: Rect| r.x >= 0.0 && r.y >= 0.0 && r.right() <= window.right() && r.bottom() <= window.bottom();
            for id in ["alpha", "beta", "gamma"] {
                let Some((x, y)) = scene.cell_of(id).map(|r| r.mid()) else { continue };
                scene.right_click(x, y, now);
                scene.menu.as_mut().expect("open").sub = Some(0);
                let p = scene.menu_placed().unwrap();
                assert!(inside(p.main), "{w}x{h} {id}: {:?}", p.main);
                let (sub, _) = p.sub.expect("the list");
                assert!(inside(sub), "{w}x{h} {id}: {sub:?}");
            }
            // A pointer in the far corner keeps it on screen too.
            scene.selection = Selection::Center;
            scene.menu_for_selection(now);
            if let Some(m) = scene.menu.as_mut() {
                m.at = Rect::new(w - 2.0, h - 2.0, 0.0, 0.0);
            }
            assert!(inside(scene.menu_placed().unwrap().main));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn k3_menu_has_open_file_on_hub_and_card_and_refuses_without_disk_file() {
        let dir = folder("k3-open-file");
        let now = Instant::now();
        let mut scene = scene_at(&dir, "claim", 1440.0, 900.0);

        // Hub menu: Copy title stays first, Archive… stays last, Open file sits between with Ctrl+Alt+O tag.
        scene.selection = Selection::Center;
        scene.menu_for_selection(now);
        let hub_rows = scene.menu_rows();
        assert_eq!(hub_rows.first().map(|r| r.words.as_str()), Some("Copy title"));
        assert_eq!(hub_rows.last().map(|r| r.words.as_str()), Some("Archive…"));
        let hub_idx = hub_rows.iter().position(|r| r.words == "Open file").expect("hub menu must include Open file");
        assert!(hub_rows[hub_idx].why.is_none(), "thought hub has a file on disk");
        assert_eq!(hub_rows[hub_idx].tag.as_deref(), Some("Ctrl+Alt+O"));
        scene.menu.as_mut().unwrap().chosen = hub_idx;
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(scene.take_open_file(), Some(dir.join("thoughts/claim.md")));

        // Card menu: Go there stays first, Unlink stays last, Open file sits between with Ctrl+Alt+O tag.
        let (x, y) = cell_mid(&scene, "beta");
        scene.right_click(x, y, now);
        let card_rows = scene.menu_rows();
        assert_eq!(card_rows.first().map(|r| r.words.as_str()), Some("Go there"));
        assert!(card_rows.last().is_some_and(|r| r.words.starts_with("Unlink ")));
        let card_idx = card_rows.iter().position(|r| r.words == "Open file").expect("card menu must include Open file");
        assert!(card_rows[card_idx].why.is_none(), "card thought has a file on disk");
        assert_eq!(card_rows[card_idx].tag.as_deref(), Some("Ctrl+Alt+O"));
        scene.menu.as_mut().unwrap().chosen = card_idx;
        scene.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(scene.take_open_file(), Some(dir.join("thoughts/beta.md")));

        // Page with no file on disk: Open file is greyed with a reason and refuses cleanly.
        let mut no_file = scene_at(&dir, "claim", 1440.0, 900.0);
        no_file.graph.thoughts.get_mut("claim").unwrap().path = None;
        no_file.selection = Selection::Center;
        no_file.menu_for_selection(now);
        let rows = no_file.menu_rows();
        let idx = rows.iter().position(|r| r.words == "Open file").expect("topic hub menu still lists Open file");
        assert!(rows[idx].why.is_some(), "topic without file on disk must have a refusal reason");
        no_file.menu.as_mut().unwrap().chosen = idx;
        no_file.menu_key(&named(NamedKey::Enter), false, false, false, now);
        assert_eq!(no_file.take_open_file(), None, "must not queue open_file when no file on disk");
        assert!(no_file.said_text().is_some(), "refusal must report why");

        let _ = std::fs::remove_dir_all(&dir);
    }
