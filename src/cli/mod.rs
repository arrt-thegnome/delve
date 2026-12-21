//! The command line (refactor 3a, Dec 3 2026: out of `main.rs`): the help
//! (`USAGE`), the parser (`parse`, into `Options` and `Command`) and the
//! walls round agents and the Navigator (`agent_may`, `read_only_may`,
//! `explainer_may`). The reading commands are `read.rs`'s, the writing and
//! agent ones `write.rs`'s; a shot's own flags are `crate::shot`'s.

pub mod home;
pub mod import;
pub mod init;
mod link_options;
#[macro_use] pub mod files;
#[macro_use] pub mod hunches;
#[macro_use] pub mod ingest;
#[macro_use] pub mod local;
#[macro_use] pub mod pdf;
#[macro_use] pub mod web;
pub mod read;
#[macro_use] pub mod toread;
#[macro_use] pub mod write;

use std::path::PathBuf;

use crate::shot::ShotOptions;
use link_options::{influence_words, tie_option};
use crate::write::Role;
use crate::page;

#[cfg(not(feature = "shot-harness"))]
macro_rules! shot_usage {
    () => {
        "  delve shot OUT.png [--focus ID] [--size WIDTHxHEIGHT] [--scale N] [--palette dark|light] [--theme FILE|NAME] [--dir FOLDER]\n      Draw a view to a picture, without a window.\n"
    };
}

#[cfg(feature = "shot-harness")]
macro_rules! shot_usage {
    () => {
        "  delve shot OUT.png [--focus ID] [--from ID --at MS] [--climb STEPS] [--bar PART]\n\
             [--select SIDE:N|SIDE:ID] [--unfold SIDE] [--find TEXT]\n\
             [--hold ID [--drop]] [--size WIDTHxHEIGHT] [--scale N] [--dir FOLDER]\n\
             [--edit LINE:COL|end [--type TEXT]]\n\
             [--demo [--kind WHAT] [--long]] [--lens WORD] [--lenses] [--review] [--changed] [--question]\n\
             [--palette dark|light] [--swatches] [--shapes] [--fills]\n\
             [--motion WHAT --at MS] [--pointer X,Y|cap:LABEL [--press]]\n\
             [--settings] [--set NAME=VALUE] [--runs open|board] [--debrief STOP [--reply]]\n\
             [--guide CHAPTER[:rules|:list|:STEP]]\n\
             [--health health|strays|dupes[:N|:last|:ask] [--health-marks N,N]] [--review-merge] [--review-page]\n\
             [--files open|N|last|end]\n\
             [--ui-size PCT] [--reading-size PCT] [--saved] [--busy] [--theme FILE|NAME]\n\
             [--page-window | --page-open] [--state-dir DIR]\n\
      Draw a view to a picture, without a window. Every shot draws at one\n\
      fixed time (Sunday Nov 29 2026, 3 pm EST), so a picture is the same\n\
      on any day. --select SIDE:ID\n\
      selects that page (kept out of the fold of agent pages); --unfold\n\
      SIDE opens that bus's fold as Enter on it does. --from and --at draw the\n\
      slide from one thought to another, MS milliseconds in. --climb\n\
      then uses the scale bar, each step settled: up (−), down (+) or a\n\
      tick's number (Library 0), by comma, like \"0,down\". --bar draws\n\
      the pointer on its up, down or a tick's number. --hold draws\n\
      ID held (Ctrl+C); --drop opens the box Ctrl+V would. --edit draws\n\
      the focus's text being written, the cursor at LINE:COL (from 0);\n\
      --type types TEXT there (\"[[mac\" opens the pick list); with --chat\n\
      and no --edit, it's in the chat's box instead. --demo sets\n\
      kinds, stances, influence, agent labels and subjects on the focus and\n\
      its neighbours, in memory only; --kind makes the focus a claim, hunch,\n\
      position, work, group, person or question, --long a long page. --lens draws with a\n\
      lens on; --lenses opens the lens picker, --review the review list.\n\
      --changed puts three made-up changes on the panel's screen.\n\
      --question draws Ctrl+/ refused on a hunch, position or work.\n\
      --palette draws in Delve's dark (the default) or light colours.\n\
      --swatches draws every colour by role, with its contrast checks.\n\
      --shapes draws the renderer's test card instead (--at MS is its clock;\n\
      fixed colours, so --palette doesn't change it). --fills draws the\n\
      gradient fills' test card the same way.\n\
      Shots hold still unless --motion asks for one moment, MS in:\n\
      pulse (the idle pulse, the clock at MS), roll (every counter and\n\
      line rolling from a made-up earlier value), slide (the trail's last\n\
      name sliding in), lights (\"new\" lights, the sync lamp sending, the\n\
      register's blink; add --card agent-running), fill (the review\n\
      list, its first row's route filling in), hover (a card pointed at:\n\
      its way home lit, and its tooltip if its name is cut), hub (the\n\
      pointer on the hub: its tooltip if its title is cut), glide (the selection's frame sliding from the\n\
      hub to the --select card), sources (a source tick pointed at: its\n\
      line in the notes lit), source-line (a source line pointed at: its\n\
      ticks lit), arrive (\"you are here\" and the page you came from),\n\
      draw (the children's traces drawing in, as if just written), label\n\
      (the children's traces changing from a made-up earlier label), find\n\
      (with --find TEXT: the cards that don't match fading back), lens\n\
      (with --lens WORD: put on from All, cards fading back), overflow\n\
      (sides with more than fits nudging once), fold (the fold cell of\n\
      agent pages lit as one lands in it: 0 its peak, 300 on at rest),\n\
      ripple (rings spreading\n\
      from the pointer, the newest MS old), wake (the dots lifted round\n\
      the pointer, MS after it stopped) or step (with --select: an arrow\n\
      key moved the selection from the hub there MS ago, the ripple\n\
      sweeping between); --pointer X,Y places the pointer\n\
      (logical pixels; the die's lower left by default).\n\
      --pointer cap:LABEL puts the pointer on that key's button on the bar\n\
      (cap:top:Ctrl+K: the top bar's), lifted; --press holds the mouse\n\
      down where the pointer is (a cap sinks).\n\
      --lineage opens the lineage view (L) on the centre, settled:\n\
      open, end (scrolled to its last strand), or chosen:ID (that page\n\
      chosen, as ← → choose, and scrolled into view).\n\
      --timeline opens the timeline (T) on the centre: open, end (the\n\
      last row selected), meanwhile (its Meanwhile strip open, as ↓\n\
      from the last row), or selected:ID (that row selected); lines,\n\
      lines-end or lines-selected:ID: the same with its lineage layer on\n\
      (L, landed).\n\
      --health opens HEALTH (Ctrl+G) on a screen, its row N (or the\n\
      last) chosen and the map on it; health:ask, a paid model's question;\n\
      with strays, --health-marks 1,2,3 marks those rows (Space).\n\
      --files opens the Files pane (Ctrl+Shift+F) on row N (or the last;\n\
      the map on its file's page), or scrolled to its end.\n\
      --review-merge opens the review list on its first merge row;\n\
      --review-page on its first page waiting for Keep.\n\
      --settings opens the settings pane (Ctrl+,); --set NAME=VALUE\n\
      (ripple=off|ripple|wake|both, strength=faint|medium|strong,\n\
      pulse=on|off, style=silicon-rig (the one style for now),\n\
      cost=on|off, agents=folded|shown) changes one in memory, its row\n\
      chosen; row=1..8|last\n\
      chooses a row, scrolled into view (a dark-only style\n\
      refuses --palette light); motion=off draws as if the desktop's\n\
      animations were off. A shot shows no cost figures unless cost=on,\n\
      which reads the ledger under $XDG_STATE_HOME (point it at a made-up\n\
      one) as if the window opened half an hour ago.\n\
      --runs draws made-up runs (today's, a failed and a stopped one, and\n\
      earlier ones): open, the run log (Ctrl+H) open; board, only the\n\
      board's DONE row. --debrief draws a made-up Expand's debrief, built\n\
      by hand, at STOP: answer, strong, weak, refused (weak with a refused\n\
      line), followup, fix, open (left open) or a number; it needs three\n\
      children (try --focus topic-faith). page:ID makes it one Weak stop\n\
      on that page, shown (the busiest: page:aristotelian-logic);\n\
      run:RUN:N a real finished run's debrief at stop N. Page\n\
      stops float on the map where there's room; --chat empty before it\n\
      opens the chat beside it; --reply presses R there (the chat with\n\
      the debrief loaded and a made-up exchange; nothing is called).\n\
      --ui-size and --reading-size draw at those text sizes (80 to 160,\n\
      in steps of 10; 100 by default, whatever the window keeps).\n\
      --saved draws with the settings and palette the window keeps (under\n\
      $XDG_STATE_HOME/delve; read only; the cost still off) and the user's\n\
      theme files; --palette, the sizes and --set go on top. --theme\n\
      draws in a theme: a built-in name, or a .toml file (read as a user\n\
      theme), in its own palette unless --palette says. --busy puts a busy board up: three\n\
      finished runs with their labels waiting, and an agent running.\n\
      Nothing is written.\n\
      --page-window draws the page window alone (the side panel in its own\n\
      window, Ctrl+Shift+P) at --size, the main window beside it at\n\
      2560x1400; --page-open draws the main window with the page window\n\
      open (720x1280) beside it.\n\
      --state-dir DIR reads the state (the cost ledger, agent runs, the\n\
      kept settings and palette) from DIR, as XDG_STATE_HOME=DIR would.\n\
  delve shot --batch\n\
      Many shots in one process (bin/shots): the GPU opened once, each\n\
      library read once. Reads the shots on stdin, each one the arguments\n\
      that would follow `delve shot` (OUT.png first): every argument ends\n\
      with a NUL byte, and an empty argument (a second NUL) ends the shot,\n\
      as printf '%s\\0' OUT.png --focus ID; printf '\\0' writes. An argument\n\
      can't be empty. Prints each picture's path once written; a shot that\n\
      fails is said on stderr and the rest go on; exits 1 if any failed.\n"
    };
}

pub const USAGE: &str = concat!("\
Usage:
  delve [open] [--dir FOLDER]
      Open the library.
  delve --fresh [DIR]
      Open an isolated new-user test window with blank config, settings,
      and data (deleted on exit unless DIR is given).
  delve [open] (delve://page/ID[?library=SLUG] | delve://review[?pages=ID1,ID2][&library=SLUG] | PAGE_ID)
               [--review [ID1,ID2,...]] [--library SLUG | --dir FOLDER] [--focus ID] [--dry-run [--json]]
      Jump to a page or open a focused Review Queue limited to specific
      page IDs. When a window is already open for the same library, hands
      off over a local user-only Unix socket instead of opening a second
      window. --dry-run validates the target and library folder and prints
      the resolved target without opening a window.
  delve init [DIR] [--no-git]
      Create a new Delve library in DIR (default: current directory) with
      pages/, a starter README.md, FORMAT.md, a starter page, a files/
      folder for PDFs and images (written into .gitignore), and git init
      unless --no-git is given. Refuses to overwrite an existing library.
  delve import SRC [DEST] [--dry-run] [--no-git]
      Make a new library in DEST (default: SRC's name and -delve, beside
      SRC) from a folder of Markdown notes, like an Obsidian vault. Each
      note becomes a page, each folder a page above its notes (a note named
      like its folder is that page); [[links]] to notes become jumps, tags:
      subjects. Other frontmatter, embeds, other files and hidden folders
      are left out and counted. Never changes SRC; refuses a DEST that holds
      a library. --dry-run prints the report and writes nothing.
  delve scan [--weak | --warnings] [--json] [--dir FOLDER]
      List the pages and any problems, without a window. Its last line
      also counts weak reads: DOCUMENTED pages (yours or an agent's)
      with no source read in full, in excerpts or as an abstract (summary,
      refused and an untagged source don't count). They're warnings, not
      problems: the exit code is about problems only. --weak lists them
      instead of the pages; --json has them as \"weak\". It counts the
      other warnings by kind too: a when: it can't read, an influence link
      with an undated or unreadable end or no how-it's-known word, a via
      word not in the six, pushed with no source number, both pushed and
      pulled, those words on a link that isn't an influence link, and a
      stops: line on a page that isn't a root (it names the page's
      earliest influence parent), a funds, steers, served or contact
      link's when it can't read, when on a link that isn't those, a group page
      with no where: (its seat), a person page with no when: (its life
      span), as ROLE on a link that isn't served, an authored
      work whose by: names someone else, an authored work or
      position dated before the person's birth, a page under a crux
      with no for or against link to its question (crux-no-side), a
      settles: line on a page neither a crux nor a hunch, a hunch with none,
      a file:, ![[name]] or files-web.txt entry naming no file in files/ here, a file there
      with no page, kept link or highlights, files/ that git doesn't ignore, and in highlights/ a line it can't read, a file whose PDF isn't here and a stray. A file: or ![[ ]]
      name with a / or \\, or a leading ., is a problem.
      --warnings lists them (kind, page, other page, the text); --json has
      them as \"warnings\". An influence link that runs backward in time,
      DOCUMENTED on an exposure or inference link, and funds or steers
      with no source number, with a page that isn't a group at either end,
      or with influence, for or against, are problems; so are served or
      authored with no source number, on a jump, with the wrong kind at
      an end, or with influence, for, against or another tie word; and
      a contact word (taught, worked-with, related) off a jump, with no
      source number, with a page that isn't a person at either end, or
      with influence, for, against, a tie word or a second contact word;
      and crux on a jump, with for, against or a label, with another
      link word, or with an end that isn't a question; and a file: or
      ![[name]] that can't name a file in files/ (a / or \\, a leading .,
      or more than 200 bytes), or a files-web.txt line that names no
      kept copy.
      Warning kinds: unreadable-when, undated-end, unreadable-end, no-known, unknown-via, pushed-no-source, not-influence, pushed-and-pulled, format-copy, stops-not-root, group-no-where, unreadable-tie-when, when-not-tie, person-no-when, role-not-served, authored-by-other, authored-before-birth, crux-no-side, settles-not-crux, hunch-no-settles, file-missing, file-unlinked, files-not-ignored, highlight-unreadable, highlight-file-missing, highlight-not-a-file, multiple-homes.
  delve home [ID] [--json] [--dir FOLDER]
      Show the library's Home page, or set ID as Home (user-only).
  delve show [ID] [--json] [--dir FOLDER]
      Print a page, its fields and its neighbours. --json: the page as
      the phone's API gives it, its fields and its links' words.
  delve find TEXT [--limit N] [--json] [--dir FOLDER]
      The pages that best match TEXT (10 unless --limit), each with its
      id, title, kind and why it matched: title (every word inside it),
      plural, typo (a letter off; two for words of 8 or more), id or
      subject; after those, aka NAME (one of the page's aka: names,
      matched the same way). Case, accents, punctuation and small words (the, a, of)
      don't count. \"close\" marks a page whose whole title is TEXT that
      way: a likely duplicate. Run it before every delve add, and link to
      a match instead of making a new page. Reads only.
  delve find --dupes [--json] [--dir FOLDER]
      The same list as delve dupes.
  delve roots [ID] [--json] [--dir FOLDER]
      ID's influence roots, as the lineage view (L) finds them: the pages
      with no earlier influence link (a hub's whole cluster on a hub),
      oldest first. One line each: id · date as written (or no date) ·
      short title · its stops: reason, or (no stops: line). A last line
      counts them (\"8 roots, 6 with a reason\"). With no ID, every hub's,
      each under a heading, then a total. Where L would refuse (no
      influence link and no cluster), prints why and exits 1. --json:
      {page, roots: [{id, title, when, stops}]} (when or stops null where
      there's none); with no ID, a list of those, one per hub. Reads only.
  delve health [--json] [--dir FOLDER]
      The library's health: pages per topic, the 5 biggest buses, hot
      buses (more than 9 children), orphans, likely duplicates, strays,
      the agent pile and growth this week. Reads only.
  delve dupes [--json] [--dir FOLDER]
      Likely duplicate pages, keep / drop: why (the same title; or, for
      pages of one kind, every source shared, or texts alike). Local, no
      model call. Reads only.
", local_usage!(), toread_usage!(), hunches_usage!(), files_usage!(), pdf_usage!(), ingest_usage!(), web_usage!(), "  delve strays [--json] [--dir FOLDER]
      Claims, hunches and positions with no question or work above them,
      at any depth. Reads only.
  delve plugins [list | check] [--json]
      List or validate user plugins in $XDG_CONFIG_HOME/delve/plugins/
      (respecting [plugins] overrides in config.toml). Never loads plugins
      from a library folder and never runs hooks or actions.
  delve models [list] [--json]
      List built-in and configured/plugin model backends ([models.<id>] in
      config.toml and enabled plugin [[models]]), showing endpoints, modes,
      paid/network flags, and whether api_key_env is set (never secret values).
      Reads only.
  delve actions [list] [--json]
      List registered core.* and enabled plugin.* actions, their scopes,
      active keybindings from $XDG_CONFIG_HOME/delve/keymap.toml, [bar]
      overrides, warnings, and binding conflicts. Reads only.
  delve layout [--json]
      Print the effective declarative layout configuration from
      $XDG_CONFIG_HOME/delve/layout.toml (or defaults if absent) and its
      config path. Reads only.
  delve schema check [--dir FOLDER] [--json]
      Validate <library>/schema.toml (and any enabled plugin schema packs)
      against every page and custom link in the library. Reads only.
", shot_usage!(), "\
  delve --help | --version

Changing pages (the README never changes). These are for agents, so what
they write is marked as an agent's: a page they make gets 'from: agent',
and a label they set is written 'agent: LABEL' until you confirm it.
With DELVE_MODEL set (like claude/claude-opus-5-5), a new page also gets
'model: NAME' and a label is written 'agent NAME: LABEL'. They can't
change a 'long: true' page; a link to one is written in the page at the
other end.
  delve add TITLE [--child-of ID | --parent-of ID | --jump-to ID]
      A new page, linked to ID. Prints its id in [brackets]. In a run
      (DELVE_AGENT_LOG set), it and a delve page with title: refuse the
      16th new page: a run makes 15 at most; extending is unlimited.
  delve link ID (--child-of OTHER | --parent-of OTHER | --jump-to OTHER)
  delve link ID (--child-of OTHER | --parent-of OTHER) --influence --known WORD
             [--via CARRIER]... [--pushed | --pulled]
      An influence link (a parent led to its child), with how it's known:
      own-words, exposure or inference (required). --via names what
      carried it, once per carrier: book, teacher, meeting, money,
      institution or media. --pushed (someone paid or campaigned; needs
      a source number: it says the delve cite to run) or --pulled (taken
      up unasked). On a link that's there, it sets these words and keeps
      its label, stance and source numbers.
  delve link ID (--funds OTHER | --steers OTHER)... [--when SPAN]
      A tie between groups: ID funds OTHER (money passed) or steers it
      (founded it, runs it, staffs its leadership or sets its agenda).
      ID acts, so OTHER goes on ID's children: OTHER | funds | when SPAN.
      Give both for both, with one span (a year or span, as when: takes;
      --when \"\" takes it away). Each needs a source number: with none on
      the line it says the delve cite to run. On a parent-to-child link
      that's there, it adds the words and keeps its label and source
      numbers; refused when OTHER is already ID's parent, or the link says
      influence, for or against. Scan wants a group (kind: group) at
      both ends.
  delve link ID --served GROUP [--when SPAN] [--as ROLE]
  delve link ID --authored OTHER
      A person's ties (ID is the person, kind: person). --served: ID
      served GROUP (kind: group) as staff, a member or a client; a person
      sits below the groups they served, so GROUP goes on ID's parents:
      GROUP | served | when SPAN | as ROLE (as director, as client).
      --authored: ID wrote or argued OTHER (a work or a position), which
      goes on ID's children: OTHER | authored. Each needs a source
      number: with none on the line it says the delve cite to run. On a
      link that's there in that direction it adds the word and keeps its
      label and source numbers; --when \"\" and --as \"\" take the span or
      the role away. Refused when the link runs the other way, an end is
      the wrong kind, or the line says influence, for, against or
      another tie word.
  delve link ID (--taught OTHER | --worked-with OTHER | --related OTHER) [--when SPAN]
      A contact link between two people (kind: person at both ends): a
      sideways jump, so OTHER goes on ID's jumps: OTHER | taught | when
      SPAN (the years they were in reach). --taught: ID taught OTHER.
      It says a channel existed, never that an idea passed. It needs a
      source number: with none on the line it says the delve cite to
      run. On a jump that's there it adds the word and keeps its label
      and source numbers (taught only on ID's own line; worked-with and
      related wherever it's written); --when \"\" takes the span away.
      Refused when an end isn't a person or the two are parent and child.
  delve link QUESTION --crux CRUX [--off]
      CRUX (kind: question) is a crux of QUESTION: a question that
      splits it. It goes on QUESTION's children: as CRUX | crux, with
      no side and no label; evidence under the crux keeps its own for
      or against link to QUESTION. On a parent/child link that's there
      it adds the word, keeping the line. --off takes the word off and
      leaves the link. Refused when an end isn't a question, the two
      are joined by a jump, CRUX is QUESTION's parent, or the line has
      a stance, a label or another link word.
  delve unlink ID OTHER
  delve label ID [OTHER] (documented | disputed | false | none)
      The page's own label, or with OTHER, the label of their link. An
      exposure or inference link can't be DOCUMENTED (nor confirmed so).
  delve kind ID (claim | question | hunch | position | work | group | person | none)
      What the page is (none: a plain thing, like an event).
      Questions, hunches and positions take no label, so this takes it away.
  delve question ID (open | answered | none)
      Make the page a question, or not. It takes its label away.
  delve subject ID (add | remove) WORD
      One of the page's own subjects (children inherit them).
  delve stance ID OTHER (for | against | none)
      Whether the child is for or against the parent (child links only;
      not on a tie: funds, steers, served or authored).
  delve when ID TEXT        a year, a span, or \"c. 300 BC\"; \"\" takes it out
  delve where ID TEXT       a place; \"\" takes it out
  delve stops ID TEXT       why a root's line of influence stops, one
                            line; \"\" takes it out
  delve settles ID TEXT     what would settle a hunch or crux; \"\" takes it out
  delve aka ID NAMES        the page's other names, for Ctrl+K, by commas
                            (\"Bernays, E. L. Bernays\"); a second call
                            replaces them; \"\" takes them out. A comma
                            always splits, so a name can't hold one.
  delve rename ID TITLE
  delve body ID < TEXT
      Replace the page's text with what comes in on stdin (markdown).
      Each [[Name]] in it that names a page (title or id) and isn't
      linked yet becomes a jump.
  delve source ID TEXT [--read HOW]
      Add a source (who, what, date, where to read it). Prints its number.
      --read puts how it was read on the end, as \"(read: HOW)\": full,
      excerpts, abstract, summary (only search results or a catalogue
      entry), refused (the site blocked it) or wanted (not read yet;
      listed so someone gets it). Agents must give it.
  delve source ID N --read HOW
      Re-tag source N: only its (read: …) tag changes, never the label.
  delve cite ID OTHER NUMBERS
      Which of ID's sources back its link to OTHER, like \"1, 3\" (the ticks).
  delve page < TEXT
      A whole page in one call, from a here-document (delve page <<'EOF'):
      lines NAME: VALUE, then a line ---, then the page's text. title: (a
      new page) or id: (one that's there; a new title: renames it);
      child-of: / parent-of: / jump-to: ID, each with its own link-label:,
      stance: and cite: lines under it (the first link of a new page is
      made with it), and under child-of: or parent-of: an influence:
      line with delve link --influence's words (influence: exposure via
      book pulled; how it's known at least), and funds: and steers:
      lines, each with an optional span (funds: 1973–): under parent-of:
      this page acts, under child-of: the other page does; served:, with
      an optional span and role (served: 1917–1919 as director), under
      child-of: (this page is the person) or parent-of: (the group);
      authored:, no value, under parent-of: (this page is the person)
      or child-of: (the work); taught:, worked-with: or related:, with
      an optional span (taught: 1904–1909), under jump-to: (this page
      taught the other, worked with it or is related to it); crux:,
      no value, under child-of: (this page, kind: question, is a crux
      of that question); aka:, kind:, question:, when:,
      where:, stops:, settles:, label: (once each); subject: (one or
      more, by commas); and source: TEXT --read HOW, one line per source.
      It's the single commands above, played in this order: add or
      rename, the other links, aka, kind, question, when, where, stops, settles, subjects,
      sources, text, label, then each link's label, stance, cite,
      influence words and tie words; so
      it writes exactly what they would, with the same rules. All or
      nothing: every step is tried first in a scratch copy; a refusal
      names its line and nothing is written. Prints what each step did.
  delve confirm ID [OTHER]
      Confirm an agent's label: the page's own, or with OTHER, their
      link's. Agents can't.
  delve merge DROP KEEP
      Propose merging page DROP into KEEP: writes only the mark
      `merge: agent MODEL: KEEP` on DROP, for the review list. Refused
      for the root, a topic, a long page (either side), a page into itself,
      a missing page, or a page already marked.
  delve confirm DROP --merge
      Confirm the merge: DROP's sources and links move to KEEP, links to
      DROP now name KEEP, and DROP is archived; one undo step in the window.
      Agents can't.
", looked_usage!(), "\
Accepting and archiving are done in the window only.

An agent's report, for the run's debrief. Inside a run only (Delve
sets DELVE_AGENT_LOG): each call adds one line to report.jsonl in the run's
folder. Ids must exist; HOW is one of the words --read takes.
  delve report page ID NOTE        a stop: why the page matters, 1 to 3 sentences
  delve report read ID N HOW       how source N of page ID was read
  delve report fix ID NOTE         a change page ID needs that the agent didn't make
  delve report followup TEXT [ID]  something left open (about page ID, if given)
  delve report refused TEXT --could-be|--no-record|--ruled-out [--page ID]
      [--settles WHAT]   an idea refused for want of a source, sorted
  delve report < LINES             the whole report in one call, from a
      here-document: one line each, as after 'delve report' above (quotes
      and all). All are checked first; one refused writes none.

One agent run at a time (an Expand, an Ask, or a / request; RUN is the name
of its folder in ~/.local/state/delve/agents/, like 1764170000). User-only,
not agents': refused when started by one.
  delve runs [RUN]
      Every run on this library, newest first, with what it added and
      what still waits; with RUN, its pages, labels, links and files.
  delve runs RUN --steps
      The run's steps (tool calls) by kind, from its log: research,
      reading, writing (by delve command), report. Each step re-sends the
      whole conversation, so this is what drives a run's cost.
  delve runs RUN --debrief [--stop N]
      The run's debrief, as the window grades it, in few words: one line
      per stop (its number, title, label and how its sources were read),
      then the fixes and what was left open. The closing answer is only
      counted. --stop N prints stop N in full: the why list, the agent's
      note, its follow-ups and the page's source lines; --stop 0 prints
      the closing answer. For a finished run.
  Keep all and Put back all are done in the window only, on the run's
  card (coming with step 2's window work); `delve keep` and `delve
  putback` say so.
  delve runs RUN --wait
      Wait until the run ends, then print its steps (as --steps) and how
      it ended. Exits 0 when it finished cleanly, 1 otherwise.
  delve run start REQUEST [ID] [--model NAME] [--started SECS]
      A run for a research agent Delve didn't start (a T3 delegate or a
      Claude session). Makes its folder and prints the DELVE_AGENT_LOG
      line the agent puts in front of every delve command, so what it
      writes and reports is this run's: it gets a card, a run-log row
      and a debrief like Delve's own runs. ID: the page it starts from.
      NAME is said on the card as given (like t3/claude-opus-5-5).
      --started records a run after the fact. Open until finished, or
      6 hours at most.
  delve run finish RUN < REPORT
      End it, with its closing report on stdin (a here-document): the
      debrief's first stop.
  delve expand ID --dry-run [--model NAME]
  delve ask ID QUESTION --dry-run [--model NAME]
      Print the command line and instructions an Expand or an Ask from ID
      would be started with, without starting it. NAME is like
      claude/claude-opus-5-5 (the default), or a backend alone; a model
      that can't be held to Expand's and Ask's limits is refused, and says
      why.
  delve expand ID --start [--model NAME]
  delve ask ID QUESTION --start [--model NAME]
      Start it, exactly as the window does (the same folder, limits and
      3 at once), print the run and its folder, and return. It runs on
      after delve exits; an open window shows it on its board. Each start
      spends money at list price: get user confirmation before running
      each one.
  delve garden --dry-run [--model NAME]
  delve garden --start [--model NAME]
      The gardener: one run from the Library with the health report in
      its message. It proposes merges (delve merge), sub-groups for hot
      buses and parents for strays, and decides nothing. 30 minutes, 10
      new pages at most. --dry-run prints it; --start starts it as above.

The Navigator, without the window (it reads the library and writes nothing):
  delve chat MESSAGE --at ID [--select ID] [--model NAME] [--dry-run]
      One message about page ID, as a fresh chat. Prints the reply and the
      map moves Delve would make (GO, SELECT, FIND), each checked; nothing
      moves here. NAME is backend/model, like claude/claude-sonnet-5-5 (the
      default) or codex/gpt-5.5. --dry-run prints the instructions, page
      context and chat it would send, and calls no model. User-only, not
      agents'.

The estimated model cost (reads only):
  delve cost
      Delve's calls today, this week (from Monday) and this month, by
      model: backend cost estimates at API list prices, not money billed,
      from the cost ledger ($DELVE_COST_LEDGER, config.toml cost_ledger,
      or $XDG_STATE_HOME/delve/cost.jsonl) and older run folders. Calls
      with no cost are counted apart (+ N not priced).

The folder defaults to $DELVE_DIR, config.toml library_dir, the current
directory if it has pages/, or $XDG_DATA_HOME/delve/library.

Themes (docs/reference/ui-and-views.md, Themes; user themes go in ~/.config/delve/themes/):
  delve theme check FILE.toml [--out SWATCHES.png]
      Every problem with a theme file (not TOML, unknown keys, bad values,
      a based-on no theme has, contrast pairs that fail), and a swatch
      sheet of its colours and checks (beside the file unless --out).
      Exits 0 only when it's clean.

Explainers (a cue sheet; docs/explainer-cues.md; no window; only new and
sheet write the library, through the same paths as delve add):
  delve explainer new NAME --parent PAGE [--dir LIBRARY] [--music DIR]
                      [--by AUTHOR] [--avatar FILE]
      A new piece: <library>/explainers/NAME/ (or config.toml
      explainers_dir/NAME, or DIR/NAME) gets a starter cue sheet (the
      shot list's shots as placeholders, then the end card) and optional
      avatar, and the library its video page (kind: work, format: video,
      piece, stage: draft, sheet), a child of PAGE, marked from an agent.
      Refused if the folder holds anything but shot-list.md, or the page
      is there. NAME is word-SLUG or explain-SLUG.
  delve explainer sheet PAGE FILE [--dir LIBRARY]
      Points a video page's sheet: at FILE (a file name in the piece's
      explainer folder, ~/..., or an absolute path), once it loads from
      there.
  delve explainer check SHEET [--dir LIBRARY]
      Loads it (a bad or missing field, an unknown pattern, type under 34
      px are named), checks every on-screen string draws from its own
      face, every step's page is in the library and every sound is one the
      synth makes (by step number), and prints its shots and steps. In a
      sheet with strict_lengths, every move's length must be one of the
      five or say why (by shot).
  delve explainer render SHEET --at SECONDS --out FRAME.png
  delve explainer render SHEET --step N [--arriving SECONDS] --out FRAME.png
  delve explainer render SHEET --frames DIR [--fps 30] [--from S] [--to S]
                               [--autoplay SPEED] [--reduced-motion]
      --at: the video's frame at that time. --step: step N's held frame
      (from 1), or --arriving seconds into its moves. --frames: numbered
      PNGs, the video's own timing, or the steps autoplayed at SPEED.
  delve explainer export SHEET [--speed 1] [--sound] [--piece NAME] [--out FILE.mp4]
      The video, as autoplay plays it at SPEED (0.5, 0.75, 1, 1.25, 1.5 or
      2): 1080x1920, 30 fps, the closing fade included. --sound: the step
      sounds evened to -14 LUFS (without it, no sound track). Into
      ~/Videos/Delve/PIECE-SPEEDx-DATE.mp4 unless --out. Needs ffmpeg;
      never uploads. User-only, not agents'.

HTTP server (versioned /api/v1/, SSE /api/v1/events, OpenAPI 3.1, and phone app):
  delve serve [--local] [--listen ADDR:PORT] [--origin URL]... [--cors ORIGIN]...
              [--ui-dir DIR] [--dir FOLDER] [--state DIR] [--agents DIR] [--allow-agents]
      Serve the library over HTTP+JSON (/api/v1/*, /api/v1/events, /api/v1/openapi.json)
      and the built-in phone UI (or --ui-dir DIR). Paired mode requires a pairing cookie;
      --local serves unauthenticated on loopback only (default 127.0.0.1:8790; refuses
      non-loopback --listen). --cors allows specific http(s) origins (no '*'). Live
      /api/v1/agents/* and /api/v1/chat require --local --allow-agents (and confirm: true
      for agents; blocked by DELVE_LOCAL). User-only, not agents'.
  delve serve pair [--listen ADDR:PORT] [--origin URL] [--state DIR]
      Print a one-time pairing link for a phone.
  delve serve reset [--state DIR]
      Forget the pairing link and every paired phone session.
");

/// The command line, read: the command, its words and the flags the
/// headless commands use. A shot's own flags are `shot` (`ShotOptions`,
/// `src/shot.rs`).
pub struct Options {
    pub command: String,
    pub dir: PathBuf,
    /// True when `--dir` was explicitly passed on the command line.
    pub dir_explicit: bool,
    /// `delve open --library SLUG` (or `?library=SLUG` from a `delve://` URL).
    pub library: Option<String>,
    /// Validated inbound deep link (`delve://...`, `delve open ID`, `delve open --review ...`).
    pub open_target: Option<delve::deeplink::DeepLink>,
    /// `delve init --no-git`: skip `git init`.
    pub no_git: bool,
    pub json: bool,
    /// The page: `--focus ID` (the window's and a shot's centre), `show
    /// ID`, `chat --at ID`.
    pub id: Option<String>,
    /// `--select`: the cell a shot draws selected, the page a chat is on.
    pub select: Option<String>,
    /// Plain words after a writing command (ids, titles, a label).
    pub words: Vec<String>,
    /// `--child-of ID` and friends: what the thought is to ID.
    pub link: Option<(Role, String)>,
    /// `migrate --dry-run`.
    pub dry_run: bool,
    /// `--model NAME` (chat, expand, ask): claude/claude-opus-5-5,
    /// codex/gpt-5.5, or (expand, ask) a backend alone for its default.
    pub model: Option<String>,
    /// `run start --started SECS`: when an outside run really started
    /// (recording one after the fact); now when not given.
    pub started: Option<u64>,
    /// `source --read HOW`: how the source was read.
    pub read: Option<String>,
    /// `runs RUN --steps`: count the run's steps by kind.
    pub steps: bool,
    /// `scan --weak`: list the weak reads instead of the pages.
    pub weak: bool,
    /// `expand|ask … --start`: start the run (it spends money).
    pub start: bool,
    /// `runs RUN --wait`: block until the run ends, then its steps.
    pub wait: bool,
    /// `runs RUN --debrief`: the run's debrief, one line per stop.
    pub debrief_run: bool,
    /// `runs RUN --debrief --stop N`: one stop in full (0: the answer).
    pub stop: Option<usize>,
    /// `find --limit N`: how many matches (10 by default).
    pub limit: usize,
    /// `find --dupes`: pairs of likely duplicate pages instead.
    pub dupes: bool,
    /// `confirm DROP --merge`: the user confirms DROP's merge mark.
    pub merge: bool,
    /// `link … --influence --known W [--via C]... [--pushed|--pulled]`:
    /// the influence words (step 6.1), checked in `parse`.
    pub influence: Option<crate::write::Influence>,
    /// `link ID --funds|--steers OTHER [--when SPAN]`: a tie between groups,
    /// ID acting (step 7.1b). Sets `link` to `--parent-of OTHER`.
    pub tie: Option<crate::write::Tie>,
    /// `scan --warnings`: list the warnings instead of the pages. Also
    /// `files --unlinked`: only the files scan warns `file-unlinked`.
    pub warnings: bool,
    /// `delve shot`'s own flags (`src/shot.rs`).
    pub shot: ShotOptions,
    /// `index`, `near` and `dupes --meaning`'s own flags (`cli/local.rs`).
    pub local: local::LocalOptions,
}

/// Which part of Delve a parsed command goes to (`main` dispatches on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// The window (`app.rs`).
    Open,
    /// Scaffold a new library (`cli/init.rs`).
    Init,
    /// A new library from a folder of Markdown notes (`cli/import.rs`).
    Import,
    /// The reading commands (`cli/read.rs`).
    Home,
    Scan,
    Find,
    Roots,
    Health,
    Show,
    Cost,
    Models,
    Actions,
    Layout,
    Plugins,
    Schema,
    /// A picture (`shot.rs`).
    Shot,
    /// The writing and agent commands (`cli/write.rs`).
    Write,
    Runs,
    Report,
    Chat,
    /// Search by meaning (`cli/local.rs`).
    Local,
    /// The sources still to read (`cli/toread.rs`).
    ToRead,
    /// The hunches and the runs' refused ideas (`cli/hunches.rs`).
    Hunches,
    /// The library's files/ folder (`cli/files.rs`).
    Files,
    /// One PDF's pages, text and pictures (`cli/pdf.rs`).
    Pdf,
    /// Citations into work pages (`cli/ingest.rs`).
    Ingest,
    /// A web page as Markdown (`cli/web.rs`).
    Web,
}

impl Options {
    /// Where this command runs.
    pub fn group(&self) -> Command {
        match self.command.as_str() {
            "index" | "near" | "query" => Command::Local,
            "dupes" if self.local.meaning => Command::Local,
            "toread" => Command::ToRead,
            "hunches" => Command::Hunches,
            "files" => Command::Files,
            "pdf" => Command::Pdf,
            "ingest" => Command::Ingest,
            "web" => Command::Web,
            "init" => Command::Init,
            "import" => Command::Import,
            "home" => Command::Home,
            "scan" => Command::Scan,
            "find" => Command::Find,
            "roots" => Command::Roots,
            command if HEALTH.contains(&command) => Command::Health,
            "show" => Command::Show,
            "shot" => Command::Shot,
            command if WRITING.contains(&command) => Command::Write,
            command if RUNS.contains(&command) => Command::Runs,
            REPORT => Command::Report,
            "chat" => Command::Chat,
            "cost" => Command::Cost,
            "models" => Command::Models,
            "actions" => Command::Actions,
            "layout" => Command::Layout,
            "plugins" => Command::Plugins,
            "schema" => Command::Schema,
            _ => Command::Open,
        }
    }
}

const WRITING: [&str; 23] = ["add", "link", "unlink", "label", "question", "kind", "subject", "stance", "when", "where", "stops", "settles", "aka", "confirm", "rename", "accept", "archive", "body", "source", "cite", "page", "merge", "looked"];

/// Commands about one agent run: the user's, never an agent's.
const RUNS: [&str; 7] = ["runs", "keep", "putback", "expand", "ask", "run", "garden"];

/// The library's health and its parts (`health.rs`): they read only, so
/// the Navigator may run them too.
const HEALTH: [&str; 3] = ["health", "dupes", "strays"];

/// An agent's report on its run (`delve report`): agents may, and only
/// inside a run.
const REPORT: &str = "report";

/// Standalone non-`open` subcommands beyond `WRITING`, `RUNS`, `HEALTH`, and `REPORT`
/// (including top-level `main.rs` commands `explainer`, `theme`, `serve`).
const OTHER_COMMANDS: [&str; 27] = [
    "init", "import", "home", "scan", "find", "roots", "show", "shot", "chat", "cost",
    "models", "actions", "layout", "plugins", "schema", "toread", "hunches",
    "files", "pdf", "index", "near", "query", "explainer", "theme", "serve", "ingest", "web",
];

/// Returns `true` if `word` is any recognized Delve CLI subcommand (including `"open"`).
pub fn is_subcommand(word: &str) -> bool {
    word == "open"
        || WRITING.contains(&word)
        || RUNS.contains(&word)
        || HEALTH.contains(&word)
        || word == REPORT
        || OTHER_COMMANDS.contains(&word)
}

/// Every non-`open` CLI subcommand, for tests checking `--fresh` rejection.
#[cfg(test)]
pub fn non_open_subcommands() -> Vec<&'static str> {
    WRITING
        .iter()
        .chain(RUNS.iter())
        .chain(HEALTH.iter())
        .chain(std::iter::once(&REPORT))
        .chain(OTHER_COMMANDS.iter())
        .copied()
        .collect()
}

/// Commands that take plain words after them.
fn takes_words(command: &str) -> bool {
    WRITING.contains(&command) || RUNS.contains(&command) || command == REPORT
}

pub fn default_dir() -> PathBuf {
    crate::config::default_library_dir()
}

pub fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options {
        command: "open".into(),
        dir: default_dir(),
        dir_explicit: false,
        library: None,
        open_target: None,
        no_git: false,
        json: false,
        id: None,
        select: None,
        words: Vec::new(),
        link: None,
        dry_run: false,
        model: None,
        started: None,
        read: None,
        steps: false,
        weak: false,
        start: false,
        wait: false,
        debrief_run: false,
        stop: None,
        limit: 10,
        dupes: false,
        merge: false,
        influence: None,
        tie: None,
        warnings: false,
        shot: ShotOptions::default(),
        local: local::LocalOptions::default(),
    };
    if files::claims(arguments) {
        return files::parse(arguments, options);
    }
    if pdf::claims(arguments) {
        return pdf::parse(arguments, options);
    }
    if local::claims(arguments) {
        return local::parse(arguments, options);
    }
    if toread::claims(arguments) {
        return toread::parse(arguments, options);
    }
    if hunches::claims(arguments) {
        return hunches::parse(arguments, options);
    }
    if ingest::claims(arguments) {
        return ingest::parse(arguments, options);
    }
    if web::claims(arguments) {
        return web::parse(arguments, options);
    }
    // `link --influence` and its words, gathered here and checked after.
    let (mut influence, mut known, mut via, mut push) = (false, None::<String>, Vec::new(), Vec::new());
    // `link --funds|--steers|--served|--authored OTHER [--when SPAN] [--as
    // ROLE]`: (word, OTHER) as given.
    let (mut tie_words, mut tie_when, mut tie_role) = (Vec::<(String, String)>::new(), None::<String>, None::<String>);
    // `link QUESTION --crux CRUX --off`: take the word off (step 7.6a).
    let mut crux_off = false;
    // `open` deep-link inputs, reconciled after the loop.
    let mut explicit_open = false;
    let mut open_url: Option<delve::deeplink::DeepLink> = None;
    let mut open_page_id: Option<String> = None;
    let mut open_review: Option<Vec<String>> = None;
    let mut cli_library: Option<String> = None;
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        let mut value = |name: &str| {
            index += 1;
            arguments.get(index).cloned().ok_or(format!("{name} needs a value"))
        };
        match argument {
            // `delve chat`: --at is a page there, not milliseconds.
            "--at" if options.command == "chat" => options.id = Some(value("--at")?),
            "--model" if options.command == "chat" => options.model = Some(value("--model")?),
            "--dry-run" if options.command == "chat" => options.dry_run = true,
            _ if options.command == "chat" && !argument.starts_with("--") => options.words.push(argument.to_string()),
            "--json" => options.json = true,
            "--dir" => {
                options.dir = PathBuf::from(value("--dir")?);
                options.dir_explicit = true;
            }
            "--no-git" if matches!(options.command.as_str(), "init" | "import") => options.no_git = true,
            "--focus" => options.id = Some(value("--focus")?),
            "--select" => options.select = Some(value("--select")?),
            // `delve open`: --review opens the Review Queue here, not a shot's --review.
            "--review" if options.command == "open" => {
                if open_review.is_some() {
                    return Err("give --review at most once".into());
                }
                let pages = match arguments.get(index + 1).map(String::as_str) {
                    Some(next) if !next.starts_with('-') => {
                        index += 1;
                        delve::deeplink::parse_page_list(next)?
                    }
                    _ => Vec::new(),
                };
                open_review = Some(pages);
            }
            // A shot's own flags (`src/shot.rs`); none shares a name with
            // the arms below, so where they're read changes nothing.
            _ if ShotOptions::flag(&mut options.shot, argument, options.command == "shot", &mut value)? => {}
            "--child-of" | "--parent-of" | "--jump-to" => {
                if options.link.is_some() {
                    return Err("give only one of --child-of, --parent-of, --jump-to".into());
                }
                let role = match argument {
                    "--child-of" => Role::Child,
                    "--parent-of" => Role::Parent,
                    _ => Role::Jump,
                };
                options.link = Some((role, value(argument)?));
            }
            "--dry-run" if matches!(options.command.as_str(), "open" | "expand" | "ask" | "garden" | "import") => options.dry_run = true,
            "--library" if options.command == "open" => {
                let slug = value("--library")?;
                if !delve::deeplink::valid_id(&slug) {
                    return Err(format!("invalid --library slug '{slug}' (use only a-z, 0-9, _ and -)"));
                }
                if cli_library.is_some() {
                    return Err("give --library at most once".into());
                }
                cli_library = Some(slug);
            }
            "--model" if matches!(options.command.as_str(), "expand" | "ask" | "run" | "garden") => options.model = Some(value("--model")?),
            "--started" if options.command == "run" => options.started = Some(value("--started")?.parse().ok().filter(|n| *n > 0).ok_or("--started needs seconds since 1970, like 1795900000")?),
            "--read" if options.command == "source" => options.read = Some(value("--read")?),
            "--steps" if options.command == "runs" => options.steps = true,
            "--stop" if options.command == "runs" => options.stop = Some(value("--stop")?.parse().map_err(|_| "--stop needs a stop number, like 3 (0 is the closing answer)")?),
            "--limit" if options.command == "find" => options.limit = value("--limit")?.parse().ok().filter(|n| *n > 0).ok_or("--limit needs a number above 0")?,
            // `delve scan --weak` and `delve scan --warnings`.
            "--weak" if options.command == "scan" => options.weak = true,
            "--warnings" if options.command == "scan" => options.warnings = true,
            "--influence" if options.command == "link" => influence = true,
            "--known" if options.command == "link" => known = Some(value("--known")?),
            "--via" if options.command == "link" => via.push(value("--via")?),
            "--pushed" | "--pulled" if options.command == "link" => push.push(argument.to_string()),
            "--funds" | "--steers" | "--served" | "--authored" | "--taught" | "--worked-with" | "--related" | "--crux" if options.command == "link" => tie_words.push((argument.to_string(), value(argument)?)),
            "--off" if options.command == "link" => crux_off = true,
            "--when" if options.command == "link" => tie_when = Some(value("--when")?),
            "--as" if options.command == "link" => tie_role = Some(value("--as")?),
            "--wait" if options.command == "runs" => options.wait = true,
            "--debrief" if options.command == "runs" => options.debrief_run = true,
            "--start" if matches!(options.command.as_str(), "expand" | "ask" | "garden") => options.start = true,
            "--merge" if options.command == "confirm" => options.merge = true,
            "--could-be" | "--no-record" | "--ruled-out" | "--page" | "--settles" if options.command == REPORT => options.words.push(argument.to_string()),
            // `delve find TEXT [--limit N]` and `delve find --dupes` (--limit is
            // above, before anything reads `index`).
            "find" if index == 0 => options.command = argument.to_string(),
            "--dupes" if options.command == "find" => options.dupes = true,
            _ if options.command == "find" && !argument.starts_with("--") => options.words.push(argument.to_string()),
            "open" if index == 0 => {
                options.command = "open".into();
                explicit_open = true;
            }
            "init" | "import" | "home" | "scan" | "shot" | "show" | "roots" | "chat" | "cost" | "models" | "actions" | "layout" | "plugins" | "schema" if index == 0 => options.command = argument.to_string(),
            _ if options.command == "open" && argument.contains("://") => {
                if open_url.is_some() || open_page_id.is_some() {
                    return Err("open takes at most one URL or page id".into());
                }
                open_url = Some(delve::deeplink::DeepLink::parse_url(argument)?);
            }
            _ if explicit_open && !argument.starts_with('-') => {
                if open_url.is_some() || open_page_id.is_some() {
                    return Err("open takes at most one URL or page id".into());
                }
                if !delve::deeplink::valid_id(argument) {
                    return Err(format!("invalid page id '{argument}' (use only a-z, 0-9, _ and -)"));
                }
                open_page_id = Some(argument.to_string());
            }
            _ if matches!(options.command.as_str(), "init" | "import" | "models" | "actions" | "plugins" | "schema") && !argument.starts_with('-') => options.words.push(argument.to_string()),
            _ if index == 0 && HEALTH.contains(&argument) => options.command = argument.to_string(),
            _ if index == 0 && (WRITING.contains(&argument) || RUNS.contains(&argument) || argument == REPORT) => options.command = argument.to_string(),
            _ if takes_words(&options.command) && !argument.starts_with("--") => options.words.push(argument.to_string()),
            _ if options.command == "shot" && options.shot.out.is_none() && !argument.starts_with('-') => options.shot.out = Some(PathBuf::from(argument)),
            _ if matches!(options.command.as_str(), "home" | "show" | "roots") && options.id.is_none() && !argument.starts_with('-') => options.id = Some(argument.to_string()),
            _ => return Err(format!("unknown argument '{argument}'")),
        }
        index += 1;
    }
    options.shot.check_target(options.command == "shot", arguments.len())?;
    if !tie_words.is_empty() || tie_when.is_some() || tie_role.is_some() {
        options.tie = Some(tie_option(&tie_words, (tie_when, tie_role), &mut options.link, influence)?);
    }
    match options.tie.as_mut() {
        Some(tie) if crux_off && tie.crux.is_some() => tie.crux = Some(false),
        _ if crux_off => return Err("--off goes with --crux (it takes the word off and leaves the link)".into()),
        _ => {}
    }
    if options.command == "open" {
        let target_count = usize::from(open_url.is_some())
            + usize::from(open_page_id.is_some())
            + usize::from(open_review.is_some())
            + usize::from(options.id.is_some());
        if target_count > 1 {
            return Err("open: give at most one target (a delve:// URL, a page id, --focus, or --review)".into());
        }
        let url_library = open_url.as_ref().and_then(|u| u.library().map(str::to_string));
        if url_library.is_some() && cli_library.is_some() {
            return Err("open: cannot combine ?library= in the URL with --library; give one".into());
        }
        let library = cli_library.or(url_library);
        if library.is_some() && options.dir_explicit {
            return Err("open: cannot combine --dir with ?library= or --library; give one".into());
        }
        options.library = library.clone();
        options.open_target = if let Some(url) = open_url {
            Some(match url {
                delve::deeplink::DeepLink::Page { id, .. } => delve::deeplink::DeepLink::Page { id, library },
                delve::deeplink::DeepLink::Review { pages, .. } => delve::deeplink::DeepLink::Review { pages, library },
            })
        } else if let Some(id) = open_page_id {
            Some(delve::deeplink::DeepLink::Page { id, library })
        } else {
            open_review.map(|pages| delve::deeplink::DeepLink::Review { pages, library })
        };
    }
    let words = options.words.len();
    let (fits, wants) = match options.command.as_str() {
        "init" if options.dir_explicit && !options.words.is_empty() => (false, "either a folder or --dir, not both"),
        "init" => (words <= 1, "at most one folder"),
        "import" if options.dir_explicit => (false, "the folder of notes and where the library goes as words (delve import SRC [DEST]), not --dir"),
        "import" => ((1..=2).contains(&words), "a folder of notes, and where the new library goes if not beside it"),
        "add" => (words == 1, "a title"),
        "link" => (words == 1 && options.link.is_some(), "an id and one of --child-of, --parent-of, --jump-to, --funds, --steers, --served, --authored, --taught, --worked-with, --related, --crux"),
        "unlink" => (words == 2, "two ids"),
        "label" => (words == 2 || words == 3, "an id (and another id) and a label"),
        "question" => (words == 2, "an id and open, answered or none"),
        "kind" => (words == 2, "an id and claim, question, hunch, position, work, group, person or none"),
        "subject" => (words == 3, "an id, add or remove, and a subject word"),
        "stance" => (words == 3, "two ids and for, against or none"),
        "when" | "where" | "stops" | "settles" => (words == 2, "an id and the text (\"\" takes it out)"),
        "aka" => (words == 2, "an id and the names, comma-separated (\"\" takes them out)"),
        "confirm" if options.merge => (words == 1, "one id with --merge: the page whose merge mark to confirm"),
        "confirm" => (words == 1 || words == 2, "an id (and another id, for their link)"),
        "rename" => (words == 2, "an id and a title"),
        "accept" | "archive" | "body" => (words == 1, "an id"),
        "source" => (words == 2 || words == 3, "an id and the source's text, or an id and a source number with --read"),
        "cite" => (words == 3, "an id, the other id, and source numbers like \"1, 3\""),
        "looked" => (words == 1, "the search note text"),
        "page" => (words == 0, "its lines on stdin, as a here-document (delve page <<'EOF'), and nothing after it"),
        "runs" if options.stop.is_some() && !options.debrief_run => (false, "--debrief with --stop: delve runs RUN --debrief --stop N"),
        "runs" if options.debrief_run && (options.wait || options.steps) => (false, "one of --debrief, --steps or --wait, not two"),
        "runs" if options.debrief_run => (words == 1, "one run with --debrief"),
        "runs" if options.wait => (words == 1, "one run with --wait"),
        "runs" if options.steps => (words == 1, "one run with --steps"),
        "runs" => (words <= 1, "nothing, or one run"),
        "keep" | "putback" => (words == 1, "a run, like 1764170000 (delve runs lists them)"),
        "run" => match options.words.first().map(String::as_str) {
            Some("start") => ((2..=3).contains(&words), "start, what it researches, and the page it starts from if any"),
            Some("finish") => (words == 2, "finish and the run, with the closing report on stdin"),
            _ => (false, "start or finish"),
        },
        "expand" => (words == 1, "an id"),
        "garden" => (words == 0, "nothing but --dry-run or --start (and --model NAME)"),
        "merge" => (words == 2, "the page that would go and the page it goes into: delve merge DROP KEEP"),
        "ask" => (words == 2, "an id and the question"),
        "chat" => (words == 1 && options.id.is_some(), "a message and --at ID"),
        "find" if options.dupes => (words == 0, "nothing after --dupes"),
        "find" => (words >= 1, "the words to look for, like delve find \"secret societies\""),
        "models" => match options.words.as_slice() {
            [] => (true, ""),
            [sub] if sub == "list" => (true, ""),
            _ => (false, "list (or nothing)"),
        },
        "actions" => match options.words.as_slice() {
            [] => (true, ""),
            [sub] if sub == "list" => (true, ""),
            _ => (false, "list (or nothing)"),
        },
        "layout" => (words == 0, "nothing (optional --json)"),
        "plugins" => match options.words.as_slice() {
            [] => (true, ""),
            [sub] if matches!(sub.as_str(), "list" | "check") => (true, ""),
            _ => (false, "list or check (or nothing for list)"),
        },
        "schema" => match options.words.as_slice() {
            [sub] if sub == "check" => (true, ""),
            _ => (false, "check"),
        },
        _ => (true, ""),
    };
    if !fits {
        return Err(format!("{} needs {wants}", options.command));
    }
    if options.start && options.dry_run {
        return Err(format!("{}: --start starts the run and --dry-run only prints it; give one", options.command));
    }
    if options.link.is_some() && !matches!(options.command.as_str(), "add" | "link") {
        return Err("--child-of, --parent-of and --jump-to go with add or link".into());
    }
    if options.weak && options.warnings {
        return Err("scan: give one of --weak or --warnings".into());
    }
    if influence {
        options.influence = Some(influence_words(known.as_deref(), &via, &push, options.link.as_ref().map(|(role, _)| *role))?);
    } else if known.is_some() || !via.is_empty() || !push.is_empty() {
        return Err("--known, --via, --pushed and --pulled go with --influence".into());
    }
    options.shot.check(options.command == "shot")?;
    Ok(options)
}


/// Under a research agent (Delve sets `DELVE_AGENT`), only reading and the
/// writing commands, on the agent's own research folder: no other folder,
/// no pictures written anywhere, no window, and no text read from a file.
pub fn agent_may(arguments: &[String], options: &Options) -> Result<(), String> {
    agent_may_in(std::env::var_os("DELVE_AGENT"), arguments, options)
}

// --- Who may run what: the user only, the Navigator, an agent ---

/// `delve explainer` writes pictures and reads files outside the library:
/// User's, never a research agent's or the Navigator's.
pub fn explainer_may(agent: Option<std::ffi::OsString>, read_only: bool) -> Result<(), String> {
    if agent.is_some() {
        return Err("agents can't use 'explainer' (it writes pictures)".into());
    }
    if read_only {
        return Err("the Navigator only reads the library: 'explainer' isn't allowed here".into());
    }
    Ok(())
}

/// `delve serve` opens a network server: user-only, never a research agent's
/// or the read-only Navigator's.
pub fn serve_may(agent: Option<std::ffi::OsString>, read_only: bool) -> Result<(), String> {
    if agent.is_some() {
        return Err("agents can't use 'serve' (it opens a network server)".into());
    }
    if read_only {
        return Err("the Navigator only reads the library: 'serve' isn't allowed here".into());
    }
    Ok(())
}

/// Under a Navigator chat (`models` sets `DELVE_READ_ONLY`), only the
/// reading commands: a second wall behind each CLI's own limits.
pub fn read_only_may(read_only: bool, options: &Options) -> Result<(), String> {
    local::read_only_may(read_only, options)?;
    files::read_only_may(read_only, options)?;
    pdf::read_only_may(read_only, options)?;
    if read_only && !matches!(options.command.as_str(), "near" | "query" | "files" | "pdf") && !matches!(options.command.as_str(), "scan" | "show" | "find" | "roots" | "schema" | "models" | "actions" | "layout" | "toread") && !HEALTH.contains(&options.command.as_str()) {
        return Err(format!("the Navigator only reads the library: '{}' isn't allowed here (use scan, show, find, health or toread)", options.command));
    }
    Ok(())
}

/// `agent_may`, with DELVE_AGENT given (None: not under an agent).
fn agent_may_in(own: Option<std::ffi::OsString>, arguments: &[String], options: &Options) -> Result<(), String> {
    // DELVE_AGENT holds the agent's research folder.
    let Some(own) = own else { return Ok(()) };
    if RUNS.contains(&options.command.as_str()) {
        return Err(format!("'{}' is user-only: an agent's work waits for review", options.command));
    }
    // Both must resolve: two failed lookups (None == None) aren't the same folder.
    let same = matches!((std::fs::canonicalize(&options.dir), std::fs::canonicalize(&own)), (Ok(a), Ok(b)) if a == b);
    if arguments.iter().any(|a| a == "--dir") || !same {
        return Err("agents work only in their own research folder (no --dir)".into());
    }
    // `files`: list and add (`cli/files.rs` refuses rename and trash in a run).
    let reading = ["scan", "show", "find", "schema", "files", "web"];
    if !reading.contains(&options.command.as_str()) && !WRITING.contains(&options.command.as_str()) && options.command != REPORT {
        return Err(format!("agents can't use '{}'", options.command));
    }
    let reads_stdin = matches!(options.command.as_str(), "body" | "page") || (options.command == REPORT && options.words.is_empty());
    if reads_stdin && stdin_is_a_file() {
        return Err("agents write text with a here-document (<<'EOF'), not from a file".into());
    }
    Ok(())
}

/// True when stdin is a file on disk (a `< file` redirect), not a pipe or a
/// here-document's temporary file.
fn stdin_is_a_file() -> bool {
    match std::fs::read_link("/proc/self/fd/0") {
        Ok(target) => {
            let target = target.to_string_lossy();
            target.starts_with('/') && !target.ends_with("(deleted)") && !target.starts_with("/dev/null")
        }
        Err(_) => false,
    }
}

/// Under an agent, says what a change wrote, in the file Delve gave it, so
/// Delve knows what to commit: "wrote PATH" and "added ID" lines.
fn tell_agent_log(change: &crate::write::Change, added: Option<&str>) {
    page::tell(agent_log().as_deref(), change, added);
}

/// `$DELVE_AGENT_LOG`: the run's `written.log` (None: not in a run).
fn agent_log() -> Option<PathBuf> {
    std::env::var_os("DELVE_AGENT_LOG").filter(|l| !l.is_empty()).map(PathBuf::from)
}

/// Everything on stdin (a here-document).
fn read_stdin(what: &str) -> Result<String, String> {
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| format!("can't read {what} from stdin: {e}"))?;
    Ok(text)
}

#[cfg(test)]
mod tests;
