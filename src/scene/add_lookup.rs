//! A DOI or ISBN in `Ctrl+N`'s add box (10.10a-2b): a LOOK UP row above
//! NEW. Enter checks what it can offline (the centre takes works, the
//! ISBN's check digit, LOCAL), closes the box and leaves a request for the
//! App (`take_lookup`), which looks it up on its own thread
//! (`app/lookup.rs`, through `ingest::gather` and the system `curl`). The
//! answer comes back to `lookup_answered`: the work page written as
//! `delve ingest` writes it, linked to the page Enter was pressed on in
//! the box's role, as one `Ctrl+Z`. The Command Palette's `Look up a DOI
//! or ISBN` opens the box for it.

use delve::ingest::{self, Gathered, IngestOptions, Target};

use super::file_drop::references::takes_drop;
use super::{Find, Mode, Role, Rgb, Scene};
use crate::write::{self, Change};

/// The LOOK UP row's id: no page id is `?` (ids are slugs).
pub(super) const LOOK_UP: &str = "?";

/// A lookup on its way: what's looked up, the page it goes to (the centre
/// when Enter was pressed) and in what role, in which library (another
/// opened since, even a Fresh copy with the same ids, gets nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupRequest {
    pub target: Target,
    pub page: String,
    pub role: Role,
    pub dir: std::path::PathBuf,
}

/// The row's title: what's looked up and where.
fn row_title(target: &Target) -> String {
    match target {
        Target::Doi(doi) => format!("{doi} at doi.org"),
        Target::Isbn(isbn) => format!("ISBN {isbn} at Open Library"),
        Target::BibFile(_) | Target::RisFile(_) => String::new(),
    }
}

/// `change`, said as `words` on Just changed.
fn said_as(mut change: Change, words: String) -> Change {
    change.what = words;
    change
}

/// What `refuse_local` names: as `lookup::doi` and `lookup::isbn` do.
fn named(target: &Target) -> String {
    match target {
        Target::Doi(doi) => format!("the DOI {doi}"),
        Target::Isbn(isbn) => format!("the ISBN {isbn}"),
        Target::BibFile(_) | Target::RisFile(_) => String::new(),
    }
}

impl Scene {
    /// The add box's rows for `query`: LOOK UP first when it's a DOI or an
    /// ISBN's shape, then `rows` as they were.
    pub(super) fn with_lookup_row(&self, query: &str, rows: Vec<(String, String)>) -> Vec<(String, String)> {
        match ingest::lookup_target(query) {
            Some(target) => std::iter::once((LOOK_UP.to_string(), row_title(&target))).chain(rows).collect(),
            None => rows,
        }
    }

    /// The hints line with LOOK UP chosen: where Enter sends it and what.
    /// (`chosen` and `query` are the open add box's.)
    pub(super) fn lookup_hints(&self, chosen: usize, query: &str) -> Option<String> {
        self.find_results().get(chosen).filter(|(id, _)| id == LOOK_UP)?;
        let (place, what) = match ingest::lookup_target(query)? {
            Target::Doi(_) => ("doi.org", "DOI"),
            _ => ("Open Library", "ISBN"),
        };
        let enter = if self.lookup_local() { "LOCAL is on: Enter won't look it up".to_string() } else { format!("Enter looks it up at {place} (only the {what} is sent)") };
        Some(format!("↑↓ choose · {enter} · Tab child, parent, jump · Esc closes"))
    }

    /// Why a work can't go on `page` in `role`: on Home only as a child (as
    /// a parent or jump it goes under Home, so it would link to it twice).
    fn home_refusal(&self, page: &str, role: Role) -> Option<String> {
        (role != Role::Child && page == self.graph.home_id()).then(|| "On Home a looked-up work goes in as a child: Tab to Child".to_string())
    }

    /// LOCAL, the setting or `DELVE_LOCAL`: a lookup would be refused.
    pub(super) fn lookup_local(&self) -> bool {
        self.local() || crate::plugin::is_local_mode()
    }

    /// LOOK UP's hint colour: NEW's bright accent, dimmed under LOCAL
    /// (Enter would only say it's refused).
    pub(super) fn lookup_hint_colour(&self) -> Rgb {
        if self.lookup_local() {
            self.theme.muted
        } else {
            self.theme.accent_bright
        }
    }

    /// Why no lookup can start now (the palette dims its row with this):
    /// the centre takes no works, or LOCAL is on.
    pub fn lookup_refusal(&self) -> Option<String> {
        self.import_refusal().or_else(|| ingest::lookup::refuse_local(&self.local_options(), "a DOI or ISBN").err())
    }

    /// The palette's `Look up a DOI or ISBN`: the add box, Child, empty.
    pub fn start_lookup_box(&mut self) {
        if let Some(why) = self.lookup_refusal() {
            return self.say(why, true);
        }
        self.start_add(Some(Role::Child));
        self.say("Type or paste a DOI or ISBN, then Enter".into(), false);
    }

    fn local_options(&self) -> IngestOptions {
        IngestOptions { under: None, dry_run: false, local_only: self.local() }
    }

    /// Enter on LOOK UP: refused with the box kept open (its text, its
    /// role) when the centre takes no works, the ISBN's check digit is
    /// wrong or LOCAL is on, in that order; else the box closes and the
    /// request waits for the App.
    pub(super) fn start_lookup(&mut self, role: Role, query: &str) {
        let refuse = |scene: &mut Scene, why: String| {
            scene.find = Some(Find::with_query(Mode::Add(role), query));
            scene.say(why, true);
        };
        let Some(target) = ingest::lookup_target(query) else { return };
        if let Some(why) = self.import_refusal().or_else(|| self.home_refusal(&self.focus, role)) {
            return refuse(self, why);
        }
        let target = match target {
            Target::Isbn(digits) => match ingest::isbn_digits(&digits) {
                Ok(digits) => Target::Isbn(digits),
                Err(why) => return refuse(self, why),
            },
            other => other,
        };
        if let Err(why) = ingest::lookup::refuse_local(&self.local_options(), &named(&target)) {
            return refuse(self, why);
        }
        self.say(format!("Looking up {}…", row_title(&target)), false);
        self.board.want_lookup = Some(LookupRequest { target, page: self.focus.clone(), role, dir: self.dir.clone() });
    }

    /// Takes a lookup Enter asked for (the App runs it off the loop).
    pub fn take_lookup(&mut self) -> Option<LookupRequest> {
        self.board.want_lookup.take()
    }

    /// A lookup's answer: its work written (or found already there) and
    /// linked to the request's page in its role, as one change; the page
    /// gone, or the lookup failed, says why and writes nothing.
    pub fn lookup_answered(&mut self, request: LookupRequest, answer: Result<Gathered, String>) {
        let Gathered { records, mut warnings } = match answer {
            Ok(gathered) => gathered,
            Err(why) => return self.say(why, true),
        };
        let title = records.first().map(|r| r.title.clone()).unwrap_or_default();
        if request.dir != self.dir {
            return self.say(format!("Looked up \"{title}\" but added nothing: another library is open now"), true);
        }
        let page = self.graph.get(&request.page).filter(|t| takes_drop(t) && t.path.as_ref().is_some_and(|p| p.is_file())).cloned();
        let Some(page) = page else {
            return self.say(format!("Looked up \"{title}\" but added nothing: the page {} isn't in the library any more", request.page), true);
        };
        let role = request.role;
        // The page became Home while the lookup was out.
        if let Some(why) = self.home_refusal(&page.id, role) {
            return self.say(why, true);
        }
        let under = (role == Role::Child).then_some(page.id.as_str());
        let (mut report, made) = match ingest::write_records(&self.dir, &self.graph, under, records, false) {
            Ok(done) => done,
            Err(why) => return self.say(why, true),
        };
        warnings.append(&mut report.warnings);
        let (id, change) = match (made, report.created.first(), report.skipped.first()) {
            (Some(made), Some(new), _) => {
                let words = match role {
                    Role::Child => format!("Added \"{}\" under \"{}\"", new.title, page.title),
                    Role::Parent => format!("Added \"{}\" as a parent of \"{}\"", new.title, page.title),
                    Role::Jump => format!("Added \"{}\" as a jump from \"{}\"", new.title, page.title),
                };
                let change = match role {
                    Role::Child => Ok(made),
                    // The work is under Home; then the centre's file links it.
                    _ => self.link_made(made, &page.id, role, &new.id),
                };
                (new.id.clone(), change.map(|c| said_as(c, words)))
            }
            (_, _, Some(there)) => {
                let Some(existing) = self.graph.get(&there.id).cloned() else { return };
                if existing.id == page.id || write::role_between(&self.graph, &page.id, &existing.id).is_some() {
                    return self.say(write::taken_words(&self.graph, &page.id, &existing), true);
                }
                let words = format!("\"{}\" was already in the library: linked as a {}", existing.title, role.word());
                (existing.id.clone(), write::link(&self.graph, &page.id, role, &existing.id).map(|c| said_as(c, words)))
            }
            _ => return self.say(format!("Looked up \"{title}\" but added nothing"), true),
        };
        let change = change.map(|mut c| {
            if let Some(first) = warnings.first() {
                c.what.push_str(&format!(" · {first}"));
                if warnings.len() > 1 {
                    c.what.push_str(&format!(" (+{} more)", warnings.len() - 1));
                }
            }
            c
        });
        if self.done(change) && self.focus == page.id {
            self.select(Self::group_of(role), &id);
        }
    }

    /// A new work page (`made`, under Home) linked to `page` as its
    /// parent or jump, joined into one change. A link that fails takes the
    /// page back, so nothing is left half written.
    fn link_made(&self, made: Change, page: &str, role: Role, new: &str) -> Result<Change, String> {
        let fresh = crate::graph::load(&self.dir);
        match write::link(&fresh, page, role, new) {
            Ok(linked) => Ok(Change::joined(vec![made, linked], String::new())),
            Err(why) => {
                made.undo()?;
                Err(why)
            }
        }
    }
}
