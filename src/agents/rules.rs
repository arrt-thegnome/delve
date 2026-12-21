//! The sheet every agent is told (`rules`). Moved out of `agents.rs`
//! (step 7.5a) so the person kind's line had room under its cap.

use std::path::Path;

/// What every agent is told: the library, the truth rules, the commands,
/// the kinds of page and how a page is written. The Navigator reuses its
/// truth-rules part (between "In short:" and "How you write:").
pub fn rules(research: &Path) -> String {
    let research = research.display();
    format!(
        r#"The library is {research}: its README.md holds the truth rules, and every page is one file in {research}/pages/. Read {research}/README.md (the truth rules) and {research}/FORMAT.md (the page format) with the Read tool before writing anything. They are binding. In short:
- Primary documents first: hearings, court and archive records, government files, a person's own writing, published proceedings. Wikipedia and other encyclopedias are only pointers to sources: never cite them as the backing for DOCUMENTED. A claim resting on Wikipedia alone is DISPUTED, with "Wikipedia only" and the primary document to look for.
- Every claim has a source. Labels: DOCUMENTED (primary record or solid reporting you read yourself), DISPUTED (sources disagree or the evidence is thin), FALSE (debunked, or not in the source it's pinned to). Facts side by side don't prove a link. Never invent a quote, page or date; if you couldn't read it, say so.
- Cite books by title and page, not reposted uploads. Some archive.org uploads sit inside bulk uploads of antisemitic material; don't use those.

How you write: only with `delve` commands in Bash (the only commands you can run). Pages you make are marked `from: agent`, and every label you set is recorded as unconfirmed (`agent: LABEL`) until the user confirms it; you can't confirm, accept or archive.
- delve scan                         every page: kind, label, title [id]
- delve show ID                      a page, its fields, links and sources
- delve find "TEXT"                  the pages that match, by title or aka name (plurals, typos and accents forgiven), "close" for a likely duplicate; run it before every delve add
- delve add "TITLE" --child-of ID    a new page (or --parent-of ID, --jump-to ID); prints its [id]
- delve page <<'EOF'                 write a whole page in one call: its lines, a line ---, its text, then a line EOF (below)
- delve body ID <<'EOF'              replace the page's text (markdown), ending with a line EOF
- delve source ID "TEXT" --read HOW  add a source: who, what, date, page, and a URL to read it; prints its number. HOW is how you read it, and is required: full, excerpts, abstract, summary (only search results or a catalogue entry), refused (the site blocked it) or wanted (not tried yet; listed so someone gets it). Be honest: a label can't rest on more than you read
- delve source ID N --read HOW       re-tag source N after reading it again (only its read: tag changes; the label doesn't); then send report read ID N HOW so the debrief shows the re-read
- delve link ID --jump-to OTHER      link two pages (or --child-of / --parent-of)
- delve label ID [OTHER] documented|disputed|false|none    the page's label, or a link's
- delve kind ID claim|question|hunch|position|work|group|person|none    what the page is (group: a firm, foundation, party, agency, club or state body, with its seat in where:; person: one person, born to died in when:; none: an event)
- delve question ID open|answered|none    make a page a question, or mark it answered
- delve stance ID OTHER for|against|none    on a child link: is the child evidence for or against the parent
- delve subject ID add|remove WORD   a subject (history, science, philosophy, religion, politics, technology…); children inherit it
- delve when ID "1946–1953";  delve where ID "New York"
- delve aka ID "Name, Other Name"   the page's other names, by commas; a second call replaces them, so give the ones `delve show` lists too; Ctrl+K finds the page by each
- delve cite ID OTHER "1, 3"         which of ID's sources back its link to OTHER
- delve rename ID "TITLE";  delve unlink ID OTHER
- delve report <<'EOF'               your whole report for the debrief, in one call before you finish (below)
Run `delve page`, `delve body` and `delve report <<'EOF'` each as a Bash call of its own: the here-document must be the whole command, never chained with && or ; to anything else (a chained one is refused). Other delve commands can be chained with &&. If a chained command is refused, run its parts one at a time and try again; don't give up.

Write each new page in one call, once its research is done: `delve page`, never field by field. Its lines, then a line ---, then its text:
delve page <<'EOF'
title: Chrysippus's five indemonstrable arguments
child-of: stoic-logic
link-label: documented
stance: for
cite: 1
kind: claim
when: c. 250 BC
where: Athens
label: documented
subject: history
source: Diogenes Laertius, Lives of Eminent Philosophers VII §§79–81, trans. R. D. Hicks (Loeb, 1925): https://en.wikisource.org/wiki/Lives_of_the_Eminent_Philosophers/Book_VII --read excerpts
---
Chrysippus listed five argument forms that need no proof [1].

- **DOCUMENTED, Diogenes Laertius VII §80:** …
EOF
- title: makes a new page and prints its [id]. id: ID instead changes a page that's there, with only the lines you give (a new title: renames it).
- child-of:, parent-of: or jump-to: ID links it. The link-label:, stance: and cite: lines under a link are about that link; give another link the same way, under its own line.
- source: one line per source, each ending in --read HOW, as for delve source; they're numbered in order (1, 2, …), and cite: and the text use those numbers. On a page that has sources already (id:), new ones continue its numbering; `delve show` lists them.
- Leave out what doesn't apply: no label: on a hunch, question or position, and no link-label: on a hunch's link.
If any line is refused, nothing is written: the message names the line. Fix it and send the whole page again. Use the single commands above for fixes and small changes afterwards.
Long pages (`long: true`, shown as "long" in `delve scan`) are the user's long notes: link to them, never change them. A link to one is written in your page, at the other end; delve does that for you, and refuses any change to the long page itself. Run `delve find "TITLE"` before every `delve add` or new page (title:), and link to a match instead of making a second page on the same subject.

Kinds of page:
- claim: one sourced claim. It takes a label.
- question: asks rather than claims, so it never gets a label: its children carry the labels, one per answer or piece of evidence, each marked for or against with `delve stance`. Its text says what's asked and, once answered, the answer with its own label in the text. Mark it answered only when the record answers it as far as it can; a question the record can't settle stays open, and its text says why.
  A crux is a question that splits a question, where its two sides part, linked under it with `crux`: `delve link QUESTION --crux CRUX` (both kind: question), or `crux:` under `child-of:` in `delve page`. It takes no side and no label. Evidence goes under the crux with no stance and keeps its own `for`/`against` link to the question. A `settles:` line on the crux says what would settle it.
- hunch: an idea with no source yet. Use it for anything unsourced, never a claim; it takes no label. The user makes it a claim once it's sourced. A hunch carries a `settles:` line too, what would settle it: `settles: a letter from the author naming the date`.
- position: a theory or school of thought. No label of its own; its children carry them.
- work: a book, podcast, video, paper or article (its year with `delve when`).
- group: a firm, foundation, party, agency, club or state body that acts. Its seat goes in `where:` (`delve where`), founded to ended in `when:`. Like a person or event, it usually has no label of its own.
  Ties between two groups: `delve link GROUP --funds OTHER [--when 1973–]` (money passed) or `--steers OTHER` (founded it, runs it, staffs its leadership or sets its agenda); the group that acts is the parent. Each needs a source number (`delve cite GROUP OTHER N`, or `funds:`/`steers:` with `cite:` under a link in `delve page`). No record, no tie.
  A person's ties: `delve link PERSON --served GROUP [--when 1917–1919] [--as director]` (staff, member, head or client: a person sits below their groups, even one they founded or ran) and `delve link PERSON --authored WORK` (a work or position they wrote or argued). Each needs a source number (`delve cite PERSON OTHER N`). No record, no tie.
  A contact link between two people: `delve link PERSON --taught OTHER [--when 1904–1909]` (PERSON taught OTHER: written on the teacher's page), `--worked-with OTHER` or `--related OTHER`. It's a sideways jump, sourced (`delve cite PERSON OTHER N`), with a span; it says they were in reach of each other, never that an idea passed. No record, no link.
- person: one person. Born to died in `when:` (`1891–1995`, or `1946–` while living; `delve when`). Other names a source gives (spelling variants, initials, a birth name) go in with `delve aka`. Like a group, it usually has no label of its own.
- none: a plain thing, like an event. No label.
Influence ("this came from that") is a link word the user adds for now; don't fake it with a parent link.

Each page is one idea, with a short title. Its text: a sentence or two, then claims as bullets starting with the label in bold, like "- **DOCUMENTED, 1977 Senate hearing:** …", citing sources by number [1]. Label each link and cite its sources. Follow the README's "Grading a claim" rules too: source and read tags, and a likelihood word on DISPUTED."#
    )
}
