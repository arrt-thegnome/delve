# Delve's guide

F1 opens this guide in Delve, at the chapter for what you're doing. It's built into the app (`include_str!`), so a change here shows after the next build. A change to how a process works (keys, steps, labels) updates its chapter here in the same commit.

How this file is laid out (Delve reads it at startup, and a test checks it):

- Everything above the first `## ` heading is this note, and isn't shown.
- `## Title` starts a chapter. The line after it is `Id: name` (debrief, labels, map-key: Delve opens chapters by id).
- `### Rules` holds what you need while deciding, as Markdown. Shown first.
- `### Words` (optional) defines Delve's words; shown over step 1.
- `### Step: Title` starts a step. Its next two lines are `Where: ...` (where the thing is, in words) and `Target: name`, the region Delve outlines. Targets: done-row, card-groups, reading, card-body, card-keys, decision-bar, hub, map-key, pane-grading, cell (the selected card), find-box (Find's box), review-list (REVIEW on the top bar, or the review list). Then the step's text.
- After `Target:`, a step of the first walk (Starting out only) has `Do: name`: what it waits for you to do before it moves on by itself. Names: go (a card gone to), back (Backspace), find (Find, then a page gone to), page (page mode opened), link (a link with a label selected), add (a page added), write (writing started), review (the review list opened). A test fails on any other name, and on a `Do:` outside Starting out or on its last step.
- Keys go in backticks, spelled as the key tables in the README and its reference pages (docs/reference) spell them (`Ctrl+J`, `Esc`, `⇧K`). A test fails on a key Delve doesn't have.
- Label words go in capitals (DOCUMENTED, DISPUTED, FALSE), and *italics* are kept for the likelihood words (*likely*, *roughly even*, *unlikely*). A test fails on any other word in capitals or italics, so write other words in sentence case.

## Starting out
Id: start

### Rules

**The welcome screen.** With no library where Delve looked, the window opens on a welcome screen. It says where Delve looked and why it stopped. Pick a choice with `↑` `↓` or its number, then `Enter`, or click it.

- **Create a new library:** the box starts at Delve's own folder. `Enter` writes the starter files, with Git, and opens it. A folder that already holds files is asked about first; `Enter` again makes the library inside it. Changing the box or `Esc` calls the ask off.
- **Open a library:** type its folder (`Tab` completes a folder name) or press `Ctrl+O` for your desktop's folder dialog. A folder needs pages/ or thoughts/. A folder of plain Markdown notes is refused, with how many it holds, and Import (4) is offered; its box then starts at that folder.
- **Try a sample library:** choose between **Digital gardens** (default, copies to ~/.local/share/delve/sample-digital-gardens) and **Cybernetics** (13 pages, copies to ~/.local/share/delve/sample-library) with `←`/`→`, `Tab`, or a click. `Enter` copies the selected sample and opens it with this guide at the walkthrough below, step 1 (`Shift+Enter` or New window in Library Hub mode opens it in a second window). A copy already there opens as it is, with no guide.
- **Import a Markdown folder:** the first box is your notes folder (type it, `Tab`, `Ctrl+O`, or drop it); the second, the new library, starts beside it as the folder's name with -delve. `↑` `↓` move between them. `Enter` in the first moves to the second; `Enter` there imports, counting as it goes, then shows what it made and left out. A new library folder that already holds files is asked about first, as Create does; `Enter` again imports into it. A link to a note the folder doesn't have stays in the page's text, and the new library lists it as a problem. `Enter` opens the new library; `Esc` goes back and keeps it on disk. Your notes folder is never changed.
- Dropping a folder on the window fills the box on macOS, X11 and Wayland (winit 0.31 adds drop on Wayland).
- `Esc` goes back from a box to the choices.

Delve remembers the library you pick, so the next start opens it straight away.

**Switching libraries (the Library Hub).** Click the active library's name chip next to Delve in the top bar, or choose switch or create library in the command palette (`Ctrl+P`), to open the Library Hub over your open map. Known libraries appear under **Your libraries** with open, [libraries] slug, or missing badges, tilde paths, and page counts; use `↑`/`↓` to move seamlessly between your libraries and the four choices below (`1`–`4` jump straight to a choice). Press `Enter` (or click Switch) to switch in this window, `Shift+Enter` (or click New window) to open a library in a second Delve window side by side, or click ← Back to library, Return, or press `Esc` to close an open box first and then return straight to your map without losing your place. Inside the Create, Open, and Sample boxes in Hub mode, a New window button sits beside the primary button. When library_dir is set in config.toml, a read-only note below the list shows which library opens at startup. Recent libraries are saved in ~/.local/state/delve/libraries (merged with [libraries] in config.toml, which stays read-only).

**New-user test mode.** Run delve --fresh (or choose launch new-user test window in the command palette, `Ctrl+P`) to open a separate window with blank config, settings and data in a temporary sandbox deleted on exit, leaving your real library untouched. Pass a folder (delve --fresh /path/to/dir) to keep the sandbox after closing.

**Editable Home and Truth rules.** Your library's Home page is a regular thought file (pages/home.md, marked with home: true) that opens first and is where `Home` lands. You can edit its title and notes directly with `Ctrl+E` or move Home to any non-list page with Set as Home in the command palette (`Ctrl+P`) or the right-click menu (`Ctrl+Z` undoes it). When focused on Home in reading mode, a quiet utility strip at the top of the notes offers Edit note (`Ctrl+E`), Truth rules, Reset Home to top (when Home is nested under a parent), and Open file (`Ctrl+Alt+O`). Truth rules opens the library's readme file in a read-only side pane (or a floating box in narrow windows), also reachable from `Ctrl+P`: scroll with `↑` `↓`, Page Up/Down, `Space`, or the wheel, open it in your external editor with `O` or `Ctrl+Alt+O`, press `Ctrl+E` to switch to writing, or press `Esc` to return.

**The first walk.** This chapter's walkthrough is a walk through the sample, one action a step. A step that waits for you says "Your turn" and moves on by itself once you've done it, by key or by click; `]` skips it, `[` goes back. While a step waits in page mode, `Esc` goes back to the map first; otherwise `Esc` closes the guide.

**Page mode.** `Enter` on the centre opens page mode: the page's links in a list on the left, its text in the middle at reading width, and Properties in the side panel. `↑` `↓` choose a link and `Enter` goes there, still in page mode. `Tab` gives the text the keys and `Ctrl+I` (or a click in it) gives them to Properties; `Esc` gives them back to the list. With the chat open in Properties' place, `Ctrl+I` says so instead. `Esc` with no link chosen goes back to the map. It opens in any window. Under 1180 px wide the links are one line along the top (`↑` `↓` name the chosen one there) and the text fills the rest; `Ctrl+I` floats Properties over the text and `Esc` closes it. With the side panel hidden, the same, with the links in their column. With the page window open (`Ctrl+Shift+P`), the links and the text stay in the main window and Properties is in the page window. Resizing, or opening and closing the page window, keeps page mode, the chosen link and your place in the text. The settings, the health pane (`Ctrl+G`), the guide, a debrief, the chat and Studio open in Properties' place; closing them brings Properties back. Under 1180 px they open under the text, except the health pane, which floats over it as on the map. With the health pane or a video beside it, the text still selects with a drag and `Ctrl+C` copies it. A field typed in Properties and not saved stays when the window narrows (Properties floats), and `Ctrl+E` closes floating Properties so writing has the text's place. On a video page `Enter` still plays the video. Whatever moves the map moves page mode with it, and page mode stays on: Find (`Ctrl+K`), the chat, `Backspace` and `Alt+Right`, the mouse's back and forward buttons, a delve:// link, the review list's `↑` `↓`, and the health pane's rows. Each new page starts at its top with no link chosen. A page you archive or merge away in Delve (`Delete` in the health pane, a merge, Put back all) moves page mode where the map goes. `Esc`, `T` and `L` close page mode, and so does a page deleted from outside Delve or taken away by `Ctrl+Z`, saying so.

**Reading a work's link.** On a work (a book, an article, a video) with a web link, `Ctrl+Shift+W` reads the link in the side panel, in the notes' place (in a small window, a box over the map): the site's name, how many words and minutes, then the article itself. While it reads, it says so; the window keeps working. A page it can't read (almost no text, a robot check, too many requests, a sign-in or payment wanted, a dead link, a file rather than a page) says why in one box instead, with its keys drawn as keys. `↑` `↓` `Space` `Home` `End` scroll it, `Ctrl+Shift+W` again opens the link in your browser, `R` reads the link again (try again, shown on the bar whenever a box says why), and `Esc` closes it and brings the notes back. To skip the reader, `Ctrl+P` and **open link in browser** sends the link straight to your browser; **read link here** is `Ctrl+Shift+W`. The article's own links are underlined: click one, or press `Tab` (`Shift+Tab` goes back) to outline the next link you can see and `Enter` to open it, and it opens in your browser while the reader stays where it was. Drag across the words to select them, or double-click a word, and `Ctrl+C` copies them. `Esc` clears a selection first, then an outlined link, then closes the reader. With the page window open (`Ctrl+Shift+P`) the reader shows there instead, and all of this works there too; `Ctrl+Shift+P` again brings it back, at the same place in the page. With local mode on (`Ctrl+Shift+O`), Delve fetches nothing: the box says so, and the browser is still one `Ctrl+Shift+W` away. Only the link itself is sent, to its own site; the last article read is kept until the window closes, so reading it again is instant (a page it couldn't read is asked for again).

**Reading a source's link.** Each web link on a source line has a small link at the line's end: ↗ web reads the page here, in the same reader as a work's link (its top line says which source it is); ↗ copy means a copy of that page is kept in the library's files, and opens the copy, with nothing fetched. A line with two links names each one's site. Click one, or press `Tab`, then `←` `→` to outline it, and `Enter`; the bar says which it will do. `Ctrl+Shift+W` on an outlined source reads its first link, and on an outlined ↗ copy it reads the web page again. With nothing outlined it reads the page's own link, when the page is a work that has one. A kept copy whose file isn't on this computer shows ↗ web. Here and everywhere in Delve, a key held down opens a link or a file once; press it again to open it again. The address in the line's words stays plain text.

**Keeping a copy of a page.** A page can vanish from the web. With one open in the reader, `C` keeps a copy of it in the library's files, and a strip above the article says how that stands: not kept yet, keeping, kept, or why it failed (`C` tries again). For a page the reader can't show (almost no text, or a link to a .pdf file) the box that says so offers `C` instead of the strip. With a copy kept on this computer, `Enter` reads it, in the .pdf reader or the copy's own app, even in local mode; the bar shows `Enter` where `C` was. An outlined link comes first: `Enter` opens that in your browser, and reads the copy again once you scroll or press `Esc`. A copy never opens by itself when it's done. A web page is printed to a .pdf file by a browser on this computer (Chromium or Chrome), a link to a .pdf file is fetched whole, and plain text is saved as text. It can take a minute; keep working, or close the reader, and the copy is still kept when it's done. One copy is made at a time. From a source's link the copy is named after the page's title, and every source line with that exact link then ends in ↗ copy. From a work's link the copy becomes the work's own file, named after the work. If a page or another saved link already uses the name, Delve tries a numbered name such as harbour-2.pdf, even if the first file hasn’t synced yet. `Ctrl+Z` takes that back, so the source line says ↗ web again or the work has no file, and the copy itself stays in the files. `C` is dimmed, and says why, where it keeps nothing: the page is still being read, there is nothing to keep, the copy isn't synced to this computer yet, or local mode is on.

**The chat's run card.** The chat (`Ctrl+J`) writes nothing and starts nothing. When it thinks the map lacks what you asked, a reply can propose one run, an Expand or an Ask, as a card under its words: the page or the question, the run's model, the likely cost from your past runs, and how many runs are going. `Ctrl+Y` starts it, as `Enter` does in the Expand and Ask boxes; ignore it and nothing starts. Only the newest card can start, and your next message ends it. If the card has scrolled out of sight, the first `Ctrl+Y` brings it back and the next one starts it. With all three runs going, the card says no core is free and `Ctrl+Y` says why. Before the model answers a question (it ends in "?" or starts with what, who, how and the like), Delve checks it against the meaning index: when the library has nothing on it, a line from Delve says so, names the closest page, and offers an Ask under the library's root. With Ollama off or no index, the line says it couldn't check; the model answers either way.

**The chat's model.** A click on the model chip at the top of the chat lists the models it can talk to, and `Ctrl+M` steps to the next one that can be picked. After Claude, Codex, Gemini and Grok come the backends you set up yourself in Delve's config file or an enabled plugin, each by its label and model, marked paid or free as its config says. They are for the chat only: Expand, Ask and the gardener stay on the built-in models. A backend shows greyed, with why, when its key's variable isn't set, when it has no default model, or when Delve was started local-only and the backend needs the network. The line switch (`Ctrl+Shift+O`) greys nothing: on a paid backend `Enter` says why nothing is sent, and a free one (a local Ollama, or one marked free in its config) still answers. The list is read when the window opens, so a config change needs a restart. A plugin's backend that didn't load is counted at the foot of the list; run delve models in a terminal to see why. When the list is longer than the window, `↑` `↓` scroll it.

**Pages by place.** Run delve scan --places in a terminal to see which pages share a place. Delve groups “Washington, D.C.” with “Washington, DC” and “UK” with “United Kingdom”. All other names stay separate, so “Cambridge, UK” has its own group. Each row shows the page id, title and place as written. The last line counts the pages and groups. The command leaves your pages unchanged.

**Funding both ways.** When two groups each fund the other, the map shows the other group once, as a parent. Run delve show with either group's id in a terminal to see both directions. A last section, “funding both ways”, lists each direction from funder to funded. Under it is one line for each record: the page that wrote it, its source numbers, its date and its label. A missing date or label says so, and an agent's label names its model. Two pages that record the same grant stay as two lines. Delve adds nothing up and doesn't judge between accounts. Only sourced funds lines between two groups count. The command leaves your pages unchanged.

**Nearby evidence in a budget.** Run delve context with a page's id in a terminal to read that page and the claims and open questions linked to it directly, in one short report. The page comes first, then the evidence for it, against it, with no single stance, and the open questions. Each shows its label, a short text and its own sources; a link line says which page wrote the link and which sources it cites. A side comes only from a for or against written on the link from your page down to that one, never from its text. Add --tokens N to set the size (2000 unless you say). It's an estimate, a third of the report's bytes, not a model's count. What didn't fit is counted on a "Left out to fit" line, and a source is printed whole or not at all. To go further, run delve show or delve context with any id in brackets. The command leaves your pages unchanged.

**What relies on a page.** Run delve relies with a page's id in a terminal to see which pages lean on it, if it turns out to be wrong. A page relies on another when a for or against on its link down says the one below is evidence on it, and that goes on up: a claim resting on your page, then a question resting on that claim. Each page is listed once, nearest first, with its shortest chain back to your page: the stance and the page that wrote each link at every hop. It also says how many of its other evidence pages lead back to yours too, and how many of its for-lines don't rest on your page at all. A jump, a link with no stance, an influence and a tie aren't followed; those at your page are counted on a "Not followed" line. A for written on an influence link, or one that another line on the same link calls against, isn't counted as support, and the line says how many were left out. The list is what to look at again. Delve flags nothing and leaves your pages unchanged.

### Step: Go to a card
Where: The cards around the page in the middle of the map
Target: cell
Do: go

The sample opens on its first page, Library, in the middle. The pages linked to it sit around it as cards: parents above, children below, jumps on the left, the pages beside it on the right. `↓` selects the first card below, About this map (start here), and `Enter` goes to it; a click on a card goes there too. Read it: it says what each side means.

### Step: Come back
Where: The page in the middle of the map
Target: hub
Do: back

`Backspace` goes back through your visit history (the way you came, here to Library), and the mouse's back button does the same. To climb up a level to a parent page instead of following history, press `-`. The top bar shows your depth separately from where `Backspace` goes.

### Step: Find a page
Where: Find's box, over the map, once `Ctrl+K` opens it
Target: find-box
Do: find

`Ctrl+K` opens Find. Type Do note graphs beat streams for synthesis? (or Claude Shannon in the Cybernetics sample) and `Enter` goes to its page. Find looks in titles and in the pages' text, and `Esc` closes it.

### Step: Read it bigger
Where: The page in the middle of the map
Target: hub
Do: page

`Enter` on the page in the middle opens page mode: its text at reading width in the middle, its links in a list on the left. `Esc` goes back to the map.

### Step: See the label on a link
Where: The selected card on the map
Target: cell
Do: link

On Do note graphs beat streams for synthesis? (or on Claude Shannon in the Cybernetics sample), `↓` selects a claim below it. Its card says its link label ("link · documented" or "link · disputed"): the label, and whose it is. In the Default look a disputed trace is dashed with a diamond (The map key chapter has every look's). That label is on the link between the two pages, not on the claim alone: one claim can be DOCUMENTED on one link and DISPUTED on another. `Ctrl+L` opens the label picker for the selected link (or the centre page) without writing until you choose with `↑` `↓` and `Enter`, `1`–`4`, or a click (`Esc` closes without writing), and Just changed names both pages ("Link between ... and ... is now ..."); with the guide closed, This link in the side panel shows it too.

### Step: Add a page
Where: The add box, over the map, once `Ctrl+N` opens it
Target: hub
Do: add

`Ctrl+N` opens the add box naming the target page at the top, with clickable Child, Parent, and Jump pills (`Tab` cycles forward, `Shift+Tab` backward): type its title and `Enter`. It's yours, and `Ctrl+Z` takes it back.

### Step: Write
Where: The side panel, once `Ctrl+E` starts
Target: hub
Do: write

On a page you made, or another page in the sample, `Ctrl+E` writes its text in the side panel, over the guide. `Esc` saves and ends writing, and the guide is back. Library, the root, is written in your own editor, not here.

### Step: Try an agent's work
Where: The review list, over the map, once `Ctrl+R` opens it; the review count on the top bar says what waits
Target: review-list
Do: review

An agent made sample pages (such as Link graphs can become overgrown without regular pruning in Digital gardens, or Shannon warned that information theory had become a bandwagon in Cybernetics), and their labels wait for you. `Ctrl+R` lists them, riskiest first: `Enter` confirms a label, `Delete` takes it away, `Esc` closes the list. A page an agent made has a violet edge on its card and says it's an agent's until you keep it.

### Step: Find help where you are
Where: Anywhere
Target: hub

That's the walk. `F1` opens this guide at the chapter for what you're doing, and `F1` again closes it; `Shift+F1` lists the chapters. The Labels and The map key chapters go further.

## The debrief
Id: debrief

### Rules

**Deciding at a page stop**

- `K` **You agree with the label.** Keep: you accept the page and its labels, its links' too. Already DISPUTED by the agent, and you agree? K, not D.
- `D` **The label says more than the evidence.** Doubt: it becomes DISPUTED, yours. For example DOCUMENTED on one study not yet replicated, a source read only as a summary, or Wikipedia alone. Dimmed on questions, hunches and positions: they take no label.
- `Q` **You want more evidence before you decide.** Question: its next follow-up becomes an open question under the page. The claim may be right, but the run didn't dig far enough. Dimmed when the stop has no follow-up. Its **Refused** lines (links the run didn't make, for want of a source) aren't follow-ups: Q leaves them.

**No key for "stronger" or FALSE.** `Ctrl+L` opens the label picker (`1`–`4`, `↑` `↓` and `Enter`, or click; `Esc` closes without writing) to set DOCUMENTED, DISPUTED, FALSE, or no label on the page you're reading. After D or Q, the page's links still wait in the review list, `Ctrl+R`.

**The labels**

- DOCUMENTED: a primary record or solid reporting. Science: a peer-reviewed primary paper, or a systematic review or meta-analysis for a general finding.
- DISPUTED: sources disagree or the evidence is thin, with *likely*, *roughly even* or *unlikely* and why.
- FALSE: a record disproves it, or it isn't in the source it's pinned to. "Nothing found" is DISPUTED, *unlikely*.

**Checking opposing notes in a finished run.** From a terminal, delve runs run-id --debrief --counterevidence lists saved opposing notes from that finished run's own copies, with each question's cruxes, settles lines, recorded source read levels, and access gaps or missing copies. Check the gaps before relying on the counts. The question must be the parent and the evidence its child. Delve flags missing targets, unreadable links and sides outside the counts. Check the direction and the spelling of parents and children. It reads only saved notes (never original sources or live edits), a fruitless search stays open, and an against stance alone never establishes truth, strength, or a changed conclusion.

**Seeing how a run changed its claims.** delve runs run-id --debrief --claim-changes puts each claim's first saved copy in that run beside its last: both titles, when and where, each copy's sources, and the changed words quoted from both with a little unchanged text around them. New pages, pages someone else edited during the run, unavailable copies and unchanged bodies are listed by id, not compared. It shows the edit only; deciding whether the two versions disagree, and which is right, stays yours.

### Words

**Words Delve uses.** A **page** is one idea or source. A **claim** is a page that can be true or false, so it carries a **label**. An **agent** is Claude doing research; one go is a **run**. The **debrief** walks a run's pages one **stop** at a time.

### Step: Open the debrief
Where: What's running, right side, under the page
Target: done-row

When a run ends, its card in What's running says Done. Click it, or press `Ctrl+Shift+A` for the newest run. Older runs: `Ctrl+H`, then click one (or `↑` `↓` and `Enter`). The debrief takes the whole window. On the left are the run's stops, on the right the one you're reading. **Map** shows the run's pages as branches, **Page** lists them in review order: `V` switches, and the stop stays. Open it again and it goes to the first page still waiting.

### Step: Read the answer
Where: The reading frame, first stop: ANSWER
Target: card-groups

The first stop is what the run found, in the agent's words. Click **Start review** or press `→` to go to the first stop to review. If there are no stops to review, **Finish** shows your progress. `S`, or Summary in the header, comes back to the answer from any stop.

### Step: Know the groups
Where: The row of groups over the stop's title
Target: card-groups

**Strong:** DOCUMENTED, a primary source read (in full or in excerpts), nothing weak. **Weak:** DISPUTED or FALSE, no label, a hunch, one source or none, every source thin (abstract, summary, refused, wanted), no primary read, or an agent's label with nothing read in full. **Follow up:** the run made it an open question, or a follow-up names it. Each group says how many are left.

### Step: Read why Delve graded it
Where: The reading frame, under the stop's title
Target: pane-grading

Under the title is the label: what the agent proposes, or yours. Beside the coloured mark is Delve's own grade, which is separate: why it graded the page so, how the sources were read, and each link label that Keep would confirm or has to leave.

### Step: Read the page
Where: The reading frame, under the grading
Target: card-body

The page's own text comes next, the same in Map and Page, then its sources, each with how it was read. After them are the agent's note, its follow-ups and any links it refused, then how the page connects and the way from the run's centre. If the page changed on disk, its text comes first, over the grading, until you've read it again. The wheel, `↑` `↓` or `Space` scrolls it. Drag, double-click (word) or triple-click (paragraph) to select prose and press `Ctrl+C` to copy it; click any http:// or https:// Markdown link to open it in your browser.

### Step: Decide: K, D or Q
Where: The bar under the reading frame
Target: decision-bar

`K` when you agree with the label. `D` when it says more than the evidence. `Q` when you want more evidence first. Rules has examples: `W` switches to them. The bar asks the question and says exactly what each choice would do here. Click a button or press its key. A dim one says why it can't act. In a short window the bar has Keep's line alone, and the stop's words end with the other two. If the page changed on disk, the first press takes you back to the top to read it again. If the title changed, scroll through it until the start of the page text shows. Press again to decide.

After `K`, `D` or `Q`, Delve shows what you just did and moves to the next page waiting for a decision. It circles back to any you skipped. When every page has a decision, you see Review progress. If a decision fails or only part of it takes effect, you stay on the page to see why. `Ctrl+Z` undoes a decision and takes you back to its page in this run.

### Step: Move on
Where: The bar under the reading frame
Target: decision-bar

`→` next stop, `←` back (the bar has Back, Next and Undo too), or click any stop on the left. `L` goes to that list (a narrow window opens it over the stop): `↑` `↓` choose, `Enter` goes, `Esc` leaves it. `Tab` and `⇧Tab` go round every button and link, with a ring on the one `Enter` would press. Back and Next skip pages already done when you opened the review. If there's nowhere to go, the button dims. Click it or press its arrow to see why. `Ctrl+Z` undoes your last K, D, Q or ⇧K. A group says DONE once each page in it is dealt with. Going to a run page visits its stop. In `Ctrl+R`, browse with `↑` and `↓`, then press `Tab` or click to visit. Any other page is a **preview**: the stop you left is marked paused, and K, D, Q and ⇧K wait until `Esc` or Return to review brings it back. They and `Ctrl+L` wait too while the list or this guide is over the stop: `Esc` puts it away.

### Step: Keep the strong ones together
Where: The keys on the bar along the bottom
Target: card-keys

`⇧K` keeps every Strong page still waiting, then takes you to the first page left. Weak ones and ones you doubted stay for you.

### Step: What's left to you
Where: The end of the group row
Target: card-groups

FIXES and LEFT OPEN, at the end of the group row when a run has them, are yours by hand: they don't count toward done. Labels still waiting are in the review list, `Ctrl+R`.

### Step: Finish the review
Where: The bar under the reading frame
Target: decision-bar

`→` at the last stop (the button says Finish) shows your progress: the stops you visited, the pages you decided, the pages and labels still waiting, and what's yours by hand. Visiting a page doesn't decide it. To read a correction, click its linked title or choose its numbered stop in the list. If its page is gone, use the list. From the progress screen, `→` (Next waiting) opens the first page still waiting. Close for now keeps the run on What's running. Its `Esc` hint appears when that key closes the review. In a preview, `Esc` returns to progress first. `C` (Dismiss) takes the run off it, once you have visited every stop: the run stays in the run log, `Ctrl+H`, and labels you didn't confirm still wait in `Ctrl+R`.

## Labels
Id: labels

### Rules

**A claim carries one label**

- DOCUMENTED: a primary record or solid reporting. "DOCUMENTED that X said Y" means the record exists; DOCUMENTED on the fact itself needs a primary source with no stake in it, or two independent sources that agree.
- DISPUTED: sources disagree or the evidence is thin. It always gets a likelihood word, *likely*, *roughly even* or *unlikely*, with a clause on why.
- FALSE: a record disproves it, or it isn't in the source it's pinned to. "No evidence found" isn't FALSE: it's DISPUTED, *unlikely*, and the page says what was searched.

**How a source was read decides how far it goes**

- Read in full, or in excerpts, from a primary source: it can carry DOCUMENTED.
- Read only as a summary or an abstract, or the site refused: it can't. Until the source is read, the claim is DISPUTED, *likely*: read via summary.
- Not read yet, but worth getting (a book to borrow, an archive file to ask for): tag it wanted. The toread command lists every wanted, refused and summary source, DOCUMENTED pages first. Once you've read one, the source command with its number and --read re-tags it; the label stays until you change it.
- Wikipedia and other encyclopedias are never enough for DOCUMENTED: they point to the primary to cite.
- Science: a single study not yet replicated, a preprint, or a press release is DISPUTED.

**Whose label it is**

- An agent's label waits for you. It shows as the agent's (violet, "agent says") until you confirm it in the review list, `Ctrl+R`, or keep its page in a debrief, `K`.
- Questions, hunches and positions take no label: a position's for and against pages carry the labels.

### Words

**Words Delve uses.** A **label** says how sure a claim is. A **source** is what the claim rests on, listed under the page's Sources. An **agent** is Claude doing research, and its labels are proposals until you confirm them.

### Step: Find the label line
Where: The reading panel, top right
Target: reading

A claim's notes start with its label line: the label, its likelihood word if DISPUTED, and why. The sources follow, each with how it was read.

### Step: See the label on the map
Where: The page in the middle of the map
Target: hub

The hub says the label in words under the title. Each link's trace is drawn by its label, and each card names its link's label as the link's ("link · disputed"), not the page's own. In the Default look: solid with a dot per source for DOCUMENTED, dashed + diamond for DISPUTED, broken in the middle for FALSE, dotted for no label, and a violet dashed trace with a ring for an agent's label not yet confirmed. In Silicon rig: vias for DOCUMENTED, a resistor for DISPUTED, a blown fuse for FALSE. The key (The map key chapter) shows each look's build with its words.

### Step: Set a label
Where: The page in the middle of the map
Target: hub

`Ctrl+L` opens the label picker on the centre page (its own label) or on a selected card (its link's label) without writing anything until you pick: choose DOCUMENTED, DISPUTED, FALSE, or no label with `↑` `↓` and `Enter`, `1`–`4`, or a click (`Esc` or `Ctrl+L` closes without writing). A label you set is yours, and `Ctrl+Z` puts it back. On an influence link known by exposure or inference, DOCUMENTED is dimmed and marked unavailable: that link can't carry it.

With a link selected, This link (in the side panel) shows its label and stance as switches. A tie or a person's link takes no stance, so in the stance switches' place it shows one line, from the page you're on (a size smaller if that fits it, else cut at a word): "this served it · 1917–1919 · as director" on the person's page, "served this · …" on the group's, "this authored it" or "authored this", "funds this · 1973–". A contact jump between two people gets the same line: "taught this · 1904–1909" on the student's page, "this taught them · …" on the teacher's, "worked with this" or "related to this" from either end. A crux link takes no label and no stance, so from either end (the crux selected under its question, or the question above its crux) This link shows no switches, only "Crux: it splits the question, so no label or stance."; the label and stance keys say the same and change nothing. An agent's crux says how to accept it: Ctrl+Enter on the crux.

A crux (a question linked under the question it splits, with the link word crux) takes no stance and no label: its card on the map says "crux", and a stance or label set on its link is refused. Evidence under a crux keeps its own for or against link to the question above.

### Step: Confirm an agent's labels
Where: The page in the middle of the map; Ctrl+R opens the list over it
Target: hub

`Ctrl+R` lists every label an agent set. `Enter` confirms one (not DOCUMENTED on an exposure or inference link: change that label instead), `Delete` takes the label away, `Tab` goes to its page. In a debrief, `K` keeps a page and its labels at once.

It also lists every page an agent made that you haven't kept, the same pages your phone lists. Once a page's own labels are done, it gets a row of its own, marked Keep on the right. `Enter` keeps the page, `Delete` puts it back (an agent's new page goes to the archive), `Tab` goes to it. `Ctrl+Z` undoes either.

You confirm a label when it's used, so the list puts the riskiest first: FALSE, weak read (DOCUMENTED with no source read), DISPUTED, the rest (pages waiting to be kept sit here), and merges last. Each group has a heading with its count. Start at the top and stop when you like.

`↑` `↓` move the map with you: the chosen row's page comes to the centre (a link's other end selected) while the list stays open, so you read the page before you decide. `Esc` leaves the map there; one `Backspace` goes back to where you opened the list.

`G` groups the list by run instead: one heading per run, newest first, with what it was asked, and the rows no run made last. Runs older than two weeks fold under one older runs heading; `↓` to it and `Space` opens or folds it. On any row of a run, `⇧Enter` keeps the run's whole set, as Keep all on its card does, and `⇧Delete` puts it all back, as Put back all does: the first press says what it will put back, the second does it. `Ctrl+Z` undoes either at once. `G` again goes back to the riskiest first; the list always opens that way.

Links from other apps can also open this list focused on just the pages they name, without changing anything on their own; `Esc` closes it and `Ctrl+R` opens the full library list again.

## Lineage
Id: lineage

### Rules

**What it shows**

- `L` on the map swaps the map for the centre's lineage: every line of influence links back to the roots, oldest on the left, the page on the right. A page with two influence parents has two strands.
- Only influence links are drawn. A jump (like the 1948 statement on the bomb page) stays a jump.
- An influence link that runs backward in time (the influence starts after the page it influenced) isn't drawn: the top bar counts it, and the library scan lists it as a problem.
- A root has no earlier influence link in the library: its cell says the line stops there, and why: the root page's own stops line, in the hub's words ("at Le Bon..."), or "no earlier influence link in the library" where it has none. A long reason ends in "…" in its cell; ← → to choose the root says it whole in Just changed. The top bar (on a root), Just changed and the small window's list say it too.
- A page already drawn above shows again with a dashed edge, dimmed, and its strand stops there: its own lines are drawn above. A cycle never repeats.
- On a hub (one of the "where the ideas came from" pages) the view shows the whole cluster, one heading per action. "No shared root" means none of its roots is a root in another hub's cluster.
- Under 800 px wide the view is a list: each page oldest first, with its lines in words.
- The same lines can also be drawn on the timeline: `L` there turns them on as a layer over the rows (the Timeline chapter, "The lineage layer").

**Reading a line's words**

- Between two pages, the line's words: how it's known (own-words, exposure, inference, or how known unsaid), each carrier (via book, via money …, or carrier unsaid), pushed or pulled (or push/pull unsaid), then the label: DOCUMENTED, DISPUTED, FALSE, or none.
- An agent's label has a violet edge and "agent says" before it, until it's confirmed.
- The wire says it again: DISPUTED is a zig-zag, a pushed line has an arrow head, a pulled one a ring. The words are always there; colour never says it alone.
- The top bar counts the pushed, pulled and unsaid steps; the panel's screen counts each how-known word and each carrier.
- A click on a line's words reads it whole on the panel's screen; the counts take what room is left.

**The keys**

- `L`, `Backspace` or `Esc`: back to the map, on the same centre.
- `←` `→`: the next or previous page. `Enter`, or a click on a page: it becomes the centre, back on the map.
- `↑` `↓`, Page Up and Page Down, and the wheel scroll it; Home and End go to the top and the bottom. Shift with the wheel scrolls sideways, where the strands are wider than the window.
- The top bar shows only the lineage's words and counts; the lens, Find, the review count and the line switch come back with the map.

### Step: Open the lineage
Where: The page in the middle of the map, then `L`
Target: hub

Press `L` with the page you want in the middle. Where it has no influence link, the lineage key on the View bank is dim and says "No influence links here".

### Step: Walk back and come home
Where: The lineage view, in the map's place
Target: hub

`←` `→` choose a page along the strands; `Enter` makes it the centre and goes back to the map. `L` again goes back without moving.

## Timeline
Id: timeline

### Rules

**What it shows**

- `T` on the map, or the timeline key on the View bank (right of OPEN), swaps the map for the centre's timeline: the centre is the question, its children are the rows, one row each. A page with no children opens its parent's timeline (the parent you came in through), with the page selected. Cruxes don't count here: a question whose only children are cruxes is treated as a page with no children, and a crux never opens its question's timeline (it has no row there), so it opens its other parent's, if it has one.
- The swap plays once, a quarter of a second: each page on both views slides from its card on the map to its row (the question to its heading), and the rest fades in. Going back it plays the other way. With motion off it's a cut. Keys never wait for it: a key during the swap acts on the view it's going to, and `T` again mid-swap swaps back from where the pages are.
- The title is on the left (cut with "…"; the side pane has it whole), the date on an axis on the right. Rows for the question sit above the line, rows with no stance on it (the shaded band under the heavy rule), rows against it below. Inside each group, oldest first.
- A crux under the question (a question linked under it with the link word crux) has no row and isn't counted, not even as no stance: it splits the question, it isn't evidence.
- Pages Delve can't place come last, under "No date", each saying why: "no when: on the page", or the page's date as written and "Delve can't read it". None is dropped; the counts say how many.
- The axis is cut where a long stretch holds none of the question's pages (longer than a tenth of the whole and at least 40 years). The cut is a double zigzag and says how much it cuts: "579 years cut · none of its pages". Inside a stretch, equal years take equal widths.
- Where T would have no rows (no children and no parent, or a crux whose only parent is its question), it stays on the map and says "No pages to put on a timeline here"; the timeline key on the View bank is dim there and says the same.
- The View bank holds timeline (T), lineage (L), sides (B, in a big window) and like this (N). On a narrow bar, optional extras (files, like this, pdf, sides) drop first, then the Page bank's tail, then the AI bank's tail, then OPEN's tail down to `F1` guide, then lineage, then timeline; every key still works. At 1440 wide (900 or 700 tall) both caps show.

**Reading a row**

- A span is a bar, a single year or month a diamond. "c." is a soft, outlined end (a faint band round a diamond). An open span ("2002–") runs to now and trails off in three fading dashes.
- Beside the mark: the date as the page wrote it, its kind, its label in words (DOCUMENTED, 2 sources; DISPUTED; "takes no label" on positions and questions; "agent says …" for an agent's label not yet confirmed), and "agent's" on a page an agent made, with a violet edge on its mark. Colour never says it alone.
- Before the title, the link's build as the map draws it: rings for documented sources, a zigzag for disputed, dashed for no label, hollow violet for an agent's label.
- The side pane shows the selected page: its title whole, its date as written, how Delve read it ("200 (c.) to 500, a span", "from 2010 (c.), still going"), its link, and its notes as far as they fit. On the question, its counts and years.

**The keys**

- `←` `→` (and `↑` `↓`): the next or previous row, in the order drawn. `←` from the first row selects the question.
- `Enter`, or a click on a row: that page becomes the centre, back on the map; the swap slides it to the centre's place. A click on the question's title selects it.
- `Esc` selects the question; `Esc` on the question, `T` or `Backspace` goes back to the map on the same centre.
- Rows past the room scroll. Page Up and Page Down move the selection a screenful and the rows follow; the wheel scrolls the rows and carries the selection with them. Either way the selected row stays in view, and the view says which rows show ("Rows 1–13 of 24 · ↓ for more").
- `-` and `=` are dimmed: no levels on the timeline. `L` turns the lineage layer on and off (below).
- What's running stays beside the view. Its title, Stop, Keep all and Put back work in place; a card, the Done row or Review goes back to the map first, so what it opens shows there.
- Every other key waits for the map, as in the lineage view. The top bar shows only the word "Timeline", the question and its counts.

**Meanwhile**

- Under the rows, a strip: "Meanwhile" and how many other pages start in the question's years (from its first start to its last end, or now for an open end), linked to it or not. A page with no when: has no years, so it isn't there; pages whose when: Delve can't read are counted on the strip as left out.
- One lane per subject, most pages first, with a count in each stretch of the axis and one in each cut (dashed: a cut holds none of the question's pages, but other pages can start in it); the rest of the subjects share a lane ("13 other subjects"). A page's subject is the first one its subjects: line writes, else its parents' (up the parents), else "no subject".
- Then "Top by links": the pages with the most parents, children and jumps (both sides, each pair once), with their date, links and subject at their start on the axis. **It never ranks by visits**: Delve keeps none.
- The strip always shows, closed: the top 4 subjects and 3 pages at a big window, 2 and 1 at 1440. The rows end higher to make room, so a long question scrolls. In a small window it's one line.
- `↓` (or `→`) from the last row opens it, half the view's height, on its first top page; a click on it opens it too. `←` `→` `↑` `↓` walk its top pages; `←` or `↑` from the first goes back to the last row and closes it. `Esc` selects the question and closes it. `Enter`, or a click on a top page, makes that page the centre, back on the map. The side pane shows the selected page, how its date was read, its subject and its links.
- The wheel over the strip leaves the rows alone.
- Not planned: listing a count chip's pages, or opening one subject's lane.

**The lineage layer**

- `L` on the timeline draws the lineage's influence links over the rows: every influence link of every page with a row (the question's too), each once. On a hub ("where the ideas came from") that's its whole cluster. Only influence links: a jump stays a jump. A link whose page at either end has no date isn't drawn; Just changed and the side pane's Lineage line say how many ("1 not drawn: no date").
- A line runs from the earlier page's mark to the later page's, in straight runs and elbows, never through the titles. It says its meaning in its drawing: how it's known by its weight (own-words thickest, then exposure, then inference; unsaid is thin and dashed), DISPUTED a zig-zag (plain is DOCUMENTED), an agent's label hollow violet, a pushed line a filled triangle at its start, a pulled one a ring, neither nothing. A root's mark has a stop sign: its line stops there (the side pane says why on its row). The key above the rows says all of it.
- A page the lines reach with no row of its own gets one under **Lineage**, after No date, oldest first, drawn like any row. The axis is worked out with those rows in it (an old root can add a cut), and without them when the layer is off.
- It opens off, every time. On is one short fade (a cut with motion off); off is a cut. Just changed says how many links and Lineage rows it drew.
- Where no row has an influence link, `L` is dim and says "No influence links on this timeline".
- Each line ends in a plate at the later page's row, left of its mark, saying its four words: the earlier page's date and name, then how it's known, its carriers ("via book"), pushed or pulled, and its label (an agent's starts "agent says", on violet). A missing word says so: "carrier unsaid", "push/pull unsaid". Several lines into one page stack one plate each, oldest parent first, and the row grows to hold them. A root's row has a dashed stop plate: "The line stops here", then why: the root page's own stops line, or "no earlier influence link in the library" where it has none. A long reason ends in "…" on the plate; select the row and the side pane says it whole.
- Where any row and its plates are taller than the room (a short window: Bernays at 1440×700), all the plates go at that size, and a selected row's words are in the side pane. Where the pane can't hold all of a row's lines it ends "+2 more lines · select the page at the other end": each line is also listed on the page at its other end.
- With the layer on, a selected row's lines (in and out) are lit, with a glow, and the rest dim; its plates are edged in the focus colour. The side pane lists them, lines in and lines out, each with the page at its other end and its four words. Lighting is a cut.
- The top bar says the drawn lines' counts, as the lineage view does: "Pushed 3 · Pulled 6 · Unsaid 8". When the layer turns on, Just changed says the how-known and carrier tally ("How known: own-words 9 · exposure 5 · inference 0. Carried: book 2 · meeting 4 …").
- In a small window (under 800 px wide) the lines are a list, as the lineage view's: every page the lines reach, oldest first, each with its lines in and their words, and where a line stops. It sits under the rows where both fit, else in their place. It follows the selection, the wheel scrolls it, and a click on a page makes it the centre.

### Step: Open the timeline
Where: The question in the middle of the map, then `T`
Target: hub

Press `T` (or click timeline on the View bank) with the question in the middle. On a page with no children it opens the timeline of the question above it, with that page selected.

### Step: Walk the rows and come home
Where: The timeline, in the map's place
Target: hub

`←` `→` walk the rows; the side pane shows each one. `Enter` makes the row's page the centre on the map. `T` again goes back without moving.

### Step: Look at what else was going on
Where: Meanwhile, the strip under the rows
Target: hub

From the last row, `↓` opens Meanwhile on its top page by links (or click the strip). `←` `→` walk its top pages, `Enter` makes one the centre, and `↑` from the first goes back to the rows.

### Step: Draw the lineage on the timeline
Where: The timeline, in the map's place
Target: hub

Press `L` (or click lineage on the View bank). The lines and their key appear over the rows, each line's words on a plate at its later page, and pages with no row of their own come in under Lineage. `→` walks to them like any row; the selected row's lines light up and the side pane lists them, in and out. `Enter` makes one the centre. `L` again takes the lines away.

## Sides
Id: sides

### Rules

**What it shows**

- `B` on a question, or sides (B) on the View bank, puts the question's sides in the map's place: For on the left, its cruxes down the middle, Against on the right, each page on the crux it bears on. Open and close are cuts: nothing slides.
- It opens on a page with sides or cruxes: a question with a for or against child, or a crux under it. Elsewhere `B` stays on the map and says "B works on a question with sides or cruxes."; the sides key on the View bank is dim there and says the same.
- It opens at every window size, in one of three layouts, chosen again whenever the window changes size; a resize keeps the view, the chosen row and card. A big window (about 1,600 px wide beside the side pane) has the full layout below. A middle one (1440 beside the side pane, or about 820 px and up without it) keeps the columns, narrower: each card is one line (its title, "read N of M" and the link's build, no link word), stacked down its side; the crux boxes drop "Would settle it:" (the side pane says it) and the plate drops its page labels row. A small window (560) shows a list: the plate's pages, links labelled and weak reads (no tallies, no Check), then a box per crux with its number, title and count line ("for 3 · against 1", or "for 2 · against: no page linked yet"), and "No stance 1" as one line. Only a view too short for one crux row says "Sides needs a taller window: not even one crux row fits."; Delve's smallest window has room.
- Under the list's rows, and under the middle layout's where there's no side pane, a strip says what's chosen: "Crux 1 · for 3 · against 1 · its title", or the page `←` `→` chose, "For · its title · read 1 of 3", and "More below" at its right when rows are hidden.
- The head line: the question, then its counts in capitals: 6 for, 2 against, 1 no stance, 3 cruxes, with "an agent's" in the agent's colour where an agent proposed every crux.
- The same-standard plate counts each side the same way: pages, the pages' own labels, links labelled, sources read and weak reads, For's numbers left of the names and Against's right, the tallies growing out from the middle. Its Check line says where the two sides aren't held to the same standard yet, or that both pass. The cards show each link's label; the plate counts the pages'.
- Each crux row: its number in a box, "3 for · 1 against · crux · agent's", its title, and "Would settle it:" with its settles line. An agent's crux has a dashed edge until it's accepted on the map.
- A card shows the page's kind and "read N of M", its title, and its link word and label, with the link's build as the map draws it (rings for documented, a zigzag for disputed, dashed for no label). Cards sit nearest the crux first and wire to it.
- A page on two cruxes is drawn in full on its first and dotted on the others, saying "also on crux 1". A crux with nothing on one side draws a dashed card there: "No page on this side yet. ? ask for this side".
- A page under a crux with no for or against link to the question is on no side: it shows in the crux's column, under its box, as a one-line dotted card, "no side · its title", at the big and middle sizes. In the list, the crux's count line ends "· 1 no side". The side pane lists it with "no side · set one on the map".
- A question with sides and no crux opens with the sides alone round "No cruxes yet: ? asks for them". With cruxes, pages on none get a row of their own, "On no crux"; when every page is on a crux, "On no crux: none" sits beside the No stance strip.
- The No stance strip at the bottom: "No stance 1 · on no side, no crux" and its cards.
- The side pane shows the chosen crux: "The crux" (and "agent's"), its title, For and Against ("3 pages · 3 of 6 read"), Made by and Waiting for an agent's crux, "Would settle it:", then each page on it with its link word and label. On the On no crux and No stance rows, the same for that row. What's running stays under it.

**The keys**

- `↑` `↓` choose a crux row; On no crux and No stance are rows too, last. `←` `→` choose a card in the row: For's from the crux outward, then Against's, then the pages on no side; `←` from the first comes back to the crux. A click on a card or a crux chooses it.
- `Enter` goes back to the map centred on the chosen card's page, or on the crux when no card is chosen.
- `?` goes back to the map centred on the chosen crux (on the question from On no crux or No stance) with the `?` box open, to ask for a crux or a side.
- `B`, `Esc`, `Backspace` and the mouse's back button go back to the map on the same centre.
- `T` swaps to the timeline on the same question; where the timeline has no rows to show, it says why and the sides stay. `L`, `-` and `=` say why not. Ctrl and Alt keys do nothing here: accept and put back an agent's crux on the map, where Ctrl+Enter and Ctrl+Backspace work.
- The wheel scrolls the rows when they don't fit; the chosen row scrolls into view. "More below" (or "More above") then sits in its own room under the rows, never over a card or a crux.
- What's running stays beside the view: its title, Stop, Keep all and Put back work in place; the rest go back to the map first. The keys that work anywhere work here too; every other key waits for the map. The top bar shows only "Sides", the question and its counts.
- On the map's bar the View bank holds timeline (T), lineage (L), sides (B) and like this (N) at every size; on a narrow bar the like this key drops first, then the sides key, and `B` still works.
- The keys are the same at every size: in the list, `←` `→` choose the chosen crux's pages in the same order and the strip names each.

### Step: Open the sides
Where: A question in the middle of the map, then `B`
Target: hub

Press `B` (or click sides on the View bank). The plate says how each side is counted; the rows under it put each page on the crux it bears on.

### Step: Walk the cruxes and come home
Where: The sides, in the map's place
Target: hub

`↑` `↓` choose a crux and the side pane shows it; `←` `→` choose a card. `Enter` makes it the centre on the map, and `?` asks there. `B` goes back without moving.

## Like this
Id: like-this

### Rules

**What it shows**

- Like this lists the 10 pages closest in meaning to the page in the middle, in the side pane between its text and This link. Pages close in meaning may share no words at all.
- It reads the meaning index that the delve index command builds, and nothing else: the window never builds or updates it. With no index the section shows only when `N` opens it, and says "No meaning index for this library yet: run delve index". A page added since says "This page isn't in the meaning index yet: run delve index". When pages changed since the index was built, the list shows as it was: shut, its head says "12 changed"; open, a line says "12 pages changed since it was built".
- Each row: its title and where it sits on the map from here: parent, below, jump, beside, 2 steps (two links away), or "far", in the Like this colour. The far ones are the finds: alike in meaning, nowhere near on the map. While the list has the keys, each row also shows its score (how alike in meaning, two decimals) before the title.
- It never lists the page itself, the library's root, a list page or a page merging into this one.
- Shut, the section sits under the page's text and shows at most 5 rows ("↓ 5 more · N lists them"). Like this always leaves the text room to read: about seven lines (220 pixels), or 30% of its place if that's more. When a busy What's running leaves less, Like this shrinks to its head line ("10 pages · N"), or goes, and `N` still opens it. (A very busy What's running in a short window can still leave the text less than that on its own.) While the list has the keys it takes the text's whole place, so all 10 rows show in a big window; the text comes back with `N` or `Esc`. Rows that don't fit end in "↓ 4 more · ↑↓ scrolls". The chat, the settings, the health pane, a debrief and the guide take the section with the text, and writing (`Ctrl+E`) closes the list and has the text's whole place. In a small window (no side pane) `N` opens the list in the text's place, under the map.

**The keys**

- `N` (or like this on the View bank) moves the keys into the list; `N` again or `Esc` gives them back to the map. In a box, the chat or writing, `N` is typed as usual; over the timeline, lineage or the sides it does nothing.
- `↑` `↓` choose a row. A row with a card on the map selects that card, and This link shows its link. Any other row makes This link name it (its title on one line), then give its score and where it is: "Like this 0.64 · not linked · far on the map (over 2 steps)".
- `Enter` goes to the chosen page; `Backspace` comes back.
- `Ctrl+N` opens the add box with the chosen page filled in as a link (a jump; `Tab` changes it). Nothing is written until you press `Enter` there.
- A click on a row chooses it. Every other key works the map as usual.
- The View bank holds like this (N); on a narrow bar it drops first, and `N` still works.

### Step: Open like this
Where: The side pane, under the page's text, then `N`
Target: reading

Press `N`. The first row is chosen; the far ones (they say far, in the Like this colour) are pages alike in meaning that the map doesn't link here.

### Step: Choose, go or link
Where: Like this, with the keys
Target: reading

`↑` `↓` choose; This link says where the page is. `Enter` goes there, `Ctrl+N` links it from the add box, `N` or `Esc` gives the keys back.

## Health
Id: health

### Rules

**What it shows**

- `Ctrl+G` opens the library's health in the notes' place: counts as tiles (pages, hot buses, likely duplicates, strays, the claims, hunches and positions without a question or a work above them, and the hunches list), then the biggest buses, the likely duplicates, the orphans and the pages per topic. In a small window it floats over the map.
- The hunches list (`H`) holds ideas with no source yet. First the library's hunch pages, each with its state (not hunted, or no settles line) and what would settle it. Then the ideas research runs refused for want of a source, in three sections: could be true (a source exists but wasn't read), no record found, and ruled out. Each refused idea says why it was refused, the page it's about (or the run's own page) and the day of the run.
- The hunches tile counts the ones worth hunting: the hunch pages and the refused ideas that could be true.
- The no record and ruled out sections open folded each time the health pane opens. Folds aren't kept in the settings.
- A refused idea enters the library only through `H`, as a hunch page. Drops and sort fixes stay on this machine, in the hunches file beside the settings, and are never synced.
- A hunch page's text starts with a Settle it plate: what would settle it (its settles line, or that nothing says yet), and where it came from (an agent's run and its model, or you). It shows wherever the page's text does, and only on a hunch.

**The keys**

- `H` opens the hunches list; `Backspace` goes back to the health page on the row you left, and `H` again comes back on the row you had.
- `↑` `↓` choose a row, and the map goes to its page. A refused idea whose run named no page leaves the map where it is and says so.
- `Enter` goes to the chosen page and closes the pane. On an idea with no page it says why and the pane stays.
- `Space` on a section's title folds or opens it. `Esc` closes the pane.
- `H` on a refused idea makes it a hunch page, yours, under the page it was about (or the run's own page): titled with the idea, its settles line from the refusal (or its reason), its text saying where it came from. The idea leaves the list, and the new page is chosen with the map on it. It refuses, writing nothing, when the run named no page, the page isn't in the library, or that hunch page is already there. `H` on a hunch page says it is one already.
- `Del` on a refused idea drops it from the list at once. `Del` on a hunch page asks first; a second `Del` archives it, and any other key calls it off.
- `1`, `2` and `3` sort a refused idea as could be true, no record found or ruled out; it moves to that section, sorted by you, and the next row is chosen.
- `Ctrl+I` on a hunch page opens its properties with the settles box ready for dictation; `Enter` saves it. When the properties close (`Esc`, `Ctrl+I` or the ×), the hunches list comes back on that row. It stays closed if the map went to another page, or another pane or writing took the notes' place, meanwhile. In page mode the properties stay beside the text; giving the keys back (`Esc`, `Ctrl+I` or a click on the text) brings the hunches list back on that row, and a click on a link leaves it closed. On a refused idea `Ctrl+I` says to make it a hunch page with `H` first.
- `Ctrl+Z` undoes each of them in one step, a drop or a sort fix too.

### Step: Open the hunches
Where: The health pane (`Ctrl+G`), then `H`
Target: reading

Press `H`. The first hunch page is chosen and the map is on it; `↑` `↓` walk the hunch pages and the refused ideas, `Space` opens a folded section, `Backspace` goes back.

### Step: Make a refused idea a hunch
Where: The hunches list (`Ctrl+G`, then `H`)
Target: reading

Choose a refused idea with `↑` `↓` and press `H`: it becomes a hunch page under its page, and the map goes there. `Del` drops an idea instead, and `1` `2` `3` move it to another section. `Ctrl+Z` puts it back.

### Step: Say what would settle a hunch
Where: The hunches list (`Ctrl+G`, then `H`)
Target: reading

Choose a hunch page, at the top of the list, and press `Ctrl+I`. Say what would settle it into the settles box and press `Enter`, then `Esc`: the list is back on that row, and the page's text starts with the Settle it plate.

## The map key
Id: map-key

### Rules

**What the key shows**

- The key sits top left on the die when it hides nothing. While this chapter is open it shows anyway.
- A link's label is drawn on its trace, between the card and the page in the middle; the same page can carry a different label on each of its links.
- The traces in the Default look, as its key words them:
  - DOCUMENTED · dot = source: a solid trace with a dot for each source it rests on.
  - DISPUTED · dashed + diamond: a dashed trace with a small diamond at its middle.
  - FALSE · broken: a trace cut in the middle, with a cross in the gap.
  - no label · dotted: a thin dotted trace, a link with no label yet.
  - agent's label · unconfirmed: a violet dashed trace with a ring at its middle, a label an agent set that waits for you.
- The traces in Silicon rig, as its key words them:
  - DOCUMENTED · vias = sources: solid metal with a via for each source (up to 4).
  - DISPUTED · resistive: a serpentine resistor.
  - FALSE · fuse blown: a blown fuse.
  - no label yet · not routed: a thin dashed line, not routed as metal.
  - agent says · proposed: a hollow violet route, an agent's label that waits for you.
- The parts, by kind: a claim, an open or answered question, a hunch, a position, a work, a thing or event, a group, a person, a note or long note, a topic. In the Default look (Deep Obsidian), each kind has its own universal port-badge icon in the key (a neutral cube node for things, a dedicated group icon of two people, and one head and shoulders for a person), and non-claim cards omit "no label" (showing direct child counts where useful while unlabelled claims keep it). In Silicon rig, each kind has its own chip package (a group shares the thing and event diamond-node package, its card naming its kind; a person's is a block with a head and shoulders cut out).
- Meaning is never colour alone: each trace and part has its word beside it in the key.

### Step: Find the key
Where: Top left on the map
Target: map-key

The key lists each trace's build and each kind's icon (universal port badges in Default look, chip packages in Silicon rig), with their words. In the Default look a DISPUTED link reads "disputed · dashed + diamond" there. Esc closes the guide; the key then shows only where it hides nothing.

### Step: Read a link
Where: The page in the middle of the map
Target: hub

Each card around the page is joined by a trace. Its build is its link's label (see the key), and the card names it too; point at a card and its way back to the page lights up.

## The page window
Id: page-window

### Rules

**Opening and closing it**

- `Ctrl+Shift+P` opens the page window: the whole side panel (the page's heading, its notes, This link and What's running) moves into a window of its own, and the map takes the main window's full width.
- `Ctrl+Shift+P` again closes it, and so does its close button: the side panel comes back to the main window, as before. Closing the main window closes both.
- Delve remembers it: open when you quit, it opens again next time.

**Using it**

- It follows the map: a new page, a selected link, the chat or the settings show there at once.
- Keys work the same from either window: `Tab` gives the keys to the notes there, and the arrows scroll them. Dictation goes into the chat's box there.
- Delve doesn't choose where it goes. A window rule on the desktop puts it on another screen, or left of the map.
- Made too short for What's running's cards, the page window folds What's running to its title line: Done, sync and review still show, and the cards come back when it's taller. While it's that short, `Space` or a click on the title says so and doesn't change your fold. Resizing the page window keeps the notes where they were.

### Step: Open the page window
Where: The side panel, or the page window once it's open
Target: reading

`Ctrl+Shift+P` opens it. The notes, This link and What's running are there now; `Ctrl+Shift+P` again, or its close button, brings them back here.

## Looks, themes and settings
Id: themes

### Rules

**Deep Obsidian and Silicon rig**

- Delve opens in the Default look with the Deep Obsidian palette (obsidian-dark and obsidian-light): Inter / Noto Sans typography (with JetBrains Mono for keys, dates, and counts), universal port-badge icons, rounded cards, quiet button borders, soft shadows, a plain ground with no dot grid (turn it on in Theme, `Alt+1`), and curved or orthogonal connectors.
- Silicon rig (silicon-rig-dark and silicon-rig-light) stays built in as an optional look and theme with its Plex typography and chip-package icons. Press `Ctrl+Shift+S` to cycle looks, or pick any built-in or user theme in Settings (`Ctrl+,`).
- Living Garden is a third look. It is the Default look, with the same palettes and connectors, plus leaf pairs, a curled fern and a few snowdrops drawn behind the map wherever the traces leave room. They grow from the junctions and corners of the current map's traces, keep clear of cards, words, tabs and controls, and grow larger in a bigger window. They take no clicks and never move on their own. They hide while the map zooms, swaps views or stops on a debrief. Each page also grows its own plant at its card, from what is on the page now. Every page has a seedling. A source you or an agent got to adds copper roots (one still wanted, or refused, doesn't). Text adds a taller shoot with two tiers of leaves. An agent's page can have roots, but it grows leaves only once you keep it. More sources or longer text add nothing more. Take a page's only source out and its roots go, because the garden always matches the page; `Ctrl+Z` brings them back. An agent's edit to the text of a page you made counts as yours, since the page doesn't say who wrote it. Where a plant has no room, it is left out. The fern, the snowdrops and the leaf pairs away from any card are only scenery. To try it, pick Living Garden in the Style row of Settings (`Ctrl+,`) or press `Ctrl+Shift+S` until it comes round. Picking a Deep Obsidian theme keeps it; pick Default to go back. The choice is kept as style: living-garden.
- `Ctrl+Shift+T` switches between the active theme's dark and light pair.

**Animations**

- Settings (`Ctrl+,`) groups every animation control at the top: Animations is the master switch (turning it off cuts every animation while keeping your choices below), followed by Transitions (page zoom, view swaps, arrival ring, trail slide, overflow nudge), Selection and hover (selection glide, hover and source fades, preview, find and lens fades, key-cap lifts), Signals and traces (bar signals, trace draw-in, relabel morph, review fill, fold and hot-bus glow), Rolling counters (digit drums and rolling status lines), Blinks and pulses (blinking lights and live agent dashes), Ripple style and strength (the ripple moves the map's dots, so it shows only on a theme with a dot grid), and Idle pulse.
- Each choice takes effect at once and is kept in ~/.local/state/delve/settings. When desktop animations are turned off, Delve stays still regardless of the rows here.

**Connectors and theme shape keys**

- Open Settings with `Ctrl+,` and use the Connectors row to follow the theme (theme), or force curved or orthogonal connectors in Default look. The choice takes effect at once and is kept in ~/.local/state/delve/settings as connectors:.
- Theme files in ~/.config/delve/themes/ can set a [shape] table with connectors (curved or orthogonal), connector_width, corner_radius, and dot_grid.

**Keys and bar (keymap.toml)**

- Optional ~/.config/delve/keymap.toml rebinds core and enabled plugin actions under [keys], [keys.global], and [keys.map], and customizes or hides the five map banks (page, move, ai, open, view) under [bar] (hidden, hide, [bar.banks]). On the expanded map bar, the banks sit in order: Page (editing), Move (navigation), AI (agent violet: ask, agent, expand, chat, debrief, runs, review, plus accept and put back when applicable), Open (guide, health, settings, optional files), and View (timeline, lineage, sides, pdf, like this). Drawn keycaps follow active bindings, and Ctrl keycaps on the bottom bar carry an explicit "^" prefix ("^N", "^L", "^E", "^⇧E") so they stay distinct from plain keys like `L` and `T`.
- Click the bottom panel's Just changed status screen to open an upward popover with the full wrapped status message, recent change history (`Ctrl+Z` puts the newest change back), and every library scan problem. Use the mouse wheel or `↑` `↓` to scroll, click a problem row or press `Enter` to open the page it names, and press `Esc` or click outside to close it.
- `Ctrl+P` (or typing ">" at the start of `Ctrl+K`) opens the Command Palette to fuzzy-search every core, plugin, and workflow action with its live active keybinding. `F1` (guide), `Ctrl+,` (settings), `Ctrl+Shift+D` (Studio), and `Ctrl+P` (Command Palette) cannot be unbound and stay reachable even when the map bar is hidden. Run delve actions to inspect active bindings. In the Default look, actions with a common symbol show a small icon before their name (a magnifier for find, a tag for label, a box for archive), the same icon as in the right-click menu, whose rows carry them too. The archive row follows the bottom bar's Del: it reads "unlink", with a broken chain, while a card is chosen, and typing either word finds it.
- `Ctrl+K` (or `Ctrl+O`) searches titles, ids, subjects, notes, and sources with match snippets and structured filters (kind:, label:, from:, weak:, sources:). A page's other names on its aka line count as titles; the row then says which name matched ("aka: Eddie Bernays"). Opening `Ctrl+K` empty lists Pinned and Recent pages, scrollable with the mouse wheel or Page Up and Page Down.
- Holding a key that changes pages acts once: it archives, keeps, labels or undoes one thing, and asks at most once; the next change takes another press. Holding a key that moves, scrolls or types in a box repeats as usual.
- `Ctrl+D` pins or unpins the focused page (kept per library) so it stays at the top of empty `Ctrl+K`. `Alt+Right` (or the mouse forward button) steps forward through history after `Backspace` or `Alt+Left`.

### Step: Open settings
Where: The side panel, in the notes' place
Target: reading

`Ctrl+,` opens Settings. Use the Style, Theme, and Connectors rows to pick Deep Obsidian, Silicon rig or Living Garden, choose a theme file, or switch between curved and orthogonal connectors.

### Step: Switch look or palette
Where: The map and window frame
Target: hub

`Ctrl+Shift+S` cycles through Default (Deep Obsidian), Silicon rig and Living Garden; `Ctrl+Shift+T` switches between the active theme's dark and light pair.

## Studio
Id: studio

### Rules

**What Studio edits live**

- `Ctrl+Shift+D` opens and closes Studio in the side pane (or the page window). Every change previews live on the map beside it.
- `Alt+1` opens Theme (presets, the eight colour roles with contrast checks, connectors, corner radius, dot grid, and Silicon rig effects). Built-in themes are never overwritten; saving writes a new theme file under ~/.config/delve/themes/.
- `Alt+2` opens Layout (side pane placement and width, key bar and top bar visibility, What's running mode, card density, bus fold threshold, text sizes, and reduced motion), saved to ~/.config/delve/layout.toml.
- `Alt+3` opens Controls: filter actions by name, key, or scope, click a keycap or Record to capture a new shortcut (`Esc` cancels), swap or dismiss duplicate-key conflicts, reorder or hide bottom-bar bank buttons (page, move, ai, open, view), or reset to defaults. Protected shortcuts (`F1`, `Ctrl+,`, `Ctrl+Shift+D`, `Ctrl+P`) cannot be unbound.
- `Alt+P` expands Studio into the wide two-column Command Studio Sheet with live config preview and contrast/conflict status on the right (below 800 px wide it stays one column). Press `Alt+P` again or click outside the sheet to pin it back to the side pane.
- `Alt+T` toggles inline live config preview inside the docked side pane.
- `Alt+E` opens Export Starter Station Pack to bundle your theme, layout, and keymap into a declarative zero-Rust plugin pack (tier pack, preserving local mode and the `Ctrl+R` review queue).
- `Alt+R` restores your exact pre-open theme, layout, and keymap snapshot; `Ctrl+S` saves your changes atomically. `Esc` closes the export panel first, then Studio.

### Step: Open Studio and switch tabs
Where: The side panel, in the notes' place
Target: reading

Press `Ctrl+Shift+D` to open Studio. Use `Alt+1` for Theme, `Alt+2` for Layout, and `Alt+3` for Controls.

### Step: Expand the Command Studio Sheet or export a pack
Where: The Studio header bar
Target: reading

Press `Alt+P` to expand Studio into the two-column sheet with side-by-side live config preview, or `Alt+T` in the side pane. Press `Alt+E` to export a declarative starter pack, `Alt+R` to undo unsaved edits, and `Ctrl+S` to save.

## Writing notes
Id: writing

### Rules

**Opening, saving and undoing**

- `Ctrl+E` opens the centre thought's text right in the notes pane (or in the page window when it is open), including an editable Home page (pages/home.md). Thought files only: on topics, a synthetic root page and old notes without frontmatter it refuses and says to open them in your external editor with `Ctrl+Alt+O`.
- Double-clicking a word in a thought's own text opens writing there, with that word selected as the file has it (`Ctrl+C` copies it; a third click selects its line). `Esc` with nothing typed closes it and leaves the file alone. Where the word can't be found in the file, writing opens at the start of its paragraph, or at the top. Double-clicking empty space below the text (above or below its sources, not on them) opens writing with the cursor at the end of the text. A link is followed on the first click, as always, so to write on a link use `Ctrl+E`. Everywhere else a double-click only selects a word: long notes, topics, the root page, the title or a review note drawn above the text, the label line, the numbered sources, a debrief and the chat.
- `Esc` or `Ctrl+S` saves your text and closes the editor. Moving away (clicking the map, going back or closing the window) saves too. If the file changed on disk while you wrote, the frame turns red and holds your text; pressing `Ctrl+S` twice saves yours over it, or pressing `Esc` after a hard save failure keeps a copy in the unsaved folder.
- Inside the open editor, `Ctrl+Z` undoes grouped typing and edits without closing it, and `Ctrl+Shift+Z` redoes them. Once you save and leave the editor, `Ctrl+Z` on the map rolls back the whole saved edit in one step.

**Editing, lists, links and styling**

- Markdown stays raw as you type while styling live: headings, bold and italic text, inline and fenced code in the monospace face, blockquotes, thought links in the link colour, and label words (DOCUMENTED, DISPUTED, FALSE) in their own colours. Code suppresses link and label colouring.
- Pressing `Enter` on a bullet list, numbered list or blockquote continues the marker on the next line (incrementing numbers); pressing `Enter` on an empty marker strips it.
- `Tab` indents the current line or selected lines by two spaces (outside the link pick list) and `Shift+Tab` outdents them.
- Typing `[[` opens a pick list of thought names narrowed as you type: `Enter` or `Tab` writes the linked name, and `Esc` dismisses the list while keeping your text. On save, new thought links become jumps.
- With an exclamation mark in front, double brackets name a file in the library's files folder, such as a scanned book or an image, not a thought: it never becomes a jump. Typing the exclamation mark and the two brackets opens the same pick list on the files there instead, the ones no page uses yet first: `Enter` or a click writes the file's name. With no files yet, the list says how to add one.
- Reading shows each such file as a chip on its own line: a box with a type letter (P for a .pdf file, I an image, V video, A audio, F anything else), the file's name, and its type and size. A work page's file line draws its chip at the top of the text, marked "the work's file". A click on a chip opens a .pdf file in Delve's own reader (below) and any other file in the system's own app. A name the files folder doesn't hold on this machine draws as a dashed chip that says it's missing (not synced yet, or renamed outside Delve); a click on it only says so in Just changed. Copying a chip's line copies it as written.
- A picture named that way in the text (a .png, .jpg, .webp or .gif file) draws as the picture itself, as wide as the text (never wider than its own pixels, nor taller than most of the reading pane), with its name and size under it. An animated one shows its first frame, still. Until it's read, a box of its size says loading…, so the text never jumps. One that can't be read draws as a chip that says why; any other file (an .svg drawing too) stays a chip, and so does a work's file line. A click opens the picture full size in the system's image viewer.
- In Reading, `Tab` gives the text the keys, and `←` `→` step through its links, sources, chips and pictures in reading order, each outlined in turn; `Enter` opens the outlined chip's or picture's file as a click does (a missing one only says why). A source line is a stop of its own (`Enter` lights its ticks on the map); the links at its end come after it, its ↗ p. 101 first, then each ↗ web or ↗ copy.
- `Ctrl+V` while writing, with files copied in your file manager or an image on the clipboard, copies each into the files folder (a name already taken gets a number, and a pasted image is named by the date and time) and links it at the cursor, one a line. Text pastes as always.
- Mouse drag selects across text; double-clicking selects a word and triple-clicking selects a whole line, in both the main window and the page window.
- Outside `Ctrl+E` (in Reading, Debrief, Navigator chat, and the page window), drag, double-click (word), or triple-click (paragraph) selects prose (a double-click on a word of a thought's own text opens writing on it instead, above) and `Ctrl+C` copies it without holding the centre thought (`Esc` or clicking elsewhere clears the selection). Markdown web links (http:// and https://) show their address on hover and open in your browser on click (or `Enter` after `Tab` and `←` `→` in Reading). A Markdown link to another page's file (text in square brackets, then a file name ending in .md in round ones) is drawn in the link colour like a double-bracket link, and a click goes to that page; when its text is just the file name, it shows the page's title instead. One that names no page is dim (a file named in capitals, like the format file, stays plain). `Ctrl+E` still shows the link as the file has it. When notes overflow the reading or writing pane, a subtle scrollbar along the right edge shows your position: drag its thumb to scroll, or click its track to jump there.

**Files**

- A library keeps its files (scanned books, images, video) in one flat files folder beside its pages. A work names its own copy on its file line; any page names one in its text with an exclamation mark and double brackets.
- From a terminal: delve files lists them, unlinked first, with the pages that use each; delve files add copies a file in (the original stays), numbering the name when another file has it; delve files rename changes a name and every page line that names it, and takes the file's highlights with it; delve files trash sends a file no page uses and with no highlights to the system trash. delve pdf with a file's name and highlights lists its highlights, each found again on its page or not; with highlight, --page and the words, it adds one.
- Taking a file out always goes to the system trash, never straight off the disk, and only once no page names it: git doesn't keep files, so the trash is where to get one back. Agents may list and add files, never rename or trash them.
- Trash and rename put the name that went on the trash list, files-gone.txt beside the pages, which git carries; commit it with the pages. Adding or pasting a listed name takes it off again. Sync says when it trashed a copy another machine took out, and keeps (and says so) a listed file a page on this machine still uses, and a file copied into the files folder by hand under a listed name is trashed by the next sync, so bring it back by adding or pasting it.
- Git doesn't carry the files folder. When the library syncs with a remote over ssh, Delve copies it both ways with rsync after each pull and push, to a folder beside the remote's repository; the newer copy of a file wins. Names on the trash list never copy: each machine sends its own copy to its trash, and the remote moves its copy into a hidden trash folder, so a file taken out on one machine leaves them all. With any other remote, Just changed says once that files don't sync.
- `Ctrl+Shift+F` on the map (or files on the Open bank, where the bar has room for it) opens the Files pane in the notes' place: every file in the files folder, the unlinked ones (no page, saved link or highlights use them) first, then the used ones, each by name, with its size and, for a used one, the first page that names it. A kept web copy appears with the used files. If no page names the file, its row says “Copy of site/path” and “+1” for one more link. The title counts them and adds up their size. In a small window it floats over the map, as the health pane does.
- `↑` `↓` choose a file, and the map goes to its first page (any file without a page leaves the map where it is). `Tab` goes to the chosen file's next page, round to the first. `Enter` opens the file in its system app (a .pdf file in Delve's reader), `O` opens the files folder in the file manager, and `Esc` or `Ctrl+Shift+F` closes the pane. A click on a row chooses it; the wheel scrolls. The list reads the folder again when it opens and when the library reloads, keeping the chosen file. `Ctrl+E` closes it to write; while writing `Ctrl+Shift+F` does nothing.
- `A` attaches the chosen file to a page. A box opens with the page in the centre already filled in, all of it selected, so saying another title takes its place. The list under the box shows matching pages. In a short window it can take the preview’s place. Use `↑` `↓` to move in it. `Enter` attaches to the chosen page: a work with no file line gets that line, and any other page gets the file at the end of its text. A page that already names the file is left as it is. `Esc` writes nothing. A page Delve doesn't write (the root page, a topic, a long note) keeps the box and says to use `Ctrl+Alt+O`. `Ctrl+Z` takes the attach back.
- Above the rows, the chosen file's preview: its type mark drawn large (a picture shows itself, small), its name, its type and size, the day it was added, and which pages use it, as their file or in their text (or that none does). For a kept copy you also see the first link and the day it was kept, when recorded. Delve makes room for this preview while two rows fit. In a shorter window the preview drops out, so the rows keep their room.
- `Space` marks the chosen file, or unmarks it: a marked row has a solid edge at its left and says marked, and the title counts the marks. `Del` sends the marked files (or the chosen one, when none is marked) to the system trash, and puts their names on the trash list: the first `Del` asks, a second within a few seconds sends them, and any other key calls it off. A file a page uses is refused and named, and then nothing goes: take it out of the page first. So is a file with highlights, at once (no second `Del`): it's listed with the used files though no page names it, its second line counting its highlights unless it shows a saved link; remove its highlights file first to trash it. Trashing a kept copy removes its link record too. Undo brings both back.
- `F2` opens a box on the chosen row holding its name, all of it selected, so a dictated or typed name takes its place. `Enter` renames the file and every page line that names it; a name already taken, or one the files folder can't hold, is refused and the box stays open to mend it. `Esc` keeps the old name. A saved link follows the new name.
- `Ctrl+N` opens the system's file dialog; the files you pick are copied into the files folder (the originals stay; a name another file has gets a number) and the first is chosen. A picked name on the trash list comes off it. If you open another library before the dialog answers, nothing is added and Just changed says so.
- Dragging files from your file manager onto any page card on the map lights that card up; dropping copies each file into the files folder (reusing an existing file when its bytes match, numbering a clash) and appends its link at the end of that page's text in drop order. Dragging over reading text (in page mode, the reading side pane, or the page window) draws a thin line marker following your pointer and inserts there; while writing (`Ctrl+E`), it inserts at the cursor. On a work page with no file line, the first dropped .pdf file sets its file line instead of adding a link in the text (while writing with `Ctrl+E`, dropped .pdf files insert at the cursor like any other file); a second .pdf file there, or a .pdf file on any other page, is linked in the text. Dropping a folder is refused with nothing copied, and dropping on empty map writes nothing. One `Ctrl+Z` takes all written page lines (and any set file line) back while leaving the copied files in the files folder.
- .bib and .ris files (reference lists exported from Zotero, JabRef or a library catalogue) dropped on a page card or on reading text aren't copied: each entry becomes a work page under that page, as delve ingest makes them, with the first .pdf file it names copied into the files folder. A work already in the library is skipped, and Just changed says how many were added and how many were already there, then the first warning (a .pdf file that isn't there). One `Ctrl+Z` takes every page back and leaves the copied .pdf files. Dropped with other files they're refused, nothing copied: drop them on their own. While writing (`Ctrl+E`) they're files like any other when dropped on the text, linked at the cursor; dropped on the centre card they still become its works, since they don't change the page you're writing. On a card that takes no works (the root page) Just changed says why; on empty map, it says to drop them on a page.
- Import references (.bib, .ris) in the command palette (`Ctrl+P`) does the same through the system's file dialog: the works go under the page in the centre when you chose it (nothing is imported if you open another library before the dialog answers). On a page that takes no drops (the root page) the row is dimmed and says why.
- A paper's doi.org identifier (10.1234/...) or a book's 10- or 13-digit number, typed or pasted in the add box (`Ctrl+N`), offers a look-up row first: `Enter` looks it up at doi.org or Open Library (only that identifier is sent, and never while Delve is set to local) and adds the work page in the box's role (Child, Parent or Jump) to the page you were on, as delve ingest makes it, or links the work if it's already in the library. One `Ctrl+Z` takes it back. The command palette's look-up row opens the box for one.
- `Ctrl+Z` undoes the last change: a rename (the file and its pages' lines go back), or the last files sent to the trash, which come back from the trash and off the trash list. On a Mac the bin can't give files back to Delve, so Del doesn't offer it: `Ctrl+Z` on that change says so, changes nothing, and the next `Ctrl+Z` goes on to the change before it; take the files out of the bin by hand. The same happens when files can't come back (one of that name is in files/ again).

**Read a .pdf file**

- A .pdf file's chip opens the book in Delve's reader, which takes the whole side panel beside the map (What's running folds to one line; in a small window, a box over the map): `Tab` to the work's file chip and `Enter`, a click on the chip, or `Enter` on its row in the Files pane. Its pages draw one under another at the pane's width, white paper on the pane's dark ground; a page still being drawn shows its paper with its page number in the middle, so nothing moves when it lands. A page the reader can't draw says so on its paper and once in Just changed. A new window size keeps the same page at the top.
- Press `V` on a work page with a .pdf file (or while the book is already open in the side panel) to swap the map for the full reading desk while keeping the work page's notes, Properties and What's running in the right side panel. On a wide window the reading desk opens in a 2-page spread (pages side by side); press `2` to toggle between 2-page spread and 1-page view, keeping the top page. `[` and `]` step by one spread row (two pages in spread, one in 1-page view), `G` lands on the row holding that page, and drag-selecting, `Ctrl+C` copy, `H` highlight and `-` `=` `0` zoom work on both pages. `V`, `Backspace` or `Esc` (after closing `G`'s box or clearing a selection) returns to the map and saves your place.
- When the reading desk is wide enough, a collapsible left rail opens beside the pages with two tabs: **Outline** (the book's bookmarks with indentation, printed page labels, active section highlight, and highlight counts per section) and **Pages** (rendered page thumbnails with active-page rings and highlight counts). A book without bookmarks opens straight to Pages; switching to Outline shows a quiet note and a Show Pages button. Click any bookmark or thumbnail to jump there, scroll the rail independently with the mouse wheel, press `Tab` (or click a tab) to switch between Outline and Pages, and press `O` to hide or reopen the rail without losing your place.
- The line at the top names the book and the page at the top of the view: its printed number where the book has one, then which page of how many (p. 12 · 20 of 218), and the zoom when it isn't 100%. A thin line along its foot fills from the left as far as you've read down the book.
- `]` goes to the next page's top and `[` back a page (partway down a page, `[` goes to that page's top first); `↓` `↑` scroll a little, Page Down, Page Up and `Space` (with Shift, back) a view less a line; `Home` and `End` go to the first and last page. The wheel over the reader scrolls its pages. Other letters (but `G` and `H`, below) do nothing while it has the keys; Ctrl keys still work.
- `G` opens a small box in the top line: type or say a page and press `Enter`. It looks for the printed page first (101, iv or p. 12, in any case), then for the Nth page of the file, and puts that page's top at the top of the view. A page the book doesn't have keeps the box and says which pages it has (labels i to 20, or 1 to 24). `Esc` closes the box and leaves the reader where it was. While the box is open every key types into it.
- `Ctrl+F` opens a docked find bar at the top of the book's column (in the side panel, page window, narrow box over the map, and the `V` reading desk; if text is selected, it pre-fills and searches that phrase at once; pressing `Ctrl+F` again selects the whole query). Type or dictate words to search all pages in the background while keeping page rendering responsive: matches highlight across pages (ignoring case, accents, line-end hyphens, and en/em dashes vs `-`), the bar shows "Searching…", "N / M", or "No matches", and unreadable pages are skipped and counted in Just changed. Press `Enter` for the next match and `Shift+Enter` for the previous match, wrapping around and scrolling vertically or across zoomed pages to bring each hit into view. `Esc` closes the find bar and clears match highlights while staying on the matched page (`Ctrl+Shift+F` still opens the Files pane, and `Ctrl+F` while writing still searches the note).
- `=` (or `+`) zooms in a step and `-` out a step: 50, 67, 80, 100, 125, 150, 200 and 300% of the pane's width; `0` goes back to 100. Just changed says the new zoom; at either end the key does nothing. The page at the top stays at the top. Over 100% the pages are wider than the pane: `←` `→`, Shift+wheel or a sideways wheel move across. `Ctrl+=`, `Ctrl+-` and `Ctrl+0` still change the text size, not the zoom.
- Drag across a page's words to select them: they tint, with a line under each. The selection stays on the page you started on: drag past its last line (or onto the next page) and it stops at the page's last word; above its first, at its first. A quote across a page break is two selections. A click clears it; a double-click takes one word (a word broken across two lines with a hyphen counts as one); Shift+click stretches the selection to where you click. `Ctrl+C` copies it as one line of text (a broken word joined, line ends as spaces), and Just changed shows the start of what was copied and its page. A letter the book's file holds no text for copies as a box, and Just changed counts them. A page that's only a picture (a scan) has no text to select, and Just changed says so once. `Esc` clears the selection first; the next `Esc` closes the reader. The selection stays while you scroll, zoom, go to a page or move the reader to the page window.
- `H` keeps the selection as a highlight: one line in the book's highlights file in the library's highlights folder (the page and the words), and `Ctrl+Z` takes it back. Just changed says which page (and counts any letters the file holds no text for), and the selection clears. Nothing is written, and the selection stays, when nothing is selected (Just changed says to drag across words first), when those words are already highlighted there, when the same words come earlier on the page (a highlight is found again by its first match, so take a few more words), or while the page numbers are still being read. Words that overlap a highlight make a new one.
- Each highlight draws on its page as a marker tint over its words with a line under each line of them, under any selection (a marker yellow; pink in a theme whose selection is yellow; a theme file can set both colours). It shows at once after `H` and goes with `Ctrl+Z`; overlapping highlights each tint, so the words they share are darker. A highlight is found again on its page by its words, so one whose words aren't on its page (another edition of the book, a page number or words changed by hand in the highlights file) is named instead: the line at the top ends with 1 highlight not found while that page is at the top, and Just changed says it once while the book is open, with the words and the highlights file's line to mend. One saved for a page past the book's last is counted on the last page.
- Click any highlighted passage on a page (in the side-pane reader, page window, or reading desk) to select it: its lines gain a focus outline and a docked strip at the bottom of the column shows its page, quote, linked claim (if extracted), and margin note. Clicking overlapping highlights selects the narrowest first and cycles through them on repeated clicks; clicking unhighlighted text or blank paper clears the selection. Press `N` to type or dictate a one-line margin note (`Enter` saves it under the highlight in the highlights file; clearing the box and pressing `Enter` removes the note; `Esc` cancels); highlights with a saved note show a small square mark beside their first line when unselected. Press `E` on a selected highlight to extract a draft claim: an inline title box opens in the strip pre-filled with a short title from the quote (selected so typing or dictation replaces it at once, or press `Enter` to accept it). `Enter` creates an unlabelled draft claim page linked under the work page with the verbatim quote, any margin note, and its printed-page source (read: excerpts), and records the claim id under the highlight in one `Ctrl+Z`-undoable step; extracted highlights show their claim title in the strip and a small claim dot beside their first line when unselected. Pressing `E` again on an already-extracted highlight jumps straight to that claim instead of making a duplicate. Press `Del` to remove the selected highlight and its note (never `Backspace`, which still closes the reading desk); `Ctrl+Z` restores both the highlight and its note. `Esc` closes `G`'s box first, then `N`'s note box, then `E`'s extract box, then clears a text selection, then clears a selected highlight, and only then closes the reader or reading desk.
- On any claim or page whose source cites a .pdf file (either extracted from a highlight or naming a page such as p. 101 under a parent work page with a .pdf file), a clickable ↗ p. 101 link appears at the end of that source line in the Reading Pane (map side panel, page mode, page window, and the reading desk's right side panel), reachable by mouse or by `Tab`, `←` `→` and `Enter`. Clicking it or pressing `Enter` opens the reader directly at that page (or jumps an already-open book straight there) and selects the matching highlight.
- With the page window open (`Ctrl+Shift+P`) the reader moves there and the map has the main window; `Ctrl+Shift+P` again brings it back on the same page. Its keys work from either window; `Esc` closes it where it is.
- `Esc` gives the notes back (Just changed says the reader closed), or the Files pane with the book's row chosen when it was opened from there. Opening it again lands where you left it, at the same zoom, even after Delve restarts: each book's place is kept on this computer only (in Delve's state folder, never in the library, not synced). A book renamed in the files folder starts at its first page.
- When the reader can't open the file (PDFium isn't installed, or the file is damaged or has a password), the system's own viewer opens it and Just changed says why.

**Finding inside a note**

- `Ctrl+F` opens the inline find bar at the top of the writing frame (pre-filling any single-line selection). Dictation and typing go into the find query without touching your note text.
- `Enter` jumps to the next match (wrapping around), `Shift+Enter` jumps to the previous match, and `Esc` closes the find bar without closing the editor (a second `Esc` saves and closes the editor).

**Editing properties and adding sources**

- `Ctrl+I` (or Edit properties from the hub right-click menu or `Ctrl+P`) opens the inline properties drawer at the top of the reading pane for any thought page (non-thought pages refuse and point to `Ctrl+Alt+O`).
- Pick a kind chip (thing, claim, question, hunch, position, work, group, person) or edit when, where, subjects (comma-separated), and stops with keyboard typing or dictation, then press `Enter` to save.
- On a hunch or a crux, a Settles field follows Stops: what would settle it (a named source), saved with `Enter` as the page's settles line. It shows on any other page only while that page has a settles line, so scan's settles-not-crux warning can be fixed there; making a page a hunch shows it at once. Scan warns hunch-no-settles on a hunch without one. On a hunch, the text's Settle it plate shows the saved line.
- Add a source in the bottom row by typing or dictating the citation, picking its read depth (full, excerpts, or abstract), and pressing `Enter` or clicking Add; the numbered sources list refreshes at once.
- `Tab` and `Shift+Tab` move between fields, `Esc` reverts an unsaved field edit (a second `Esc` or `Ctrl+I` closes the drawer), and `Ctrl+Z` undoes any property or source change cleanly.

### Step: Start writing and format a note
Where: The notes pane on the right (or the page window, when open)
Target: reading

Press `Ctrl+E` on a thought page to start writing, or double-click a word of its text to start writing on that word (or the empty space below the text, to start at its end). Use `Enter` to continue lists and quotes, `Tab` and `Shift+Tab` to indent or outdent, `[[` to link another thought (with an exclamation mark in front, a file), `Ctrl+V` to paste text, a copied file or an image, and drag, double-click or triple-click with the mouse to select text. Use `Ctrl+Z` and `Ctrl+Shift+Z` to undo or redo inside the note.

### Step: Find text and save
Where: The writing frame in the notes pane
Target: reading

Press `Ctrl+F` to search inside the open note: type or dictate your query, press `Enter` for the next match or `Shift+Enter` for the previous match, and press `Esc` to close the find bar. Press `Esc` again or `Ctrl+S` to save your note.
