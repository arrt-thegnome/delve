# Delve reference: agents and commands

The keys table is in the [README](../../README.md). The other pages: [the window and its views](ui-and-views.md), [explainers and the phone app](explainers-and-phone.md), [how it's built](how-its-built.md).

### Research agents

Press `/`, then say (or dictate) what to research: "find the primary source for who attended the Macy conferences". Enter starts an agent from the thought in the centre. It's Claude Code (`claude -p`, Opus 5.5, on your Claude login), working in the background with the truth rules and "primary documents first" in its instructions.

The same box takes changes: "label the link to that one disputed", "add a child called Frank Fremont-Smith", "add a source to this: Heims, The Cybernetics Group (1991)". "This" is the thought in the centre, "that" the name selected beside it. The agent makes just that change, without research, in about 15 seconds. It can't accept or archive; those stay keys.

- **Time limit:** 30 minutes per agent. At the limit it's stopped; what it proposed stays, and its card says so.
- **Review:** on a thought an agent changed, the notes start with **Changed by an agent**: what was asked, then what changed in words (links and their labels, sources, label, title) and the text line by line (added lines marked +, removed ones struck through and dimmed). A thought an agent made says **New, from an agent**. Ctrl+Enter accepts it; Ctrl+Backspace puts it back. Several agents' changes to one thought are shown together when each started where the last left off; anything you accepted or changed in between starts the review again, so put back never reaches past it.

- **What it can do:** search and read the web, read the library, and run `delve` writing commands (below) on that folder. Nothing else: no other commands, no reading files outside the library, no editing files directly. Started by Delve, `delve` itself refuses `--dir`, `shot`, `open`, `confirm` and text piped in from a file. So every page it makes is marked `from: agent`, every label it sets is `agent: LABEL` until you confirm it, it can't change a long page, and it can't confirm, accept or archive. Its instructions say hunches are for unsourced ideas.
- **One step per page:** every tool call re-sends the whole conversation, so a page written field by field (add, kind, sources, text, labels: ten steps or more) cost far more than its research. Agents are told to research a page first, then write it with one `delve page` here-document (its link, kind, when and where, labels, stance, sources with `--read`, cite and text), and the whole debrief report with one `delve report` here-document. The single commands stay for fixes and small changes. `delve page` is those single commands played in a fixed order, so its pages, rules and `written.log` are exactly theirs; Keep all, Put back all, the review and the debrief work unchanged. `delve runs RUN --steps` counts a run's steps by kind.
- **Cards**, on the board (What's running): its mode, what you asked, what it's reading now, and while it runs its register (time used of its limit), with the model on the card's foot line; when done, what it did ("This Ask added 3 pages, 2 labels waiting"). Click a running card to go to the first thought it wrote; click again for the next. × STOP stops a running agent (what it already proposed stays); × CLOSE puts away a finished card.
- **Its debrief:** every run (a `/` request, an Expand or an Ask) ends with a closing report in words; a failed one with why. When one finishes while you watch, Just changed says "The agent answered · click its card for the debrief · Ctrl+Shift+A" (or that it stopped with an error). The debrief never opens on its own.
  - Click the finished card, press **Ctrl+Shift+A** for the newest, or click a run in the run log (Ctrl+H; or Enter on the chosen one), and it opens at its answer, on a screen of its own in place of the map or the page (next point). The map under it goes to the run's page: an Ask's question page, else the page the run started from; if that page is gone, the map stays and Just changed says why. Opened again since Delve started, it opens at the first page stop still waiting (the map with it), or at the answer when none waits. → and ← step over page stops already dealt with when you opened it (a long note the run linked, a page kept in an earlier session), unless every one was; stops you deal with after opening stay on the way, and the counts don't change. The stop's head says DEBRIEF, the mode and model (FAILED in red first), and where you are ("STOP 2 OF 6", or "6 STOPS" at the answer), with what you did at a page stop you've dealt with ("STOP 2 OF 6 · KEPT", DOUBTED, QUESTIONED, GONE); under it the groups, each with its count (ANSWER, STRONG 1, WEAK 2, FOLLOW UP 1, FIXES 1, LEFT OPEN 2), the one you're in lit and underlined. A page group counts what's left to do: "WEAK 1 OF 2 LEFT", then "WEAK 2 DONE", dimmed, once each page in it is kept, doubted or questioned; groups still waiting are brighter. A page is dealt with when nothing of it waits for review, its label is DISPUTED by you, or a follow-up of it is a question under it; all read from the map, so Ctrl+Z puts it back. Once every stop has been visited and the run is still on What's running, a Clear button shows under the head with "ALL STOPS VISITED · ALL PAGES DONE" (or "ALL STOPS VISITED · C CLEARS" while pages still wait); otherwise, once every page stop is dealt with, "ALL PAGES DONE · ESC CLOSES" shows under the head, and the run's board card says REVIEWED instead of DONE (for debriefs opened since Delve started). Fixes and what's left open are yours by hand, so they don't count.
  - **Its screen, in two views.** A header has the run's title, MAP and PAGE (V switches), SUMMARY (S, back to the answer) and CLOSE (Esc). On the left are the stops, on the right the one you're reading, in a frame 910 px wide at most. The stop, its scroll and what Just changed says stay when the view switches. One click on a stop goes to it, and the one being read is boxed and says NOW READING. In a preview (below) no stop says that: the one it left keeps its box and says PAUSED until the review is back, and SUMMARY isn't lit.
    - **Map** draws the run's own branches on quiet dots: each page under the page it hangs from, by the library's links. A page with more than one parent in the run shows once and says ALSO UNDER with the other stops' numbers. A parent outside the run heads its pages, marked NOT IN THIS RUN; a click on it previews it, and its row says PREVIEWING. Pages with no link to another stop, the fixes and what was left open have headings of their own.
    - **Page** lists the stops in review order, with their number, group and what you decided, and a bar of how many are done.
    - **In a window 660 px wide or less** there's no left side: a row over the stop (or L) opens the list in its place. ↑ ↓ choose, Enter goes there, Esc closes it. K, D, Q, Shift+K and Ctrl+L wait while the list, or the guide (F1), is over the stop, and none of them moves it. Over a preview, the row's button says BACK TO THE PREVIEW.
    - **Nothing under it takes input.** The library's keys, buttons, right-click menus and file drops wait until it closes, and pressing one says so. Find, the review list, the run log, the guide, the chat, Settings, the sizes and the style still open. So do writing, the label picker and links, while the stop shows a page of its own; Ctrl+E at a proposed fix writes that fix's page.
    - **Closing it** gives back the view you came from, at the page the tour left it on.
  - **Stop 0 is the answer**, drawn as Markdown with **Pages it wrote** as links. A `[[link]]` goes to that page on a click, and the debrief stays open.
  - **Then the stops:** the pages the run wrote or reported, Strong first, then Weak, then Follow up (Delve's grade, from the page files; `src/debrief.rs`). Each moves the map under the screen to its page. **The stop is one column that scrolls, the same in Map and Page.** The line fixed over it says what the page is and where in the tour ("CLAIM · STOP 2 OF 4", then KEPT, DOUBTED or QUESTIONED), with the run's mode, model and cost at the right, and the row of groups under that. The column is in this order:
    1. The title, in a serif face, and **its label as the map has it now**, so it follows D, K and Ctrl+Z: "Agent proposes DISPUTED" or "Your label DISPUTED", "No label proposed", "No label", "Open question · no label to judge" (or "Answered question"), or "Takes no label".
    2. **Delve's own grade**, beside a mark in its colour and apart from the agent's label: the grade and every reason for it, how the sources were read ("2 sources · read: full, abstract", counted by level past three, or "No sources"), then each link label K would confirm ("Keep also confirms: DOCUMENTED with X") and each it has to leave, with why ("Stays waiting").
    3. The page's whole Markdown body, in the serif face (`[[links]]` work as in the notes), or "This page has no text yet · Ctrl+E writes it", then its sources, numbered, each with how it was read ("(read: abstract)").
    4. The agent's note, its follow-ups (Q makes one a question) and, under their own **Refused** heading, the links the run refused for want of a source (Q leaves them).
    5. How the page connects, the way from the run's centre, and what the grade means. In a window under 600 px tall, what D and Q would do here comes last, since the bar there has K's line alone.

    The serif face is the first installed of Georgia, Liberation Serif, Noto Serif and DejaVu Serif; with none, the reading face. What each grade means: **Strong:** DOCUMENTED, a primary source read (in full or in excerpts), nothing weak. **Weak:** DISPUTED or FALSE, no label, a hunch, one source or none, every source thin (abstract, summary, refused, wanted), no primary read, or an agent's label with nothing read in full. **Follow up:** the run made it an open question, or a follow-up names it. A page gone from the map says so, then the grade and why, with no label. After the page stops come each **proposed fix** ("Proposed fix (you make it)", the note, and the page it's about, which the map goes to), then what was **left open**: about no page, or a refusal about a page that isn't a stop, which the stop's title and K or D name (the map stays). Words that don't fit the frame scroll, with MORE BELOW under them.
    - **How the page connects** (the words are in `src/debrief.rs`). Just changed says how many of its links the run made: "Debrief · stop 3 of 17 · this run made 18 links here". The **Connects block** comes after the agent's note: "Connects · (new): a link this run made", a line per link: "Under X (new) · argues for it", "Jumps to Z (new), the page was there" (the other page is older than the run), "Over W (was there)" (in the run's first copy of a page it wrote), "Over V (since the run)" (in a page it wrote, but not in its last copy), "Over U (not this run's)" (written in a page the run never wrote, so its copies can't date it). A run from before the copies were kept tags nothing, and says so. The stance in Delve's words, "argues for it" or "argues against it", nothing when the link has none. Past three links on a side, those sharing a tag are counted ("Over 15 children (new): 8 argue for it, 5 argue against it", "Jumped to from 11 pages (not this run's)"), unless three or fewer share it. Then "From the run's centre: Method › X › here · 2 steps". Each page named is a link.
    - `delve shot out.png --debrief run:RUN:N` draws a real finished run's debrief at stop N (reads its folder under the agents' state, like `delve runs RUN --debrief`).
  - **The decision bar** is under the reading frame, at the same place on every stop. It asks the question the stop needs ("Does the evidence support DOCUMENTED?"), says in a line each what Keep, Doubt and Question would write here (K's names the link labels it confirms, up to three, and counts the rest), and has a button for each, with Back, Next and Undo. A button does exactly what its key does. An unavailable button dims. Press it or its key for the reason. Back and Next use the same skip rules as the arrows. The stop and its row use the current page title while that page exists. After a title change, decisions wait until the reader has shown the new title and the start of the page text. At the answer, a fix, a left-open stop, in a preview or under the list or the guide, the bar says why nothing is decided there. Reply, keep strong, label, dismiss, help and close are on the bar along the bottom (a narrow window drops close, which the header has).
  - **The review's end.** Next at the last stop says Finish, and leads to REVIEW PROGRESS. It counts apart the stops visited, the pages decided (kept, doubted, questioned, and those gone from the map), the pages and agent labels still waiting, and the fixes and left-open items that are yours by hand, and names the first eight of each. Visiting a page never counts as deciding it. A waiting page links to its decision. Each fix shows its stop number. Its title links to that correction, even when several fixes name the same page. If the page is gone, choose the numbered stop in the list. An outside page opens in preview from the Map list or chat, even when the last fix was about that page. Browsing with Ctrl+R or Backspace also previews pages, including pages in this run. Esc leaves the list first, then the preview, returning to progress. Close shows Esc only when the key closes the review. The bar there has Back, Next waiting (→, the first page still waiting), Close for now (Esc) and Dismiss from What's running (C), with a line on what each does. It isn't a stop: the stop counts stay the same, and the chat isn't told of it.
  - **By keyboard alone.** Tab and Shift+Tab go round what the screen shows, in the order it's drawn: the header, the list, the reader's links, then the decision bar. A ring shows which has the keys, and Enter does what a click on it would (once, however long it's held). The list is one step of that round: ↑ ↓ choose a row in it, and L goes straight there. A link out of sight scrolls into view. K, D, Q and the other letters act on the stop shown, whatever has the ring, and Space still scrolls. A click takes the ring off. The chat, a box or a pane over the review has the keys while it's open, and what's covered isn't in the round.
  - Nothing moves unless you press a key; nothing loops.

  K, D and Q move to the next undecided page, circling back to skipped pages. The last decision opens Review progress. A failed or partial decision leaves the page open with an explanation.

  | Key | In the debrief |
  | --- | --- |
  | ← → | Back or forward one stop. On the answer, **Start review** (→) opens the first stop to review. With no stops ahead, **Finish** (→) shows your progress. From there → opens the first page still waiting |
  | K | Keep: accepts the page, as Ctrl+Enter does (takes away "from an agent", ends its "New, from an agent" or "Changed by an agent" review), and confirms every agent's label on it (its own and its links', at either end). Nothing about it waits after K, except an agent's DOCUMENTED on an exposure or inference link, which can't be confirmed and stays on the review list |
  | D | Doubt: the page's label becomes DISPUTED, yours (claims and other labelled pages only; dimmed on questions, hunches and positions) |
  | Q | Question: the stop's next follow-up becomes an open question page under that page, yours (not "from an agent") |
  | Shift+K | Keep strong: keeps, as K does, every Strong page of the run that still waits, from any stop. It leaves the Weak and Follow up ones, and any you doubted or made a question under, and says so ("Kept 18 pages from this run, 24 agent labels confirmed; left 3 waiting: 2 weak, 1 doubted"). Then the tour goes to the first page still waiting, unless it's at one. Dimmed when nothing is left to keep |
  | Ctrl+Z | Undoes keep, keep strong, doubt or question in one step. For K, D and Q it also returns to that page in the open run |
  | R | Reply: opens the Navigator (if it isn't open) with this debrief loaded, and gives its box the keys (below). Dimmed, with why, when the chat's model can't chat (not signed in) |
  | ↑ ↓, Page Up/Down, Space, wheel | Scroll the stop (↑ ↓ a line, the rest a page) (the wheel over the left side scrolls the stops) |
  | V | Switch between Map and Page |
  | S | Summary: back to the answer |
  | Tab, Shift+Tab | The ring to the next button or link, or the one before |
  | Enter | Press what has the ring |
  | L | Go to the list of stops. In a window 660 px wide or less, open it over the stop, or go back to the stop. With it open, ← → and the scrolling keys leave the stop under it alone |
  | Ctrl+L | Label the page being read (a page's stop, or a preview), whatever the map under it has selected |
  | C | Dismiss from What's running: once every stop has been visited this opening (those skipped as done before it opened need no visit) and while the run is still on What's running, moves the run to the run log (Ctrl+H) and closes the debrief; any unconfirmed labels stay waiting in Ctrl+R, same as × CLOSE. The review's end has a button for it. Dimmed, with why, otherwise |
  | Esc, Close, Ctrl+Shift+A again | Close it without dismissing the run from What's running; the map or the page comes back where the tour left it. Esc closes a narrow window's list first, then returns from a preview (below), then leaves the list on the left |

  - K, D and Q act at page stops only (Shift+K at any stop); they're dimmed on the bar elsewhere (and where there's nothing to keep, only marks that can't be kept, or no follow-up left to make), and pressing one says why. Backspace walks back the way the tour went; keys that work the map or a page wait until the debrief closes.
  - **What's shown is what's decided on.** Going to one of the run's pages, by a link, a row on the left or Find, goes to its stop, in Map and Page alike. In Ctrl+R, the arrows follow rows without counting a visit. Tab or a click visits the chosen run page even if it is already in view. Going back in the history to one shows its stop too, without counting it as visited, and never leaves the answer, a fix or a left-open stop. Any other page is a **preview**, from the answer, a left-open stop and a stop whose page is gone too (there the way back is the page the map was on, and that same page can be the one previewed): the reading frame shows that page alone and says "PREVIEW · ITS TITLE" with RETURN TO REVIEW, and K, D, Q, Shift+K and the run card's Keep all and Put back all wait. The button or Esc goes back to the same stop. "Esc, then decide", said when one of those keys is pressed in a preview or under the list or the guide, names what's on top, and goes as soon as that does; anything else being said stays.
  - **Changes on disk.** If a page or a pending link changes, K, D and Q pause until the updated stop appears. It opens at the top with the page's own text above the grade. Delve can shorten an unchanged title to keep that text in view. If the title changed, Delve shows it in full. Scroll through a long new title until the first line of the page comes into view to decide. Link changes include a switch from for to against and a second link with the same label. The notice names up to three changed links and counts the rest. Ctrl+R lists all pending labels. A short pane makes room for the claim by hiding extra headings while the notice is up. Shift+K skips a changed stop until it has been displayed again. Delve's own edits and undo don't trigger the warning.
  - **It and the chat open together.** Opening the debrief keeps the chat, even mid-reply; Ctrl+J beside it keeps the debrief. Where the reading side is 1040 px wide or more, the chat has a column of its own beside the stop, so a reply stays in view while you decide. In a narrower one, the answer and a left-open stop share the frame with it, the stop above and the chat below, where the frame is 480 px tall or more; otherwise whichever has the keys shows (R gives them to the chat, Esc in its empty box gives them back). Closing the debrief keeps the chat. Text being written is saved first. Ctrl+E closes the debrief and writes.
  - A running card goes to its pages on a click, as before; so does a finished card that said nothing and wrote nothing.
  - The debrief is read once when it opens, so its stops hold still while you act on them. Putting its card away closes it; one opened from the run log stays.
- **The run log** (Ctrl+H, or the board's DONE row): every finished run, closed cards too, so nothing is lost when you press × CLOSE. Under What's running, the closed cards fold into one row, **DONE · 3 TODAY · CTRL+H** (its lamp lit when a run finished today); on a narrow board it's at the end of the first row when no agent is on it. The log is a box over the map, like the review list:
  - newest first, under **TODAY** and **EARLIER**; nothing drops out;
  - each run: DONE, FAILED or STOPPED with its lamp (in words, not only colour; a failed run's why in red), the kind (AGENT, EXPAND, ASK), when ("2:05 PM", "YESTERDAY 9:12 AM", "NOV 25 2:05 PM"), how long, the model, what was asked, and **the whole summary**, wrapped (up to 60 lines; the rest is in its debrief);
  - ↑ ↓ choose and Enter opens the chosen run's debrief; one click on any finished run opens its own (a running one says it isn't done yet); the wheel and Page Up/Down scroll, Esc or Ctrl+H closes. Not over the settings; any other box gives way.
- Up to 3 at a time. **Closing Delve doesn't stop them**; their cards are back when you open it again.
- When one finishes, Delve commits the pages it wrote in `pages/` (`delve` keeps a list, `written.log`) and syncs them, like your own edits. One that finished while Delve was closed is committed the next time it opens.
- Each agent's log is in `~/.local/state/delve/agents/<started>/log.jsonl` (what it searched, read and wrote), with its closing report at the end. The same folder holds the copies the review uses (`before/`, `after/`).

#### The gardener

The library's health, and an agent that proposes tidying it: the back end and command line, and the window's screens.

- **HEALTH (Ctrl+G, or OPEN's health key)** takes the whole side column under the page's title: the notes' place, This link's and the board's. What's running folds to one line at the column's foot, as a short window's board does: NOTHING RUNNING, or "1 RUNNING · EXPAND" (a click goes to its card), and DONE · N TODAY · CTRL+H (the run log); sync and review come back with the board on Esc. The map, the panel and the bar don't move. Its head says HEALTH · N PAGES; in the column the tiles are five counts, a number and a word each (pages, hot buses, likely dupes, strays, hunches), in one row where five fit whole (a side panel of 484 px or wider) and two rows of three where they don't (the default 400 px), and a line under them says the rest (the week's growth and yours, the agent pile, orphans, topics). In the small window's box, nine tiles in two rows of five where it's wide (the agent pile, orphans, topics and yours too), five in two rows of three and that line where it isn't. Then the 5 biggest buses (a hot one has ▲ HOT · N), likely duplicates (the first 3, each with its reasons as chips), orphans (the first 5) and pages per topic as bars. Every row names a page. **↑ ↓** walk the rows and the map goes to each, as a debrief's stops do (a dupe goes to DROP with KEEP selected); the tile of the row's section is lit. **Tab** steps to the next section's title, **Enter** goes to the page and closes, **Esc** or Ctrl+G closes. The pane keeps the keys. The wheel and Page Up/Down scroll; a chosen row scrolls into view whole, clear of MORE BELOW. In a window with no side pane HEALTH is a box over the map (B's small-window form), with the same rows and keys; a click in the box that misses a row does nothing (it never reaches the map under it). A click in the pane never gives the notes the keys. Page titles in the rows are reading text: the rows grow with the reading size. The full report is read on opening (0.7 s on 850 pages, mostly the duplicate check); after any write or Ctrl+Z every count is read again (orphans, buses, topics, strays, the agent pile) but the duplicates, whose gone pages drop out, and the week's growth.
- **Folding a section:** a click on a section's title folds it to that one line, with its count ("▸ 5 BIGGEST BUSES · 31 HOT", "▸ LIKELY DUPLICATES · 3", "▸ ORPHANS · 1", "▸ PAGES PER TOPIC · 10 TOPICS"), and the sections under it move up into the room; a click again opens it (▾). By key: Tab reaches a title (it's lit, and its **SPACE** at the right lights; on the other titles SPACE is dimmed, not hidden), and **Space** folds or opens it. A title is a row ↑ ↓ walk too (the map stays where it is on one); a folded section's rows aren't walked. The same for **What's running** on the board: a click on its title (or Tab from the notes, which then has the keys: Tab or Esc gives them to the map, Space folds or opens) folds its cards away: the title says "▸ WHAT'S RUNNING · 1 RUNNING · EXPAND" (or NOTHING RUNNING), and under it DONE, sync and review (or NOTES NOT SAVED) stay as ever, so a failed sync or save never hides behind the fold; This link and the notes take the room. HEALTH's own one-line board is unchanged; the narrow board (no side panel) has no title and doesn't fold. Each fold is kept in the settings file (`folded: buses, dupes, orphans, topics, board`, or `none`: all open, the default) and survives a restart. The ▸ ▾ marks are solid triangles drawn in whole pixels (no style's face but IBM Plex Mono has them), so they're the same in every style. A fold is a cut: nothing animates. The STRAYS and DUPES screens have no section titles of their own, so nothing there folds. HUNCHES has its own four, folded on the pane only (below).
- **⇧G (garden)** in HEALTH starts a gardener run (`RunMode::Garden`), as `delve garden --start` does, on **the gardener's own model**: Opus 5.5 unless you step it, never Expand's or Ask's (changing theirs never changes it, nor it theirs). Like theirs, it's kept until Delve closes. In the side column the foot is one line: "garden", the ⇧G key, and the model as a tag, "OPUS 5.5 · PAID" in the guard's edge or "… · FREE" in a plain one; pointing at it says what a run does (the small window's box says it under the tag, as before). A paid model asks a second time: "Start a gardener run on Opus 5.5? Enter / Esc", the PAID tag beside it. **Ctrl+M** there steps to the next model, as in the Expand box; only models that can be held to the gardener's limits (Expand's lock) are offered. Any other key, any click (a press does nothing more, even on the bar), the wheel, dictation, another row or screen, or a box opening calls the question off: Enter after any of them never starts a run. While it waits the bar says its keys in words, not caps. A free model starts at once.
- **Strays (S in HEALTH):** claims, hunches and positions with no question above them and no work above them either, at any depth: a question or a work above places a page (nothing is written for it), a plain page (a thing) doesn't. HEALTH › STRAYS · N, each with what it's under (UNDER A THING, NO PARENT, …), the map on the chosen one. **Ctrl+N** opens today's add box to put a question above it (the link is yours, as ever; dictation types there). **Del** archives it as Delete twice does on the map (one Ctrl+Z). **F, "fine here"**, takes it off the list for good: it writes `stray: fine` (FORMAT.md) as your write, and Ctrl+Z puts it back. **Space** marks the chosen row (again unmarks it): the row's box at its right end fills, and the head says how many are marked (HEALTH › STRAYS · 159 · 3 MARKED). With rows marked, **F** marks every marked page `stray: fine` and **Del** archives every marked page (the first Del writes nothing and says "Del again archives 3 strays"; any other key, a click or the wheel calls it off), each as one change that one Ctrl+Z puts back, and Just changed says how many; **Ctrl+N** places one stray at a time, so it refuses until the rows are unmarked. Marks clear when the screen changes, when HEALTH closes and after F or Del acts. Rows are cut at MORE BELOW's top across the list's width, and are clickable only where they show whole above it. Backspace goes back to HEALTH.
- **Duplicates (D in HEALTH):** HEALTH › DUPES · N, every likely pair as "Drop ↔ Keep" with each reason in words. Enter goes to the pair. Merging is the gardener's proposal and your confirm in the review list.
- **Hunches (H in HEALTH):** HEALTH › HUNCHES · N, ideas with no source yet: the library's hunch pages, then the ideas research runs refused for want of one (what `delve hunches` lists, below). N, like the HUNCHES tile, counts the ones worth hunting: the hunch pages and the refusals that could be true. Four sections, each a title with its count: ON THE MAP (the hunch pages, by title), REFUSED · COULD BE TRUE, REFUSED · NO RECORD FOUND and REFUSED · RULED OUT (each newest run first). Every row is two lines. A hunch page: its title and its state (NOT HUNTED, or NO SETTLES), then `settles: …` or "no settles: line yet". A refusal: its idea (an old follow-up's text after `Refused link:` or `Refused tie:`, up to its reason) and a word at the right (for one the keyword rule sorted as could be true, the word that put it there, UNREAD, SNIPPET, WIKIPEDIA…; else its sort), then its reason or `settles: …`, the page it's about ("the run's page: …" where the line named none and the run's focus stands in, "no page" where the run named none either) and the run's day at the right. **↑ ↓** walk the rows and the map goes to each row's page; on a refusal with no page the map stays and Just changed says "No page for this one: its run named none". **Enter** goes there and closes (on a refusal with no page it says so and HEALTH stays). **Space** on a section's title folds it to that line, or opens it; ON THE MAP and COULD BE TRUE open and the other two folded each time HEALTH opens, kept while it stays open, never written to the settings file. **Backspace** goes back to HEALTH on the row it left, and H again comes back on the row it had; **Esc** closes. ⇧H does nothing here yet. The list is read once when HEALTH opens and again after a library reload (about 0.08 s on a busy runs folder), never while you walk it. **H** on a refused idea makes it a hunch page, the user's (no `from: agent`), a child of the page it was about (its own, else the run's focus; Just changed says "the run's page" then): titled with the idea as the row shows it, `kind: hunch`, `settles:` from the line's own `settles`, else its reason, and one line of text, `From a research run's refusal (Dec 6): "…"` with the line's whole text. The same change saves the refusal's `KEY drop` line, so the row leaves the list; ON THE MAP opens if folded, the new page's row is chosen and the map goes to it. H refuses, writing nothing and saying why, on a row whose run named no page, whose page isn't in the library, or whose idea is already a hunch page under that page ("… · Del drops this row"); on a hunch page it says it is one already. **Del** on a refused idea saves its `KEY drop` line at once (nothing asked); on a hunch page it archives it as Del on a stray does (the first press asks, any other key calls it off). **1**, **2**, **3** save a sort fix (`KEY sort could-be`, `no-record`, `ruled-out`): the row moves to that section, folded or not, its word its sort's, "sorted by you"; the sort it already has writes nothing and says so. After a drop or a fix the row that came after it is chosen. Each is one change, and one Ctrl+Z puts every file back byte for byte (undoing a drop brings back the fix it replaced). A saved file that can't be read as text refuses all four, writing nothing. The saved file is never handed to sync: a drop or a fix adds no commit, and H's commit holds only the library's files. **Ctrl+I** (Properties' key, as the keymap has it) on a hunch page keeps HEALTH aside whole (its screen, chosen rows, folds and report) and opens Properties on that page with Settles focused, ready for dictation; Enter saves the `settles:` line as Properties always does. When Properties closes (Esc, Ctrl+I, its ×) HEALTH comes back on HUNCHES, refreshed as after a write (the list read again, the duplicates not), on that page's row with the map on it; the row then says NOT HUNTED with its `settles:` line. It comes back only if the map is still on that page and nothing else took the notes' place meanwhile (another pane, writing, or a view in the map's place); otherwise HEALTH stays closed. In page mode with a side panel, Properties lives beside the text and Esc or Ctrl+I hand its keys back to the page's list rather than close it, so there Ctrl+I keeps HEALTH aside the same way, Properties takes the keys on Settles, and handing the keys back (Esc, Ctrl+I, a click or drag on the text) brings HUNCHES back on the row as a close does; a click on the links column gives the keys to the list and leaves HEALTH closed, and Properties' × there keeps Properties shut under HUNCHES. A page whose kind changed meanwhile has no row: the row kept in range is chosen and the map goes to it. On a refused idea Ctrl+I says to make it a hunch page with H first; on a section's title, to ↓ to a hunch page; HEALTH stays on the row.
- **The SETTLE IT plate:** a hunch page's text starts with a plate drawn as the review note is (a head, its lines, a rule under it), after a review note and before the file chip: **Settle it**, then **Would settle it:** with the page's `settles:` line exactly as written (`[[…]]`, `*` and `#` shown, not read as markdown), or "Nothing says yet · Ctrl+I writes it", then **Came from:** "an agent's run (opus 5.5)" from the page's `model:`, or "you" with none. It shows wherever the text does (the side panel, the notes under the map in a small window, page mode, the page window), only on a hunch (a crux's `settles:` stays in Properties), and follows the page as it changes. Hunted, when found and the hunt key come with hunts.
- **A hot bus** (more than 9 children, the same 9 the die folds at) is a **warm trunk**: the children bus's trunk takes the `hot` colour, warming from copper once over 0.3 s when you arrive (at once with motion off); it doesn't move after that. The children badge says **▲ RUNS HOT · N** beside it (or "· RUNS HOT N" inside it where there's no room). The colour: a pale amber `#ffd9a0` in Silicon rig dark (Silicon's dark); crimson `#b3003c` in Silicon rig light (Silicon's light). Each clears 3:1 on the die and stays apart from copper, gold and the jumps' pink in every colour vision (`Theme::apart`).
- **Paid and free models** look different wherever a model is shown or picked: the Expand, `?` and Navigator chips say "· PAID" with the guard's edge (or "· FREE"); the model list has a PAID or FREE tag on each row; the review list and HEALTH's foot tag the model the same way; an agent card on the side panel says it in plain words on its foot line ("Opus 5.5 · paid"). A model is free when its backend is `local` or its name starts with `local` (none today).

- **`delve health [--json]`** (`src/health.rs`): pages per topic (the Library's children; a page under two counts in both, and those under none are counted), the 5 biggest buses (children and jumps), the hot buses (every page with more than 9 children, the same 9 the die folds at, with how many are agents'), orphans (no link at all; topics don't count), likely duplicates, strays, the agent pile (pages still `from: agent`, agent labels and merge marks waiting) and growth this week (pages added in 7 days, by agents and by you, from `git log`; "not known" outside git). Reads only.
- **`delve dupes [--json]`** (and `find --dupes`, the same list): likely duplicates, local, no model call, keep / drop: why. A pair is the same title (`matching`: plurals and typos forgiven); or, for pages of one kind (a claim and a hunch count as one, and so do a group and a plain page, since a group often starts as a plain page, and a person and a plain page, likewise; a person and a group never), every source shared (2 or more: the same web address, however written, or the same citation), texts 60% alike (word overlap of the bodies, without words a tenth of the pages use), or a shared source with texts 30% alike or most title words shared. A citation also matches by its first 10 words with the same numbers in it, so one piece cited in two wordings can count once, while one filing for two years, or two foundations' EINs, stays two (it undercounts when the wordings carry different numbers, such as a URL's date). **Family is scored too, never skipped** (a page split out of another on purpose is still flagged, in case it's a duplicate made by accident). A parent and child, or two children of one parent, share sources by design, so for them sources count half and never pair alone; they pair on the same title, texts 60% alike, or close titles with texts 25% alike, and the reason starts "parent and child" or "siblings". A page whose text says it was split out of another ("Split out of [[page]]" where a sentence or line starts, "split out of its parent", or the other page's "Now on its own page: [[page]]") always pairs with it, whatever its kind, ranked high: "split out of its parent", "split out of its sibling" or "one split out of the other", with the shared sources. Keep suggests a topic, then your page over an agent's, then more links and sources. A pair `delve merge` would refuse (a long page, two topics) says "by hand" in its reason.
- **`delve strays [--json]`**: claims, hunches and positions with no question or work above them, at any depth (the same rule as HEALTH's list, `health::strays`). A list, not a rule: people (`kind: person`), events, groups (`kind: group`), works, long notes and topics never count.
- The three read only, so the Navigator (`DELVE_READ_ONLY`) may run them; research agents can't (their reading list is unchanged).
- **`delve garden --dry-run | --start [--model NAME]`**: the gardener run (`RunMode::Garden`), user-only (never an agent's), started exactly as the window starts any run (the same folder, lock, 3 at once). Its message carries the health report (fuller lists, capped). It proposes and never decides: `delve merge` for each duplicate it agrees with, 3 to 5 sub-group pages (questions or topics, `from: agent`) for a hot bus with its children re-linked under them, a parent link for a stray or orphan where the library has a clear one. It never deletes, archives, accepts, confirms, changes a label or takes a mark away, and every claim keeps its sources. It reports each proposal with `delve report`, so the debrief tours them. 30 minutes, 10 new pages at most (`GARDEN_NEW_PAGES`; delve refuses the 11th), Expand's tools. Its card and run-log word is GARDEN. Each start spends money at list price.

#### Expand and Ask

Two more kinds of agent, started from the centre: **Ctrl+Shift+E** opens the Expand box and Enter expands it; **?** opens a one-line box for the question (dictation types into it), Enter starts it. Both boxes show the model the run will use (Opus unless you pick another): click its chip for the list, or Ctrl+M for the next one. Only models that can be held to Expand's and Ask's limits can be picked; today that's Claude's. Each box keeps its pick until Delve closes. Same tools, truth rules and "primary documents first" as `/`; each counts towards the 3 at once. Their cards say EXPAND or ASK; when one is done its card shows what it did and two buttons, **KEEP ALL** and **PUT BACK ALL** (with how many labels still wait). The run's record is read fresh from its folder when you press one, never from what the card last showed.

- **Expand** proposes the centre's neighbourhood: **3 to 5 pages** in all (a constant, `EXPAND_PAGES`, to go to 5–8 later), as parents, children or jumps. It searches the library first and links an existing page rather than making a second one. Children get for or against where the evidence takes a side; `when:` and `where:` are filled where known; an idea it can't source comes in as a hunch. If it finds fewer than 3 it can source, it adds what it found and says so. **10-minute limit.**
- **Ask** takes your question and answers it on the map: one **question page** (open) under the centre, titled with the question, and the answers under it as labelled, sourced children, For and Against where the evidence splits. If the record can't settle it, the question page's text says so, and why. **15-minute limit.**

**From the terminal:** `delve expand ID --start` and `delve ask ID QUESTION --start` (each with `--model NAME` if wanted) start a run through the window's own launch: the same folder, `request.json`, limits, refusals and 3 at once. They print the run and its folder and return; the run goes on after `delve` exits, and an open window shows it on its board. `delve runs RUN --wait` waits for it to end and prints its steps. Refused with `--dry-run` too, for an unknown page, and inside an agent run. Each start spends money at list price, so confirm before starting one.

**Runs from outside Delve:** a research agent launched from an external agent session gets a run too. The session opens it with `delve run start "TOPIC" [ID] --model MODEL`, which prints the run's number and an `export DELVE_AGENT_LOG=…` line; the agent puts that line in front of every `delve` command, so its pages, labels and `delve report` lines are the run's. The agent commits and pushes its own pages, then ends the run with `delve run finish RUN <<'EOF'` and its closing report. Its card says "Working outside Delve" while it's open, it counts toward the 3 at once, × on the card ends it (Delve can't reach the agent itself), and it shows as failed if left open past 6 hours. Delve never commits its files and writes no cost line for it. Its debrief, Keep all and Put back all work as for any run. `--started SECS` records a run after the fact.

**A debrief in the terminal:** `delve runs RUN --debrief` prints a finished run's debrief (Delve's own runs and outside ones, old runs with no `report.jsonl` too) in as few words as it can, to read from a terminal or a chat session without spending tokens. It uses the window's own `debrief`, so the grades are the same. One line per stop, numbered as the window steps through them (0 the answer, then the pages Strong, Weak, Follow up, then the fixes and what was left open): its number, title (cut), label word and how its sources were read as counts ("2 full, 1 summary"), with Follow up printed first. The closing answer is only counted. `--stop N` prints one stop in full (grade and why, the agent's note, its follow-ups and the page's source lines with their `(read: …)`), `--stop 0` the answer. Refused for an unknown or running run, a stop out of range, and inside an agent run. Confirming stays yours: in the window, or `delve confirm` typed in a terminal. Its second line counts the run's pages: "Pages: made 6, extended 11." (made: new pages; extended: pages that were there that it wrote, the centre it linked to included, from its `written.log`).

**Opposing saved notes in a finished run:** `delve runs RUN --debrief --counterevidence [--dir FOLDER]` prints a separate plain-text report from that finished run's own regular Markdown copies under `after/`, bounded by its `written.log`, plus any recorded source read levels in `report.jsonl`. It never loads live library pages, polls other runs, follows symlinks, loads plugins, opens referenced sources, or writes to disk. For each saved question it lists the title and id, its cruxes and `settles:` lines, For and Against counts, and each opposing note (explicit `against` links only, deduplicated per question while keeping every crux reference and off-crux opposition) with sanitized excerpts, omission marks, recorded read levels, and visible access gaps or missing copies. Delve reads the copies without the live library’s schema. Delve reports parsing errors, capitalized link keys and missing link targets. A side counts toward the parent question. If the link points the other way, Delve flags the side outside the question’s count and leaves the direction unchanged. If an unknown field such as `parent` contains `| for` or `| against`, Delve flags a possible link and leaves the field value out of the warning. Use `parents` on the evidence page or `children` on the question. Custom link words can be unreadable without the schema. A skipped link can leave either side undercounted. The passages come from saved notes. A fruitless or incomplete search stays open, and an `against` stance alone does not establish truth, strength, or a changed conclusion. Refused for running, unfinished, invalid or wrong-library runs, with `--stop`/`--steps`/`--wait` or unrelated flags, and for agents, logged external runs (`DELVE_AGENT_LOG`) and the Navigator.

**Claim edits in a finished run:** `delve runs RUN --debrief --claim-changes [--dir FOLDER]` is a second separate report through the same guarded snapshot (the same run checks, size bound, symlink refusal, text cleaning and callers refused). For each page its `written.log` names, it compares the first saved copy (`before/NAME.md`) with the last (`after/NAME.md`), and only for a readable claim at both ends under the same id. Each changed claim, in id order, shows the two titles, `when:` and `where:` of each copy ("(not recorded)" when missing), each copy's sources, then every change (up to 20 a page) as before and after words quoted from both copies with up to 12 shared words of context each side, word positions, and marks for insertions, removals and every omission. A bounded word diff finds the changes: past 256 word edits on one page it shows the one span between the shared start and end, marked not itemized. Not compared, and listed by id only: unchanged bodies (title, date, label or source edits only), spacing-only changes, edits hidden by terminal cleaning (such as a removed control character), new pages (`before/NAME.new`), pages marked as edited by someone else during the run (`before/NAME.gap`), other kinds, and unavailable copies with the reason. Copies the log doesn't name, live pages, other runs and original sources are never read. An edit is not a conflict: the report never says which copy is right, whether they disagree, or who made each edit.

**15 new pages per run, at most:** in a run (`DELVE_AGENT_LOG` set: Delve's own runs and outside ones), `delve add` and a `delve page` with `title:` refuse the 16th new page, counted from the run's `added` lines, and exit 1: "This run has made 15 new pages, the most a run may make. Extend an existing page instead (delve body / source / link), or list it as a followup in the report." Extending, linking, labelling and sourcing pages that are there stay unlimited, and outside a run nothing is capped (your own writes never are). One constant, `NEW_PAGES_PER_RUN` in `src/agents.rs`. Ask's and a `/` request's instructions say it, with "extend an existing page before making a new one", and so does `delve run start`; for Ask, extending means linking a page that's there or adding to one it made, since it still leaves other pages alone. Expand keeps its own 3 to 5. A page put back still counts: the cap is on what the run made. It's checked before each write, so two `delve add`s sent at the same moment can make one more.

**Hunt write limits (`RunMode::Hunt`):** a hunt run (15-minute limit, `mode: "hunt"` and `focus: ID` in its `request.json`, using Expand's lock) is held by Delve to its hunch and up to 5 new child pages under that hunch (`HUNT_NEW_PAGES`), plus later edits to those new pages. Every writing command (`delve page`, single writing commands, and `delve files add`) validates the run's `request.json` before writing; a missing, unreadable or broken `request.json` (or a hunt with no `focus`) refuses every library write, while valid legacy requests without `mode` still run as free requests.

- **On the hunch:** a hunt may change `kind` to `claim` or back to `hunch`, set its `agent:` label, add sources or re-tag an existing source's `(read: …)`, update cites on its existing links, edit link words with its own new pages (without making one a parent of the hunch), and append text below the existing body (the old text stays whole, trailing blank lines aside). It may not change the hunch's title, parents, `settles:`, `when:`, `where:`, `stops:`, subjects or `aka:` names, remove or reword existing sources, or confirm any label.
- **Links and files.** Each new page must stay under the hunch. A hunt can mention an already linked page in its text. If a `[[mention]]` would add a jump to another existing page outside the run, Delve refuses the whole edit. The same limit applies to explicit links in either direction and renames that would rewrite mentions on other pages. A hunt can list files but cannot add them, change the trash list or propose a merge.
- **Outside runs.** Delve checks the run request even when only `DELVE_AGENT_LOG` is set. A hunt cannot import citations with `ingest`, create an explainer or change its sheet. An ingest dry run can still preview the changes. Refused writes leave library files and the run log unchanged.
- **Unsuccessful searches (`delve looked "TEXT"`).** Works only inside a hunt run (with `DELVE_AGENT_LOG` alone or with `DELVE_AGENT`), and only while the hunt's target is still a hunch (refused outside a hunt, with empty text, or once the hunch is a claim). It flattens line breaks to spaces and appends `Looked Mon D YYYY: TEXT` (local day) as the last paragraph on the hunch, checking implicit `[[links]]` under the same hunt walls and logging through the same `written.log` and `before/`/`after/` copies. A second call in the same run replaces only that run's own `Looked` paragraph (including across midnight) while leaving earlier hunts' paragraphs above (even from the same day) and any text added below intact. If the hunch changed outside the run since its last write, has a `.gap` marker, or has ambiguous `Looked` lines in this run's suffix, Delve refuses without writing to the library or `written.log`. Keep all and Put back all handle both found and not-found hunts through the window's review machinery (`Put back all` restores the hunch byte for byte and archives new pages; `Keep all` confirms the agent's label on a found claim and accepts its new pages).

Each run's folder records its mode (and Ask's question) in `request.json`. From its copies Delve builds the run's **record**: the pages it made, the pages already there that it changed, the labels and links it set, and whether each file still stands as it left it ("This Expand added 4 pages, 3 labels waiting").

- **Keep all** confirms every label that run set that still waits (pages' own and links'; not an agent's DOCUMENTED on an exposure or inference link, which can't be confirmed and stays on the review list) and takes "from an agent" off the pages it made. It's on the card while anything of the run still waits, whether or not its files stand as it left them (K on an Ask's question page confirms the links in its claims' files, while their own labels may still wait).
- **Put back all** archives the pages it made and puts each page it changed back as it was before the run, which takes its links and labels out with it. It's on the card while a file the run wrote stands as it left it.
- Both are one Ctrl+Z, and both leave alone any page changed since the run (by you, a sync, another agent), or changed by someone else in the middle of the run, and say which. Keep all still keeps a page whose only change since is keeping (your K, a confirm). Put back also keeps a page it made that a page staying now links to, so nothing is left linking to nothing. Long pages and the README are never written.
- Both are yours, in the window only (on the run's card, like accepting and archiving): refused while the run is still going, and `delve keep` / `delve putback` on the command line say to open Delve, so no agent or script can do them for you.

### The Navigator (Ctrl+J)

A chat about the page you're on. **Ctrl+J** opens it in the notes' place (the page's title stays above it); Ctrl+J again closes it and the notes come back. Each open starts a fresh chat. Ask "what's under this?", "where do these two disagree?", "take me to the Vatican II claim".

- **It knows where you are:** each message goes with the page in the centre, its trail up to Library, the pages around it and the selected one.
- **It writes nothing, and starts nothing.** It reads the library only (no web). When it asks to move the map, Delve does it with the usual motions: GO zooms in like a click (Backspace comes back), SELECT glides the selection, FIND opens Find with its words. A move to a page that isn't there, or a selection that isn't on the map, moves nothing and says so in the chat, as Delve's own line (with a bar before it).
- **A run it proposes** is a card, never a start. A reply line `EXPAND id` or `ASK id "question"` is taken out of the text like the moves (it isn't one, and doesn't count toward the 3) and becomes a card under the reply: the kind ("EXPAND · PROPOSED BY SONNET 5.5"), the page or the question, what the run does, its model (the Expand or `?` box's pick, "ON OPUS 5.5 · PAID"), the likely cost (the median of past runs of that kind on that model in the cost ledger and run folders, "likely about $0.62, median of 12 Expand runs"; under 3 runs, "no cost history for this model yet") and how many runs are going. One run per reply: any after the first is refused in words ("One run per reply; skipped: …"), as is an id that isn't a page ("No page called '…'; no run proposed") and an ASK with no question in quotes. **Ctrl+Y** starts the live card through the same start as the boxes' Enter (the LOCAL refusal and the 3 at once included); a card not fully in view is scrolled back by the first Ctrl+Y, and the next starts it. Only the newest card is live; sending another message ends it ("NOT STARTED · you sent another message"). At 3 of 3 running it says NO CORE FREE and Ctrl+Y refuses in words. Started, it names its run.
- **Delve checks a question first.** A message that ends in "?" or starts with what, who, when, where, why, how, is, are, do, does, did, can or has is scored against the meaning index (`delve index`) by a local Ollama, off the window's thread, while the model is already answering. Under 0.55 a line "DELVE · BEFORE THE MODEL: The library has nothing on this (closest: …)." goes above the reply, with an Ask card offered by Delve under the library's root. With Ollama off or no index, the line says "Couldn't check the library: …" and nothing is offered. The model answers either way; the check never writes, and never builds the index.
- **The model** shows on the pane's chip (Sonnet unless you pick another). Click it for the list, or Ctrl+M for the next one. Every backend is listed; the ones that can't be picked are greyed with why: "not signed in: codex login", "not proved yet", "closed: web search can't be turned off". A swap puts a line in the chat ("Now talking to …") and the next message goes to the new model with the whole chat. No swap while a reply is coming.
- **A reply** streams in as it comes. While it's on its way a still line says so ("Sonnet 5.5 is reading… delve show …"), with × STOP; Esc stops it too, keeps what came and says "Stopped." Closing the chat stops it as well. Errors are Delve's own line, in words.
- **Keys while it's open:** typing goes to its box at the bottom (dictation too), Enter sends, Backspace edits the box, Page Up/Down and the wheel scroll the chat (newest at the bottom). Arrows still move on the map, Alt+← goes back, and Ctrl keys work as usual; Enter with nothing typed opens the selection. Delete does nothing while it's open, so a slip never unlinks.
- **Esc steps back:** it stops a reply on its way, then clears a text selection, then clears the box, then closes the chat. An empty chat closes on that Esc; a chat with something said in it asks first (Just changed: "Esc again closes the chat; it isn't kept") and the next Esc closes it. Any other key, or a mouse press anywhere but the Esc cap, in between cancels the ask; so does its Just changed line going (after about 6 s, or when another message replaces it), and the next Esc then asks again. A held Esc only asks. Two clicks on the bar's Esc cap close it, as two Escs do. With a debrief loaded, Esc on an empty box gives the keys back to the debrief instead (below).
- **With a debrief loaded** (R in the debrief): Delve's line says "Loaded the debrief of … (N stops); now at stop K: …", the head says DEBRIEF LOADED, and the box says "Reply about the debrief". Each message then carries the run's request, its answer (cut at 6,000 characters), its stops and the one you're at, as well as the page. Each stop you step to adds a line ("Now at stop 3: Weak · Faith and awareness"). Keys:
  - **Enter** asks the Navigator, as always (read only; it still writes nothing).
  - **Shift+Enter** sends the message as a new `/` run instead, on Opus like `/`, carrying the earlier run: its request, its answer (cut at 12,000 characters), then your reply. Its `request.json` has `"reply_to": "<run>"`. Delve's line says "Sent as a / run …"; its card shows on the board like any run, counts in the 3 at once and gets its own debrief. Without a loaded debrief Shift+Enter refuses in words and keeps the text.
  - **Esc** with an empty box gives the keys back to the debrief (←→, K, D, Q work again); R or a click in the chat gives them back to the chat. While the debrief has the keys the box shows "R in the debrief, or a click here, types here" and no caret.
  - Closing the debrief keeps the chat and what it was told; no stop lines after that.
- **Cost:** every message is one call on that model's login; a Shift+Enter run is a `/` run. The head shows the chat's estimated cost so far (Settings' Cost row; below).
- The sign-in checks run once when Delve opens (off the window's thread), and again when a model list opens if they're older than a minute.

### Sync between machines

A library can be its own Git repository with any configured upstream remote; the repo's top is the library folder. While the window is open, Delve keeps it in step on its own:

- A minute after your last change it commits the pages it changed ("Delve: Added …"), pulls, and pushes. Just changed says "Synced"; the sync pad on the board shows changes waiting, sending, or a problem.
- It pulls when it opens and every three minutes; what comes in shows up within two seconds.
- Closing the window commits and pushes anything still waiting. If that fails, a notification names the files left uncommitted.
- It only commits files Delve wrote, never other work in progress in the repo, and never stashes it. (If another program has unsaved edits in the same thought file, they go into Delve's commit with it.)
- It pulls before committing where it can, so the machines rarely both have new commits. When they do, it waits until other work here is committed, then replays its commits on top.
- If a pull would land on a file you've changed and not committed, or both machines changed the same lines, it stops and says so under Just changed. Nothing is lost; commit the file, or run `git pull` to merge by hand.
- Offline (Tailscale off), changes stay committed on this machine and go out on the next try.
- It never asks for a password: the ssh key must be unlocked (ssh-agent) for push and pull to work.
- **Files** (`src/files_sync.rs`): git ignores `files/`, so after each pull, and again after each push (or when there was nothing to push), Delve runs `rsync -a --update --exclude=.*` with a folder beside the remote's bare repo (`host:git/library.git` → `host:git/library.files/`, made over ssh if it isn't there): first from it, then to it. Never `--delete`. Taking a file out reaches every machine through the trash list, `files-gone.txt` (git carries it; `delve files trash` and `rename` put the name that went on it): both rsync directions leave its names out (`--exclude=/NAME`, and the remote's `.trash/`); after the git pull, a listed name still in this machine's `files/` goes to the system trash; and after the push, one still in the remote's folder moves into that folder's `.trash/`, in one ssh call. Only when the library keeps files (its `files/` is there, or its `.gitignore` names it) and the remote is over ssh (`host:path` or `ssh://`); with another remote (https, a local folder) Just changed says "files don't sync with this remote" once, and without rsync, "files don't sync: rsync isn't installed". An rsync failure is a sync problem in words, like a failed push, and never stops the git part.
- Off when the folder isn't in a git repo with somewhere to push (a scratch copy), or with `DELVE_SYNC=off`. `delve` commands run by hand or by other agents (an outside agent session) don't sync on their own; that session commits them.

### Importing Markdown notes (`delve import`)

```sh
delve import SRC [DEST] [--dry-run] [--no-git]
```

Makes a new library in DEST from a folder of Markdown notes: an Obsidian vault, a Logseq or plain notes folder. DEST defaults to SRC's name with `-delve`, beside SRC. It starts as `delve init` does (`pages/`, `README.md`, `FORMAT.md`, the starter page, `git init` unless `--no-git`), refuses a DEST that already holds a library or sits inside SRC, and a SRC it can't read (before writing anything), and never writes to SRC. `--dry-run` prints the same report and writes nothing. The work is `delve::import::import` (`src/import.rs`), which the welcome screen's Import uses too. User-only: agents and the Navigator can't run it.

What maps to what:

- Each `.md` file is one page. Its title is the frontmatter `title:`, else the file name without `.md`. Ids come from the title as `delve add` makes them, with `-2`, `-3` on a clash, so two notes with one title in different folders get two pages.
- Each folder with notes in it is a page titled by the folder's name, a child of its parent folder's page; top-level notes and folders are children of `library`. A note named like its folder (`Projects/Projects.md`) is that folder's page, with the note's text.
- `[[Note]]`, `[[Note|shown text]]`, `[[Note#Heading]]` and `[[Folder/Note]]` to an imported note become `[[Note]]` (or the page's id, when the name would mean another page in Delve) and a jump, as `delve body` links them: not to itself, not to a page it's already linked to, one jump per pair. A link finds its note as Obsidian does: by path, else by file name (the shallowest), else by title. One that names no note stays as written; scan lists it as naming nothing.
- `tags:` (a list, or one string split at spaces or commas) become `subjects:`, lowercased and slugged (`#` dropped). `#tag` in the text stays text.
- In a Logseq graph (SRC has `logseq/config.edn`), a page's first lines, `title:: …` and `tags:: a, [[b c]]` (split at commas only), count as its frontmatter; its other `key::` lines there are counted like other frontmatter keys. The `logseq/` folder itself (backups and settings) is skipped and named in the report. Outside a Logseq graph, `key:: value` lines are the note's text.
- The pages carry no label, no `from: agent` and no `agent:` mark: they're your own notes.

Attachments: a file in SRC that isn't Markdown and that a note embeds (`![[pic.png]]`, found by its path in SRC or its file name, the one in the note's own folder first, else the shallowest) is copied into the new library's flat `files/` folder, and the embed stays `![[pic.png]]`. Names are given in the order notes embed them: a second file with a name already given gets `-2`, `-3` before its extension, and its embeds are rewritten to match. Obsidian's sized and part embeds (`![[a.png|300]]`, `![[doc.pdf#page=3]]`) are written plain (`![[a.png]]`, `![[doc.pdf]]`), since Delve reads everything inside the brackets as the name. The report says how many files were copied and how many embeds were written plain.

What's left out, and counted in the report: every other frontmatter key (by name: `aliases`, `created`, `cssclass` …), the shown texts and headings dropped from links, `![[...]]` embeds naming no file in SRC (a note, or nothing: left in the text as inline code, so scan passes them), files no note embeds, hidden folders (`.obsidian`, `.trash`, `.git`), symlinks and a note that isn't UTF-8 (both named). A `[[#Heading]]` to a heading on its own page stays as written and is listed with the missing links, since scan names it too. A folder with no notes in it makes no page. Not imported at all: Obsidian canvases, Dataview queries, block references (`[[Note#^id]]` keeps only the note) and Logseq's block properties. Merging into an existing library isn't done: DEST must be new.

### Ingesting citations (`delve ingest`)

```sh
delve ingest refs.bib --dry-run                    # what it would make and skip; writes nothing
delve ingest refs.bib --under reading-list         # every new page a child of reading-list
delve ingest zotero-export.ris --json              # {created, skipped, warnings}: ids, titles, file names
delve ingest 10.1038/s41586-020-2649-2             # also doi:..., https://doi.org/..., http://dx.doi.org/...
delve ingest 978-0-262-63006-1                     # an ISBN-10 or -13, hyphens or not, or isbn:...
```

Adds one `kind: work` page per entry to the library (`--dir`, or the default one). The work is `delve::ingest` (`src/ingest.rs` and `src/ingest/`). User-only: agents and the Navigator can't run it. The window does the same for `.bib` and `.ris` files dropped on a page, or picked with the Command Palette's **Import references (.bib, .ris)**, under that page and as one `Ctrl+Z` (`ingest::gather`, then `ingest::write_records`). The window's add box (`Ctrl+N`) looks up a DOI or ISBN the same way, off the window's thread, and writes the work in the box's role (`ingest::lookup_target` offers its LOOK UP row).

- **What it reads.** A `.bib` file (BibTeX: `@article`, `@book`, `@inproceedings` and the rest, any case, `{...}` nested, `"..."`, bare numbers, `@string` macros and `#` joins; `@comment` and `@preamble` skipped; LaTeX accents and `\&`, `--`, `~` made plain text). A `.ris` file (`TY  - ` to `ER  - ` records; `\r\n`, a byte-order mark and wrapped lines are fine). Another existing file is read as RIS when a line is a `TY` tag, else as BibTeX. Both run offline. A DOI is looked up at doi.org as CSL-JSON, an ISBN (its check digit checked first) at Open Library, its authors' names fetched when needed, both through the system `curl` (15 s at most, 2 MiB at most). Under LOCAL (the setting, or `DELVE_LOCAL`) a DOI or ISBN is refused before any network call; files still import.
- **What it writes.** Only `FORMAT.md`'s fields: `title`, `kind: work`, `when` (the year), `format` (`book` for books and chapters; `paper` for articles, proceedings, theses and reports; `video`, `podcast`; otherwise `article`), `by` (the authors, "First Last", comma-separated; the editors when there are none), `link` (`https://doi.org/DOI` when there's a DOI, else the entry's URL; an ISBN's is its Open Library page), `file` and `parents` (`--under ID`, else the library's Home). The venue (journal, proceedings or publisher), the ISBN (or ISSN) and the abstract go in the page's text. The pages carry no label and no agent mark.
- **PDFs.** The first local PDF an entry names (BibTeX's `file` field, plain or Zotero's and JabRef's `desc:path:mime`; RIS's `L1` or `FILE`), relative to the export's folder or absolute, is copied into `files/` as `delve files add` copies (never moved) and named on the page's `file:` line; a name on the trash list (`files-gone.txt`) comes off it, and the report says to commit the list, or other machines keep trashing the file. A PDF that isn't there is a warning in the report, and that page gets no `file:` line.
- **Duplicates.** An entry whose DOI a work page's `link:` already has (any case, any resolver prefix), or whose title (case and punctuation aside) and year a work page already has, is skipped and reported with that page's id; nothing already in the library is changed. Two alike in one export make one page.
- **Refusals.** `--under` naming no page, an empty or unreadable export (no entries, no records), a missing file, a target that's none of the four, and an ISBN of the wrong length or check digit all fail in words before anything is written.

### Reading a web page (`delve web`)

```sh
delve web https://example.org/an-article    # the article as Markdown
delve web lippmann-public-opinion           # a work page's link: line
delve web https://example.org/a --json      # {url, final_url, status, kind, title, byline, site, words, bytes, content_type, markdown, full_text}
```

Fetches one web page and prints its article as Markdown: a `# title` line, a `byline · site · N words` line (empty parts left out), a blank line, then the article with the site's menus, footer and scripts taken out and its links made absolute. The work is `delve::web` (`src/web.rs`): the fetch, then the page sorted into a kind, then the article pulled out by `dom_smoothie` (a port of Firefox's Readability). Nothing is kept: every run fetches again, and nothing is written to the library or anywhere else.

- **The kinds.** `article` (an HTML page with 100 words or more in its article), `thin` (fewer: most often a page that builds its text with scripts, which the reader doesn't run), `blocked` (HTTP 403, 429 or 503, or a short page naming a robot check: Cloudflare's, a captcha), `dead` (HTTP 404 or 410, "the site has no page here"; another HTTP error is `dead` too, with its status), `pdf` (by its content type or its first bytes; one over 5 MiB by its headers alone, with `bytes` 0), `text` (plain text, printed as it came) and `other` (anything else, a picture say). Every kind but `article` and `text` prints one line saying what came back, and exits 0. Anything over 5 MiB that isn't a PDF, or a site that doesn't answer, is an error.
- **What it reads.** A URL (`http://` or `https://` only: anything else is refused with Ctrl+Shift+W's words, before any fetch), or a page id, which reads that work's `link:`. An id the library hasn't gets `delve show`'s words; a work with no link says so.
- **archive.org items.** An item's own page is a viewer built by scripts, so a link to one (`archive.org/details/ID`, with or without a page or a query after it) reads as the item's full-text file instead: the first file ending `_djvu.txt` that its metadata lists. It's a `text` page with the item's title, `archive.org full text` in the line under it, and `full_text` true in `--json` (false for every other page). An item with no such file, one that can't be fetched (a lend-only book's), or one over 5 MiB reads as its own page.
- **What it sends where.** The page's own address, to its own site, through the system `curl`: redirects followed (to web addresses only), 20 s at most (8 to connect), 5 MiB at most, with an `Accept` header for HTML and text and Delve's `User-Agent`. When the answer is over 5 MiB, the same address is asked once more for its headers only, to learn whether it's a PDF. For an archive.org item, its id goes to archive.org's metadata address and its file's name to the download address. Nothing else leaves the machine. Under LOCAL (the setting, or `DELVE_LOCAL`) it's refused before any network call.
- **Who may run it.** You, and a research agent in its own research folder (no `--dir`). The Navigator can't: it only reads the library.

## For agents and scripts

```sh
delve scan [--json]              # every page (kind, label, marks), and any problems (bad frontmatter, links to nothing, a label on a hunch…)
#   its last line also counts weak reads (DOCUMENTED, no source read full, excerpts or abstract): warnings, not problems
delve scan --weak                # the weak reads instead of the pages: confirmed or agent, how its sources were read ("2 untagged, 1 summary")
delve scan --warnings            # the other warnings instead of the pages, one line each: kind, page, other page, the text.
#   A when: Delve can't read, an influence link with an undated or unreadable end or no how-it's-known word, a via word
#   not in the six, pushed with no source number, both pushed and pulled, those words on a link that isn't an influence,
#   a tie's, served line's or contact link's when it can't read (unreadable-tie-when), when on a link that isn't funds, steers,
#   served or a contact link (when-not-tie),
#   a group page with no where: (group-no-where), a person page with no when: (person-no-when),
#   as ROLE on a link that isn't served (role-not-served), an authored work whose by: names none of the person's
#   names (authored-by-other), an authored work or position dated before the person's birth (authored-before-birth),
#   a page under a crux with no for or against link to the crux's question (crux-no-side, naming the page, the crux and
#   the question), a settles: line on a page that is neither a question's crux nor a hunch (settles-not-crux), a hunch
#   with no settles: line (hunch-no-settles, naming the page), a file: or ![[name]] naming no file in files/ on this
#   machine, or a files-web.txt line whose copy isn't there (file-missing, naming the page or files-web.txt, and the name),
#   a file in files/ no page names, with no highlights and no link's kept copy (file-unlinked), files/ that git
#   doesn't ignore (files-not-ignored), a line in a highlights/ file that isn't - p. LABEL (N): QUOTE or - p. N: QUOTE
#   (highlight-unreadable, naming the file and the line number), a highlights file whose PDF isn't in files/ on this
#   machine (highlight-file-missing), anything else in highlights/ (highlight-not-a-file),
#   and a library FORMAT.md that isn't Delve's (copy Delve's in). Counted by kind on scan's last line; --json has them as "warnings" (kind, page, other, text). They don't fail the scan.
#   Problems do: an influence link that runs backward in time, DOCUMENTED on an exposure or inference link, and funds or
#   steers with no source number, with a page that isn't a group at either end, or with influence, for or against;
#   served or authored with no source number, on a jump, with the wrong kind at an end (served: a group above a person;
#   authored: a person above a work or position), or with influence, for, against or another tie word; a contact word
#   (taught, worked-with, related) on a parent or child link, with no source number, with a page that isn't a person at
#   either end, or with influence, for, against, a tie word or a second contact word; `worked with` as two words;
#   crux on a jump, with for, against or a label (on either side's line), with another link word, or with an end that
#   isn't a question; a file: or ![[ ]] name that can't be a file in files/ (a / or \, a leading ., or more than 200 bytes);
#   and a files-web.txt line that names no kept copy (no tab, a link that isn't http or https, or such a name), by its number.
#   Warning kinds: unreadable-when, undated-end, unreadable-end, no-known, unknown-via, pushed-no-source, not-influence, pushed-and-pulled, format-copy, stops-not-root, group-no-where, unreadable-tie-when, when-not-tie, person-no-when, role-not-served, authored-by-other, authored-before-birth, crux-no-side, settles-not-crux, hunch-no-settles, file-missing, file-unlinked, files-not-ignored, highlight-unreadable, highlight-file-missing, highlight-not-a-file, multiple-homes.
delve scan --places              # the pages by place (where:): a group a place, its page count, each page's id, title and where: as written, then the totals
#   Only two spellings are put together: Washington, D.C. under Washington, DC, and UK under United Kingdom. Every other where:
#   is its own group, exactly as written: no case folding, splitting or guessing, and an unknown or regional place stays listed.
#   Control and direction characters in page data show as \u{..} escapes (a \ as \\), never cut. Plain text only: not with
#   --json, --weak or --warnings, and nothing but --dir beside it. Reads only; a problem still fails it, as scan.
delve home [ID] [--json]         # show the library's Home page (or legacy README root), or set ID as Home (user-only; refused under DELVE_AGENT)
delve find "secret societies" [--limit N] [--json]   # the best matches (10), each with its id, kind and why: title (every word
#   inside it), plural, typo (a letter off from 5 letters, two from 8), id or subject, then aka NAME (an aka: name matched the same way); case, accents, punctuation and small
#   words (the, a, of) don't count. "close": its whole title is the text that way (typos only in words of 8+ letters), a likely duplicate. Reads only.
#   Agents run it before every delve add, and link to a match instead of making a new page. Ctrl+K and Ctrl+N use the same matching, aka: names included (the phone's "Link it here" too). A close match is never cut by --limit.
delve find --dupes [--json]      # pairs of pages whose titles say the same thing under those rules, for you to merge by hand
delve roots [ID] [--json]        # ID's influence roots, from the lineage view's own code (a hub's whole cluster on a hub), oldest first:
#   id · date as written (or "no date") · short title · its stops: reason or "(no stops: line)", then "8 roots, 6 with a reason".
#   No ID: every hub's, each under a heading, then a total line; run it for root counts and examples. Where L refuses
#   (no influence link, no cluster), prints why and exits 1. --json: {page, roots: [{id, title, when, stops}]}, a list per hub with no ID. Reads only.
delve web URL|ID [--json]        # a web page (or a work's link:) as Markdown, or one line on what came back (thin, blocked, dead, pdf, other).
#   Fetches through curl; refused under LOCAL; keeps nothing. Agents may, in their own folder; the Navigator can't.
# Search by meaning: pages close in meaning even when they share no words, through a local Ollama (Delve is only its client).
#   Setup: install Ollama (on Arch, the ollama or ollama-cuda package), start it, then `ollama pull bge-m3`. Only a loopback
#   http:// endpoint is used: http://127.0.0.1:11434, or the endpoint of the first [models.<id>] kind = "ollama" entry in
#   config.toml; any other is refused in words, so no page text leaves the machine. Ollama down or the model not pulled
#   each get one sentence with the fix.
#   What gets a vector: every page but a list page. A short page is one piece (its title, then its text, without sources;
#   a link keeps only its words); a long note one piece per ## section, the title first in each. A page scores against
#   another by its best piece against the other's (cosine).
#   The index: $XDG_STATE_HOME/delve/index/<library key>/<model>.idx (the key a short hash of the library's path, so two
#   libraries never mix), never in the library, rebuilt from the pages at any time. One line of JSON (format version,
#   model, dimensions, library path, build time, and each piece's page, place, heading and text hash), then the vectors as
#   little-endian f32 in the pieces' order. Written to a temporary file and renamed; a file of another version, another
#   model or the wrong size is ignored and rebuilt, and the command says so. Only pieces whose text changed, and new
#   pages, are embedded again; gone pages' pieces are dropped.
delve index [--model NAME] [--rebuild] [--json]   # brings the index up to date: "Indexed 1,499 pages (1,668 pieces) with
#   bge-m3: 3 new, 1 changed, 0 gone (0.4 s)." Progress on stderr every 100 pieces. No --model: the model the library's
#   index was last built with, else bge-m3. --rebuild embeds everything again. Refused under DELVE_READ_ONLY.
#   About 25 s for 1,500 pages with bge-m3 on a GPU, under 50 MB of memory.
delve near ID [--limit N] [--model NAME] [--json]  # the N (10; 1 to 100) pages closest in meaning to ID, best first:
#   score · title [id] label, and "(section: HEADING)" for a long note's matching section. Never ID itself, a list page or a
#   page marked to merge into ID. It updates the index first when pages changed; with Ollama down, or under
#   DELVE_READ_ONLY, it reads the saved index as it is and says on one line how many pages changed since it was built.
#   No index yet: "No meaning index for this library yet: run `delve index`." ID a list page, or not in the saved index
#   (added since, and the index can't be updated): it says so in one sentence instead of an empty list.
delve dupes --meaning [--model NAME] [--json]      # pairs of short pages that say the same thing in other words (not long,
#   list, root or topic pages, which merge: rules out), at or over 0.86 (set for bge-m3), best first, in delve dupes's
#   keep / drop words and keep rule, with the score ("meaning 0.91"), and "also in delve dupes" on a pair it lists too.
#   It updates the index first, as near does. delve dupes without --meaning doesn't change.
delve query QUESTION [--chat MODEL] [--limit N] [--no-check] [--json]   # answers QUESTION (quoted, or as plain words) from the library
#   through a local chat model on the same loopback Ollama, so no page text leaves the machine. It embeds the question,
#   takes the N (8; 1 to 20) closest pages (each by its best piece; never a list page or the root; a long note as its best
#   section), and when the best scores under 0.55 (set for bge-m3) prints, without asking any model:
#   "The library has nothing on this (closest: TITLE (ID), 0.47)." and "Ask it as a research run: delve ask library
#   "QUESTION" --start" (it never starts one). Otherwise the model gets rules (answer only from these pages, end each
#   sentence with its [page-id], say so when they don't answer, give both sides) and the pages, best first, as "[id] title
#   · label" and their text, cut to fit an 8,192-token context (a cut says so). Delve then checks the answer, sentence by
#   sentence: a cite of a page sent is fine; "[ID: not among the pages found]" is a library page the model wasn't given,
#   "[ID: no such page]" an id with no page, and "(the model's own words)" a sentence with no cite. Then Sources (each
#   cited page once: title [id] · its label as delve show says it, "label: DOCUMENTED" or "label: agent says
#   DOCUMENTED (model)", or "no label"), and Sides (from the map, not the model): for each question with sides that a
#   found page is, or is linked for or against, its For and Against pages among those found, with their labels, and how
#   many more each side has in the library. Last, the pages sent with their scores and the time taken. The first stderr
#   line says what it's doing. --chat names the model (default qwen3.5:9b; tried with qwen3.5:9b, gemma4:e4b,
#   llama3.1:8b and ministral-3:8b); Ollama down, or the chat model not pulled, each get one sentence with the fix. It
#   writes only the index (updated first, as near does); under DELVE_READ_ONLY it answers from the saved index. Nothing
#   is saved: each query asks afresh.
#   Then each claim is checked against each note it cites, one call per cite, by qwen3.5:9b on the same Ollama whatever
#   --chat names (3 to 9 s a cite; --no-check skips it). The model splits the claim into its facts and copies the note's
#   words on each; Delve looks for those words in the text the answering model was given and works out the finding, on a
#   line under the sentence with the note's title, id and label:
#     BACKED: every fact is stated, in words found in the note (printed under it)
#     PARTLY BACKED: some are; "not found:" names the others
#     MAY CONFLICT, read it: the model thinks the note goes against a fact; the note's words on it are printed
#     NOT FOUND, read it: the model found nothing on it either way, or gave words that aren't in the note
#     NOTE UNAVAILABLE: no such page, or not among the pages found
#     NOT CHECKED: the checking model was down, not pulled or unreadable, the cite is past the 12th, or the sentence is
#       only a cite; the reason follows
#   A quote must be one unbroken run of three words or more, never cut inside a word or a number; case, line ends, quote
#   marks and emphasis don't matter. One that isn't in the note never counts. Two cites get two findings, and when no
#   note backs the claim alone but at least two back part, "Each note backs part of this: read them together." (or, when
#   another cite backs none of it, "[a] and [b] each back part of this")
#   What a finding does and doesn't prove: it compares the claim with a "library note, not the original source", so BACKED
#   means the note says it, not that it's true (a note labelled FALSE can back a claim: read the label beside the
#   finding), and the line gives how the note's own sources were read. A long note was read as the one section named, and
#   a cut one only up to the cut. BACKED is the finding to lean on: checked by hand on answers to 21 real questions, 34 of
#   36 were right. The other two that say "read it" mean just that. 11 of 12 MAY CONFLICT were false alarms, mostly
#   over words that agree with the claim, and 11 of 19 NOT FOUND were in the note after all. The model is also the one
#   that answers by default, so the two can share a blind spot. Nothing is saved or changed.
#   --json: {question, dir, model, chat, nothing, closest: {id, title, score} or null, ask: the delve ask line or null,
#   pages: [{id, title, label, score, heading}], answer: the model's text or null, sentences: [{text, cites: [{id,
#   mark: sent | not_sent | no_page}], own_words}], sources: [{id, title, label, label_by_agent, words}], sides:
#   [{question, title, for: [source], against: [source], more_for, more_against}], note, seconds (the answer's), checked:
#   true when at least one claim was read beside its note, check_model and check_seconds (null with --no-check, or when
#   nothing was close), findings: [{sentence: its place in sentences, from 0, id, finding: backed | partly_backed |
#   may_conflict | not_found | note_unavailable | not_checked, reason or null, parts: [{part, says: stated |
#   opposite | not stated (the model's answer, or not stated when its quote isn't in the note), quote: the note's own
#   words or null}], note: source or null, reached, sources_read, section, cut: characters not read}], read_together:
#   [places in sentences]}.
delve theme check FILE [--out PNG]   # a theme file's problems and failing contrast pairs, and its swatch sheet; exits 0 only when clean
delve shot out.png --theme FILE|NAME # draws in that theme (a file, or a built-in's name); --saved also reads ~/.config/delve/themes
delve cost                       # Delve's estimated model cost today, this week and this month, by model; reads only
delve shot out.png --set cost=on # cost figures in a shot, from the ledger under $XDG_STATE_HOME (point it at a made-up one); shots show none otherwise
delve shot out.png --state-dir DIR # the state (cost ledger, agent runs, kept settings) read from DIR, as XDG_STATE_HOME=DIR would
delve shot out.png --dir examples/sample-digital-gardens --focus digital-gardens --set style=living-garden --garden-copper --size 1440x900   # the Copper Herbarium trial: ginkgo fans on copper stems in place of Early Growth, for that shot only (requires --features shot-harness; bin/shots takes it as garden-copper-*)
delve shot --batch < SHOTS       # many shots in one process: each shot's arguments NUL-ended, an empty one after each shot (requires --features shot-harness)
delve show macy-conferences      # a page, its fields (kind, aka, subjects, when, where, stops, settles, link words) and its neighbours, as text; on a question, a SIDES block too (the same-standard plate, CHECK, each crux's pages by side; `--json` adds `sides`)
#   On a group that funds a group which funds it back, a last "funding both ways" section: each pair by the other group's id,
#   then each direction (funder funds funded, this page's first) with one line per record: the page that wrote it, its valid
#   source numbers, its when or "no date", its label or "no label" (an agent's with its model, or "no model named"), and
#   "also steers". Only a sourced funds line on a parent or child link between two groups counts (not steers alone, a jump,
#   a page itself, a missing page, or a line scan says can't be a tie). Records from different pages stay separate. Identical
#   funding details on the same page appear once. Delve makes no judgment. The map above still lists the other
#   group once, as a parent. Page data shows control and direction characters as \u{..} escapes. A reader's text only: not
#   --json, nor under DELVE_AGENT, DELVE_AGENT_LOG or DELVE_READ_ONLY. Reads only.
#   --json: the page as the phone's API gives it (its fields, settles, each link's words, crux: true on a crux link)
delve context ferry [--tokens N] # a page and the claims and open questions linked to it directly, cut to N estimated tokens (2000)
#   The estimate is ceil(UTF-8 bytes / 3) of everything printed, the last newline included; no tokenizer. Sections: FOCUS, FOR,
#   AGAINST, LINKED, NO SINGLE STANCE (no stance, or records that disagree) and OPEN QUESTIONS, each page once by id. A side
#   comes only from a for or against line on a child link from the focus: a stance on a link from a parent down to the
#   focus is said as the focus's ("the focus is for it"), never turned round, and nothing is read from text. Each page: title [id], kind, state,
#   label (an agent's with its model), from an agent, a link line per record (which page wrote it, the sources of that page
#   it cites), a text of at most 240 bytes and its own numbered sources with their read: tags. The focus goes first, then the
#   shortest page on each side and of an open question, then the other pages, texts and sources a round at a time; a source
#   is whole or left out. "Left out to fit" counts pages left out, then the listed pages' sources, texts left out and texts
#   shortened; a heading counts its pages ("FOR (1 of 4)" when some are left out). The last line gives the estimate and
#   the limit. Too small a budget, extra or repeated flags, --json, a missing page or a library scan finds problems in fail
#   with nothing on stdout. Page data shows control and direction characters as \u{..} escapes. A person's preview: refused
#   under DELVE_AGENT, DELVE_AGENT_LOG or DELVE_READ_ONLY (even empty) before the library is read. Reads only.
delve relies ledger                # what relies on a page: every page whose for or against evidence leads back to it, hop by hop
#   P relies on X when P has a child link down to X with for or against. Followed upward, breadth first, each page once,
#   cycle-safe; the asked page is never listed. Never followed: a jump, a child link with no stance, an influence, funds,
#   steers, served, authored or contact tie; a stance is never turned round or read from text. The asked page comes first
#   (ASKED), then 1 HOP, 2 HOPS, ... by id. Each page: title [id], kind, state, label (an agent's with its model), its
#   shortest chain (ties to the smaller id) as "hop N: [evidence] is for|against [page]" with each record's link label, the
#   page that wrote it and the sources it cites; "its other evidence pages that lead back" (those one link below it that reach
#   the asked page without passing through it; a fork further down isn't counted); "other support" (its for-lines whose
#   evidence is neither the asked page nor listed). A link written on both pages is one link, and a pair either page's line
#   calls an influence or a tie is never evidence: its for-line isn't counted as support, nor is a for that another line on
#   the same link calls against (no single stance), and the "other support" line says how many were left out.
#   "Not followed" counts the asked page's other links by kind; "Totals" gives pages listed, the deepest hop and links not
#   followed. Nothing relying on it is said in one line, exit 0. Extra or repeated flags, --json, a missing page or a
#   library scan finds problems in fail with nothing on stdout; page data shows control and direction characters as \u{..}
#   escapes. A person's command: refused under DELVE_AGENT, DELVE_AGENT_LOG or DELVE_READ_ONLY (even empty) before the
#   library is read. Flags nothing; reads only.
delve shot out.png --focus macy-conferences [--select children:2] [--find mac]
delve shot out.png --from library --focus topic-faith --at 60    # the zoom in, 60 ms in (--out: zooming back out of it)
delve shot out.png --focus topic-faith --ask "Who first said this?"   # the ? box (--agent TEXT: the / box)
delve shot out.png --focus topic-faith --expand [--pick]             # the Expand box; --pick: its model list open (with --ask too)
delve shot out.png --focus topic-faith --chat reply                   # the Navigator chat, made up (nothing is called):
#   empty, picker (the model list), streaming (a reply on its way), reply (its GO played: the map moved),
#   swap (a swap line), refused (moves refused in words), error
# Shots never call a model; their sign-ins are made up (Claude ready, Codex not signed in, Gemini closed, Grok not proved).
delve shot out.png --card expand-running --card ask-done           # made-up cards on the board (expand, ask or agent; running or done), nothing run
delve shot out.png --focus abramson-gave-fremont-smith-and-bateson-their-first-lsd --notes-keys link   # the notes with the keys (Tab):
#   link (the first link outlined), source (the first source), source-lit (a source after Enter),
#   web (the first ↗ web at a source line's end), copy (the first ↗ copy)
delve shot out.png --focus topic-faith --deck --pointer cap:Ctrl+L   # the full key deck open (the Keys button), not the map's slim bar
delve shot out.png --focus topic-faith --answer agent   # a debrief open at its answer (made up): agent, expand or failed
delve shot out.png --focus topic-faith --runs open      # made-up runs: open (the run log, Ctrl+H) or board (the DONE row only)
delve shot out.png --focus topic-faith --debrief weak   # a made-up debrief at a stop: answer, strong, weak, refused (weak with a refused line), followup, fix, open, or a number
delve shot out.png --focus topic-faith --debrief weak+preview+decide   # then on from the stop: preview (the --focus page, outside the run), decide (K refused), back, list (a narrow window's), long (24 more left open), finish (the review's end, every stop visited), end (scrolled to its last line), changed (its page changed since), tab and back-tab (the ring one on or back)
delve shot out.png --debrief page:aristotelian-logic    # one made-up Weak stop (a long note) on that page
delve shot out.png --debrief run:1795918427:3           # a real run's debrief at stop 3 (add --page-mode none for its Page view)
delve shot out.png --focus topic-faith --debrief weak --reply   # then R, and one question asked (Enter) and answered (made up, nothing called)
delve shot out.png --focus macy-conferences --select children:1 --menu card   # the right-click menu or standalone label picker (`card`, `hub`, `label`, `label-link`, `label-page`, `sibling`):
#   card (the selected card, or the first), hub, label (its label list open), sibling (greyed link items)
delve shot out.png --focus macy-conferences --add child:fremont   # the add box (or --rename TITLE)
delve shot out.png --focus macy-conferences --hold frank-fremont-smith [--drop]   # held chip; --drop: Ctrl+V's box
delve shot out.png --focus macy-conferences --edit 0:40           # writing the text, cursor at line 0, column 40 (or end)
delve shot out.png --focus macy-conferences --edit end --type " [[mk"   # types at the cursor; "[[" opens the pick list
delve shot out.png --focus macy-conferences --demo [--kind work] [--long]   # the new marks, set in memory only (below)
delve shot out.png --focus macy-conferences --lens history [--lenses]    # a lens on; --lenses: the picker open
delve shot out.png --focus macy-conferences --demo --review              # the review list (Ctrl+R)
delve shot out.png --focus some-hunch --question                         # Ctrl+/ refused on a hunch, position or work (never writes)
delve shot card.png --shapes [--at 250]                                  # the renderer's test card (segments, joins, dashes, camera), its clock 250 ms in
delve shot fills.png --fills --size 1440x900                             # the gradient fills' test card (keys, domes, glows, bezels, a slow dark ramp)
delve shot out.png --focus macy-conferences --palette light              # the light colours (shots are dark otherwise)
delve shot sheet.png --swatches                                          # every colour by role, with its contrast checks
delve shot out.png --focus topic-faith --motion pulse --at 800           # one moment of a motion, MS in (made up; nothing written):
#   pulse (the idle pulse), roll (every counter and line rolling), slide (the trail's last name),
#   lights (NEW lights, sync sending, the register; add --card agent-running), fill (the review list's route),
#   hover (a card's way home lit, and its tooltip if its name is cut), hub (the pointer on the hub: its tooltip if cut), glide (the selection's frame, hub to the --select card),
#   sources (a source tick pointed at; try --focus scripture-one-god-known-through-the-son),
#   source-line (a source line pointed at: its ticks), arrive (you are here, and the page you came from),
#   draw (the children's traces drawing in), label (the children's traces changing label),
#   find (the rest dimming; add --find WORDS), lens (the lens just switched; add --lens SUBJECT),
#   overflow (scroll for more: the cut edge and the nudge, where a group has more than shows),
#   fold (the fold cell of agent pages lit as one lands in it: at 0 its peak, from 300 at rest; the Library's topics fold),
#   ripple (rings spreading from the pointer, the newest MS old), wake (the dots round it, MS after it stopped),
#   peek (the --pointer cap's preview, MS after the pointer arrived), press (the --pointer cap pressed MS ago: its signal);
#   --pointer X,Y places the pointer (logical pixels; the die's lower left by default)
delve shot out.png --focus macy-conferences --select children:1 --pointer cap:Ctrl+L [--press]   # the pointer on a key cap (lifted);
#   --press: the mouse held on it (sunk). cap:top:Ctrl+K is the top bar's
delve shot out.png --focus topic-faith --settings [--set ripple=both --set strength=strong --set pulse=off]   # the settings pane; --set changes one in memory (motion=off: as if the desktop's animations were off; row=last: the last row chosen, scrolled to)
delve shot out.png --focus propaganda-bernays-1928 --lineage open   # the lineage view (L) open, settled: open, end (scrolled to its last strand) or chosen:ID (that page chosen, scrolled into view)
delve shot out.png --focus ai-as-a-god-the-record --timeline open   # the timeline (T) open: open, end (the last row selected), meanwhile (its strip open), selected:ID, swap or swap-back (the swap at half time), or lines, lines-end, lines-selected:ID (the same with the lineage layer on)
delve shot out.png --health strays:3      # HEALTH (Ctrl+G) open: health, strays, dupes or hunches (its runs from fixtures/hunches-runs, never this machine's, unless DELVE_AGENTS names a runs folder), then :N (that row chosen, the map on it; on HEALTH row 0 is the buses' title), :last, or :ask (a paid gardener model's question; never starts a run)
delve shot out.png --dir fixtures/files-library --focus field-manual --files 10   # the Files pane (Ctrl+Shift+F) open: open, N (that row chosen, the map on its file's first page), last, end (scrolled to the list's end, the first row still chosen), marks:A,B (those rows marked, the last chosen), del:N (Del's ask on row N) or rename:N (F2's box open on row N)
delve shot out.png --health strays:3 --health-marks 1,2,3   # STRAYS with those rows marked (Space): the boxes, the head's "3 MARKED" and the marks' foot
delve shot out.png --set folded=buses,board   # side-column sections folded to their title (buses, dupes, orphans, topics, board, or none)
delve shot out.png --notes-keys board     # What's running's title with the keys (Tab from the notes)
delve shot out.png --review-merge         # the review list on its first merge row (the side pane's MERGE · WHAT HAPPENS, or the strip in a small window)
delve shot out.png --review-group run     # the review list grouped by run (G): seven made-up runs, 2 h to 60 days old, the newest asking a 300-character question, over the library's rows (every eighth row from no run); nothing read or written. --review-group risk is the plain list
delve shot out.png --review-older         # the same with OLDER RUNS opened and the list's last row chosen, scrolled to
delve shot out.png --focus topic-faith --chat empty --type "A long dictated question…"   # the chat with text in its box
delve shot out.png --size 2548x1402 --saved --busy   # saved user settings (read only, cost off) and a busy board: 3 done runs, labels waiting, an agent running
# Shots hold still otherwise: no idle pulse, blinks or rolls. Every shot draws at one wall-clock time (src/clock.rs).

# Writing, for agents: the same changes as the keys, one per command, each said on
# one line. What a command writes is an agent's: a page it makes gets `from: agent`,
# a label it sets is `agent: LABEL` until you confirm it (truth rules), and a long
# page can't be changed. Accepting and archiving are only in the window.
# Before every add, `delve find "TITLE"`: link to a match instead of making a new page.
delve add "Frank Fremont-Smith" --child-of macy-conferences   # prints the new id in [brackets]
delve link frank-fremont-smith --jump-to josiah-macy-jr-foundation         # or --child-of / --parent-of
delve link macy-conferences --parent-of first-lsd-conferences-1959 --influence --known exposure --via meeting --pulled
#   an influence link: --known own-words, exposure or inference (required); --via book, teacher, meeting, money,
#   institution or media (once per carrier); --pushed (then it says the delve cite to run: pushed needs a source) or
#   --pulled. On a link that's there, it sets these words and keeps its label, stance and source numbers.
delve link heritage-foundation --funds cato-institute --when 1977–   # or --steers (or both, one span); --when "" takes the span away
#   a tie between groups: ID acts, so it's written on ID's children: (`cato-institute | funds | when 1977–`).
#   funds: money passed; steers: founded it, runs it, staffs its leadership or sets its agenda. Every tie needs a
#   source number (with none on the line it says the delve cite to run). On a parent-to-child link that's there it adds
#   the words and keeps the label and source numbers; refused when OTHER is already ID's parent. Scan wants groups at both ends.
delve link edward-bernays --served cpi --when 1917–1919 --as "head of the export service"   # --when "" / --as "" take them away
#   a person's tie: a person sits below the groups they served (staff, member, head or client), so it's written on the
#   person's parents: (`cpi | served | when 1917–1919 | as head of the export service`). Needs a source number (it says
#   the delve cite to run). Refused when the group is already the person's child, or an end is the wrong kind.
delve link edward-bernays --authored propaganda-bernays-1928   # the person wrote or argued it (a work or a position)
#   written on the person's children: (`propaganda-bernays-1928 | authored`); needs a source number; takes no --when.
delve link franz-boas --taught edward-sapir --when 1904–1909   # also --worked-with and --related; --when "" takes the span away
#   a contact link: a sideways jump between two people, written on ID's jumps: (`edward-sapir | taught | when 1904–1909`;
#   taught is written on the teacher's page). It says they were in reach of each other, never that an idea passed. Needs
#   a source number (it says the delve cite to run). On a jump that's there it adds the word and keeps the label and
#   source numbers. Refused when an end isn't a person, the two are parent and child, or (taught) the jump is on OTHER's page.
delve link is-ai-as-god-talk-a-religion --crux what-counts-as-a-religion   # --off takes the word off and leaves the link
#   a crux: a question (kind: question) that splits the question above it, written on QUESTION's children:
#   (`what-counts-as-a-religion | crux`), with no side and no label. Evidence under the crux keeps its own for or against
#   link to the question. On a parent/child link that's there it adds the word. Refused when an end isn't a question,
#   the two are joined by a jump, CRUX is QUESTION's parent, or the line has a stance, a label or another link word.
delve unlink frank-fremont-smith josiah-macy-jr-foundation
delve label macy-conferences documented                                   # the page's own label
delve label macy-conferences frank-fremont-smith disputed                  # the link's label; an exposure or inference link can't be DOCUMENTED
delve kind frank-fremont-smith hunch               # claim, question, hunch, position, work, group, person, none (a plain thing)
delve question is-the-christian-god-the-same-god-as-other-religions open   # or answered, none; takes its label away; a claim keeps was: claim and comes back one
delve subject topic-faith add religion             # or remove; children inherit it
delve stance is-the-christian-god-the-same-god-as-other-religions maimonides-on-christians-and-muslims for   # child links only, never a tie (funds, steers, served or authored)
delve when macy-conferences "1946–1953"            # "" takes it out
delve where macy-conferences "New York"
delve stops hidden-motives-people-act-on-desires-they-hide-from "at Freud, a plain root"   # why a root's line stops; "" takes it out
delve settles flood-ran-the-1950-game "a letter from Flood naming the game"   # what would settle a hunch or crux, right after stops:; "" takes it out
delve aka frank-fremont-smith "Fremont-Smith, F. Fremont-Smith"   # other names, by commas (Ctrl+K finds the page by each), right after title:; a second call replaces them, "" takes them out. Trimmed, the title and repeats (any case) dropped; a comma always splits, so a name can't hold one
delve confirm macy-conferences                     # yours, not agents': an agent's label becomes yours
delve confirm macy-conferences josiah-macy-jr-foundation   # the same for their link's label
delve rename frank-fremont-smith "Frank Fremont-Smith (Macy)"          # also rewrites [[Old title]] in other thoughts
delve body frank-fremont-smith <<'EOF'                                     # replace the text (markdown)
Of the [[Josiah Macy Jr. Foundation]].                                     # [[Name]] links it as a jump, if it isn't yet
EOF
delve looked "Checked the harbour archive; no 1950 ledger survives."       # hunt runs only: append or update this run's `Looked Mon D YYYY: TEXT` paragraph on the hunch
delve source frank-fremont-smith "Cybernetics: Transactions (1950), p. 1"   # prints its number
delve source frank-fremont-smith "Heims (1991), ch. 7" --read excerpts      # adds " (read: excerpts)"; agents must give --read
delve source frank-fremont-smith 2 --read full   # re-tags source 2: only its (read: …) changes, never the label
delve toread [--how wanted] [--page ID] [--json] # every wanted, refused and summary source; DOCUMENTED pages first; reads only
delve hunches [--json]                           # the hunch pages, then every idea a run on this machine refused; reads only
#   Sections, each a heading with its count (0 too): HUNCH PAGES (by title; NOT HUNTED, or NO SETTLES with no settles: line),
#   then COULD BE TRUE, NO RECORD FOUND, RULED OUT, each newest run first. A refusal is a report.jsonl "refused" line (sorted
#   by the run), or an older follow-up starting "Refused link:" or "Refused tie:", sorted by the keyword rule on its reason
#   (the text after "Rule:", else after the arrow): unread, snippet, wikipedia, secondary, to-read, not read or no primary
#   make it could be true; else "no record" makes it no record found; else ruled out. With no page of its own it takes the
#   run's request.json focus ("[ID, the run's]"). Its key is RUN:LINE, the run folder and its line in report.jsonl (1 first).
#   Sort fixes and drops stay on this machine, in $XDG_STATE_HOME/delve/hunches (or ~/.local/state/delve/hunches), one line
#   per key: "RUN:LINE sort could-be|no-record|ruled-out" or "RUN:LINE drop"; the last line for a key wins, and lines that
#   don't read are skipped. A fix says "sorted by you"; a drop hides the row. HEALTH › HUNCHES writes the file (H, Del, 1 2 3:
#   one line per key, the newest last, each save one Ctrl+Z); `delve hunches` only reads it. --json: {pages, refusals, counts}.
delve files [--unlinked] [--json]                # every file in files/, unlinked first, then by name: size, "used by 2: TITLE (file), TITLE (in text)", "kept copy of LINK", "highlights only: highlights/NAME.md" or unlinked; reads only
#   kept copy of LINK: files-web.txt lists the file as that web link's copy; after "used by …;" when pages use it too.
#   --unlinked: only those no page names, with no highlights, and no link's kept copy.
#   As in the Files pane, a files-web.txt entry alone counts as use. Missing copies count under file-missing.
#   --json: [{name, size, used_by: [{page, title, how}], highlights, kept_copy_of}], how is "file" or "in text", highlights
#   true when highlights/NAME.md is there, kept_copy_of a kept copy's links (left out of every other file). The Navigator may run it.
delve files add ~/Downloads/webb-2022.pdf        # copies it into files/ (the original stays) and prints its name there; agents may
#   path parts and leading dots dropped; a name another file has gets -2, -3 before the extension; the same bytes are "already there"
#   a name on the trash list (files-gone.txt) comes off it; in a run, the list is logged with the pages so Delve commits it
delve files rename webb-2022.pdf webb-pacing-2022.pdf   # yours only: renames it and every file: (quoted or not) and ![[ ]] naming it; prints the pages
#   puts the old name on files-gone.txt, so every machine's sync drops it; commit the list with the pages
#   refused, changing nothing, when OLD isn't there, NEW is taken or isn't a name, they're the same, or a page names OLD
#   in a way it can't rewrite (a long note, file: [OLD]): it names those pages
#   its highlights file (highlights/OLD.md) moves to highlights/NEW.md with its heading, in the same change; refused,
#   changing nothing, when highlights/NEW.md is already there
#   a kept copy's lines in files-web.txt name NEW, in the same change; commit that too (a last line says so)
delve files trash old-scan.pdf                   # yours only: to the system trash, and only when no page names it (refused naming the pages)
#   puts the name on files-gone.txt, so every machine's sync trashes its copy too; commit the list
#   a kept copy of a web link that no page names may go: its lines come off files-web.txt; commit that too
#   refused for a file with a highlights file ("NAME has 3 highlights in highlights/NAME.md")
delve pdf webb-2022.pdf                          # one PDF (a name in files/, or a path with a / ending in .pdf): pages, title,
#   the first page's size in points, printed page labels (first and last) and file size; pages count from 1; reads only
delve pdf webb-2022.pdf text --page 20 [--to 22] # each page's text under a "--- page 20 (p. 12) ---" line; reads only
#   a word broken across lines keeps its hyphen and line end; a glyph the PDF gives no text for (a ligature) shows as U+FFFD
delve pdf webb-2022.pdf find "organized crime" [--limit 20] [--json]   # every place it's written: case and accents ignored,
#   whitespace one space, a line-end hyphen joining the word ("black-" "mail" is blackmail, black mail or black-mail);
#   one line per hit, "page 20 (p. 12): …the words around it…", the first N (1 to 500) and a total; reads only
#   --json: {words, total, hits: [{page, label, context, boxes: [{left, top, right, bottom}]}]}, boxes in points from the
#   page's top left, one per line the hit spans
delve pdf webb-2022.pdf render --page 20 [--width 1200] page20.png   # the page drawn 16 to 8192 px wide on white, as a PNG
delve pdf webb-2022.pdf highlights [--json]      # its highlights (highlights/webb-2022.pdf.md): "p. 12 (20)  found  the words",
#   each found again on its page by its text or "not found", the words cut at 80, then a count of each and of lines it
#   can't read; FILE is a name in files/, not a path; reads only. --json: {file, highlights_file, highlights: [{page,
#   label, found, quote, line}], found, not_found, unreadable: [{line, text}]}
delve pdf webb-2022.pdf highlight --page 20 "the words"   # yours only: highlights the words on page 20, saved as that
#   page's own text ("- p. 12 (20): The words") in page order; refused when page 20 isn't there, the words aren't on it,
#   or they're already highlighted there; a research run can't use delve pdf at all, and an agent session
#   (DELVE_AGENT_LOG) may list highlights but never add one
#   The Navigator may run the first three, never render or the highlights commands. Delve loads PDFium (github.com/bblanchon/pdfium-binaries,
#   chromium/8179) when a PDF opens: DELVE_PDFIUM (the library file) first, then $XDG_DATA_HOME/delve/pdfium/8179/
#   (~/.local/share/... by default), then the system's. scripts/get-pdfium puts it there: about 4 MB, once, checked
#   against a pinned SHA-256, no sudo. Without it: "PDFium isn't installed: run scripts/get-pdfium (about 4 MB, once)."
delve cite frank-fremont-smith macy-conferences "1"                        # which sources back that link

# A whole page in one call (what agents are told to use): the single commands
# above, played in this order: add (or rename), the other links, aka, kind,
# question, when, where, stops, settles, subjects, sources, text, label, then each link's
# label, stance, cite, influence words and tie words. All or nothing: every step is tried first in a
# scratch copy; a refusal names its line and writes nothing. Prints what each
# step did, as the single commands do (the new id, each source's number).
delve page <<'EOF'
title: Frank Fremont-Smith
child-of: macy-conferences
link-label: documented
stance: for
cite: 1
jump-to: josiah-macy-jr-foundation
aka: Fremont-Smith
kind: claim
when: 1946
where: New York
label: documented
subject: history
source: Heims, The Cybernetics Group (1991), ch. 7 --read excerpts
---
He chaired the conferences for the [[Josiah Macy Jr. Foundation]] [1].
EOF
# id: ID (instead of title:) changes a page that's there, with only the lines
# given; title: on it renames it, and a link that's there already is only
# labelled. link-label, stance and cite go under the link they're about, and
# under a child-of: or parent-of:, an influence: line with delve link
# --influence's words: `influence: exposure via book pulled` (how it's known at
# least). A bad word there refuses the whole page, naming its line. funds: and
# steers: (each with an optional span: `funds: 1973–`, or `funds:` alone) make
# the link a tie: under parent-of: this page acts, under child-of: the other
# page does. Under jump-to:, or given twice, they're refused with the line.
# served: (optional `[SPAN] [as ROLE]`: `served: 1917–1919 as director`,
# `served: as client`) goes under child-of: when this page is the person,
# parent-of: when it's the group; authored: (no value) under parent-of: when
# this page is the person, child-of: when it's the work. Each stands alone
# under its link: beside funds: or steers:, under jump-to: or twice, refused.
# taught:, worked-with: or related: (an optional span: `taught: 1904–1909`)
# goes under jump-to: only (this page taught the other, worked with it or is
# related to it); under child-of: or parent-of:, twice, or two of them under
# one link, refused with the line. crux: (no value) goes under child-of: only
# (this page, kind: question, is a crux of that question); with a value, twice,
# beside another link word's line, or on a page that isn't a question,
# refused with the line. settles: (what would settle a hunch or a crux) is a
# page line like stops:.

# An agent's report for the debrief (inside a run only: one line each in
# report.jsonl beside DELVE_AGENT_LOG; ids checked, HOW as for --read).
delve report page the-powell-memo-1971 "Why it matters, 1 to 3 sentences."
delve report read the-powell-memo-1971 1 refused        # full, excerpts, abstract, summary, refused, wanted
delve report fix rival-groups-1955-now "Team B faulted the NIEs, not the CIA."
delve report followup "Check the quotes against W&L's copy." the-powell-memo-1971
delve report refused "Lewin to engineering of consent: no record Bernays read Lewin" --no-record --page engineering-of-consent --settles "Bernays's papers, 1940s"
#   an idea refused for want of a source, instead of a follow-up: exactly one of --could-be (it may well be true; a named
#   source could settle it), --no-record (looked, found none) or --ruled-out (a source says otherwise); --page and --settles
#   optional, flags in any order after the text. Its report.jsonl line: {"t":"refused","text","sort","id","settles"}, id and
#   settles left out when not given. It stays in the run's folder (never the library) and never changes a page's grade: the
#   debrief lists it on its page's stop as "Refused (no record found): TEXT" (could be true, ruled out), or left open.
delve report <<'EOF'                                     # the whole report in one call (what agents are told to use)
page the-powell-memo-1971 "Why it matters, 1 to 3 sentences."
read the-powell-memo-1971 1 refused
followup "Check the quotes against W&L's copy." the-powell-memo-1971
refused "Lewin to engineering of consent" --ruled-out --page engineering-of-consent
EOF
# Each line is what follows `delve report` above; all are checked first, and one refused writes none.

# A run for a research agent Delve didn't start (an agent session outside
# Delve): it gets a card, a run-log row and a debrief like the window's own
# runs. The sending session opens it and puts the printed
# `export DELVE_AGENT_LOG=…` line in the agent's instructions, in front of
# every delve command. Open until finished, or 6 hours at most.
delve run start "AI, robots and the economy" topic-technology-and-society --model t3/claude-opus-5-5
delve run finish 1795907400 <<'EOF'
The closing report: the debrief's first stop.
EOF
# --started SECS on `run start` records a run after the fact.

# The library's health and the gardener. The first three read only.
delve health [--json]           # topics, buses, hot buses, orphans, dupes, strays, agent pile, growth
delve dupes [--json]            # likely duplicates, keep / drop: why (find --dupes is the same)
delve strays [--json]           # claims with no question or work above them
delve merge DROP KEEP           # an agent's proposal: a mark on DROP, nothing more
delve confirm DROP --merge      # user-only: the merge itself (sources, links, archive)
delve garden --dry-run          # the gardener's command line and message; --start starts it (user-only)

# A finished run's debrief as text (user-only, like every `runs` command): one line
# per stop, the closing answer only counted; --stop N one stop in full, 0 the answer.
delve runs 1795907400 --debrief
delve runs 1795907400 --debrief --stop 12

# One agent run (an Expand, an Ask or a / request), by its folder's name in
# ~/.local/state/delve/agents/. User-only: refused under an agent.
delve runs                         # every run on this library, newest first: what it added, what waits, how long it took
delve runs 1764170000              # one run's record: time taken, pages made and changed, links, labels, files
delve runs 1764170000 --steps      # its steps (tool calls) by kind: research, reading, writing, report; and the estimate
delve expand macy-conferences --dry-run              # the command line and instructions, without starting it
delve ask macy-conferences "Who paid for it?" --dry-run
delve expand macy-conferences --dry-run --model claude/claude-sonnet-5-5   # another model; one that can't do Expand says why
# Starting one from the terminal. Each start spends money at list price.
delve expand macy-conferences --start [--model NAME]           # starts it as the window does; prints the run and its folder, and returns
delve ask macy-conferences "Who paid for it?" --start [--model NAME]
delve runs 1764170000 --wait       # blocks until it ends, then its --steps and how it ended; exit 0 if it finished cleanly, else 1

# The Navigator, one message without the window (a model call on that login).
delve chat "What's disputed here?" --at macy-conferences --dry-run   # the instructions and context it would send
delve chat "Take me to the Wiener page" --at macy-conferences --model claude/claude-sonnet-5-5
```

`--demo` sets the page format's new marks on the focus and its neighbours in memory, so they can be seen before a folder carries them: the focus becomes `--kind` (claim, hunch, position, work, group, person, question or thing; a claim by default, or a question if it is one), and `--long` makes it a long page; its children step through claim, hunch, position, work, from an agent, and for / against / none; its first parent and its sixth child are influence links; a few labels are an agent's; every page gets a subject. Nothing is written. `--lens` and `--review` work without `--demo` too. A shot never uses the lens kept for the window.

`shot` draws on the GPU without a window, at `--size 1440x900` and `--scale 1` unless told otherwise. `--dir` or `$DELVE_DIR` points it at another folder. Check changes with `shot`, never by sending keys to a window: focus can jump to another window and the keys land there.

