# Explainer cue sheets (v1)

An explainer is data. The cue sheet says what is on screen and when;
Delve draws it from shot patterns built once in Rust
(`crates/delve-explainer/src/patterns/`). The same sheet plays as a video (piece time)
and as steps, one library page per step (step time).

A piece's sheet lives in its folder under your configured `explainers_dir`
(`<explainers_dir>/NAME/`), and its library video page names it by file name
(`sheet: SLUG.json`). `delve explainer new NAME --parent PAGE` starts both
([explainers-and-phone.md](reference/explainers-and-phone.md)). Delve's
example test copy is
[fixtures/explainers/consilience/consilience.json](../fixtures/explainers/consilience/consilience.json).
Check one with `delve explainer check SHEET [--dir LIBRARY]`.

## What the check catches

Loading refuses (each error names the field by its path, `steps[2]
"slide".page`, counted from 0):

- an unknown field, or a known one of the wrong kind;
- a pattern Delve hasn't got (the list is below; a new one needs a new
  pattern in Rust first);
- a step with no `page`, or a page that isn't an id;
- a cue in no step, in two, or outside its step's window; a sound on a cue
  that isn't its own step's;
- type under 34 px: a caption's `size`, `layout.small`, and the patterns'
  own sizes (`terms`, `letter-grid` and `loop` `size`, `map-links` `rows.size`,
  `crowd` `cpu.label_size`, `gpu.label_size` and `sums.size`, `chart` `size`);
- a `loop` with fewer than 3 or more than 5 nodes, a node with no words,
  a pass cue with no `for`, trips that overlap;
- a `crowd` with fewer than 1 or more than 64 cores, a field of fewer than
  1 or more than 20,000 dots, a `count` that isn't `cols × rows`, fewer
  than 1 or more than 8 sums, a `step_every` or `flash_for` of 0;
- a `chart` whose `kind` isn't `line` or `bars`; a line with fewer than 2
  or more than 2,000 points, an x that doesn't rise from point to point
  (both indexes named), a value at or below 0 on a log scale, a point
  outside the axes, fewer than 2 or more than 12 ticks a side, a draw of
  0 s, or a bend cued before the pen reaches it (both times named); bars
  fewer than 1 or more than 4, a `max` of 0 or below a bar's value (both
  named), two coral bars, a grow or move of 0 s, or a move cued before
  its bar has landed;
- a move's length by a name that isn't one of the five, a name where the
  number isn't a move's length, or a `why` that is blank, isn't text or has
  no `for` beside it ("Lengths", below);
- a line break in on-screen text; a missing asset.

Then `check` names, by step number (from 1, as `render --step` counts):

- a step in a shot whose id starts `todo-` (the scaffold's placeholders);
- a step resting on a page that isn't in the library (`--dir`, else
  `$DELVE_DIR` or your default library folder);
- a sound whose `voice` the synth hasn't got, or a number no voice reads;
- a string with a character its face can't draw;
- a `loop` label off the frame, past Shorts' right edge, in the bottom
  quarter, over another label or across the ring (by shot, `S2 "governor"`);
- a `crowd` label or group off the frame, past Shorts' right edge, in the
  bottom quarter, or the two groups over each other (`S1 "crowd"`);
- a `chart` label (a tick's, an axis title, the bend's, a bar's or a
  value's) or its plot box off the frame, past Shorts' right edge, in the
  bottom quarter, in the strip and source band (from `layout.foot_y` − 98
  down), or two labels over each other (`S3 "desk"`); a bar's value label
  is checked where it comes to rest, so a bar at `max` whose words run
  past the right edge is named. A bar's words before and after its `to`
  share a spot on purpose and aren't counted as over each other;
- in a sheet with `strict_lengths`, a move's length that isn't one of the
  five and doesn't say why, a pattern's default included, and two or more
  `big` moves in one shot (by shot, with the field: `S1 "fit":
  cues.slide.for is 2 s`).

Any of these fails the check. With `strict_lengths` it also lists each
length that is off the five and says why, with its reason; that isn't a
failure.

## The one time rule

Seconds are a **time** only when written `{ "at": seconds }`: seconds into
the piece. Every other number of seconds is a **duration**: `{ "for": s }`
or `"after": s`. Step mode moves times; it never stretches a duration. So
a move takes as long in step mode as in the video.

## Lengths

How long a move takes has five lengths, by name. Pick by what the move
does, not by the nearest number:

| Name | Seconds | For |
| --- | --- | --- |
| `tick` | 0.2 | one of a run (each line of print lighting) |
| `small` | 0.5 | a small change (words dimming) |
| `move` | 0.8 | a normal move |
| `lap` | 1.4 | one lap or pass |
| `big` | 2.4 | the shot's big move, at most one a shot |

```json
"strict_lengths": true,
"cues": { "slide": { "at": 1.2, "for": "big" },
          "draw":  { "at": 20.0, "for": 3.0, "why": "one line, 33 years long" } },
"settings": { "row_every": { "for": "tick" } }
```

(`strict_lengths` is at the sheet's top level; `cues` and `settings` are a
shot's.)

**A move's length** is the `for` on a shot's cue, and every duration a
pattern's settings take: `map-fit` `appear`; `map-links` `draw`; `tear`
`row_every`; `ridge` `appear_for`; `letter-grid` `hit_every`; `terms`
`dim.for`; `loop` `appear_for`, `relabel_for` and `light_for`; `crowd`
`cpu.appear_for`, `gpu.appear_for`, `step_every` and `flash_for`; `chart`
`appear_for`, `grow_for`, `draw.for` and each bar's `to.for`. Each takes a
name or a number of seconds, and a name draws exactly what its number does.

**Not a move's length:** `crossfade`, `margin`, a step's `read`, a
caption's `fade`, a sound's `for` and every `after`. These take a number
of seconds; a name is refused at load.

**`why`** goes beside a `for` and says, in words, why that move takes the
time it does.

**`strict_lengths`** (top level, default false) has `delve explainer check`
hold every move to the five. A number that equals one of them passes, and
so does 0 (there at once). Anything else needs a `why`. A setting left out
counts at its default, so an off-scale default is named until the sheet
sets it. A `why` doesn't excuse a second `big` move in a shot. Only the
check refuses a length: loading, playing, rendering and exporting take any.

The starter sheet from `delve explainer new` has `strict_lengths` on; a
sheet without it checks and draws as it always did.

## Top level

| Field | Required | What |
| --- | --- | --- |
| `format` | yes | `"delve-explainer"` |
| `version` | yes | `1` |
| `title` | yes | the piece's name |
| `frame` | yes | `{ "width", "height" }` in px (vertical video: 1080 × 1920) |
| `palette` | yes | colour names to `"#rrggbb"`; captions and patterns name colours from here. It must have `ink`, `ink2`, `bone`, `ash`, `graphite` and `coral` (the kit draws with them); more names are fine |
| `background` | yes | a palette name: what's behind every shot |
| `layout` | no | `margin` (90), `text_width` (width − 220), `foot_y` (1430, the source line's baseline), `small` (34, the smallest type; under 34 is refused, and so is any type set smaller than it) |
| `post` | no | `vignette` (0–1, default 0), `shoulder` (the web engine's soft highlight roll-off, default false), and the glow round bright lines: `bloom` (its strength, 0–2, default 0 = off; the web used 0.55), `bloom_threshold` (the linear brightness its soft knee is centred on, 0–2, default 0.85), `bloom_knee` (how far either side the knee reaches, so the glow starts at threshold − knee, 0–1, default 0.5) and `bloom_radius` (how far it spreads, 0–1, default 0.75). See "Bloom" below |
| `crossfade` | no | `{ "for": s }`: how long one shot fades into the next (default 0, a cut) |
| `end` | yes | `{ "at": s }`: when the piece ends; after the last shot's start |
| `assets` | no | name → file next to the sheet (`.json` data or `.png`/`.jpg` pictures) |
| `margin` | no | `{ "for": s }`: the still pause step mode leaves after each step's last move (default 0.15) |
| `strict_lengths` | no | true or false (default): the check holds every move to the five named lengths. See "Lengths" above |
| `shots` | yes | in order of start |
| `steps` | yes | in order; see below |

A field the loader doesn't know is an error, worded with its path
(`shots[2] "lines".settings.rows has an unknown field "gap" (its fields
are y, step, size)`). A key `"_"` is a comment anywhere.

## Shots

```json
{
  "id": "fit",
  "pattern": "map-fit",
  "cues": { "start": { "at": 0.0 }, "slide": { "at": 1.2, "for": 2.0 } },
  "settings": { … the pattern's own … },
  "text": [ … captions … ],
  "strip": { "cue": "caption", "after": 0.4, "text": "places shown roughly (diagram)" },
  "source": { "cue": "start", "after": 0.8, "text": "Wegener 1920, ch. 1 · Bullard et al. 1965" }
}
```

- `cues`: named moments, each `{ "at" }` and, for a move, `"for"` (seconds
  or a name, with an optional `"why"`: see "Lengths").
  Every shot needs a `start` cue: it's the shot's start, and the
  cross-fade from the shot before ends there.
- Anything that refers to a moment does it as `{ "cue", "after" }`.
- `strip`: a small mono label on a dark band above the source line.
- `source`: the source line at the foot (mono, `layout.small`).

### Captions (`text`)

| Field | Default | What |
| --- | --- | --- |
| `cue`, `after` | | when it lands |
| `text` | | the words |
| `size` | 58 | px; at least `layout.small` |
| `face` | `serif` | `serif`, `serif-light`, `serif-italic`, `math`, `mono`, `mono-medium` |
| `color` | `bone` | a palette name |
| `alpha` | 1 | 0 to 1 |
| `y` or `gap` | | the first row's baseline, or px below the item before (one of the two; the first item needs `y`) |
| `align` | `center` | or `left` |
| `line_height` | 1.22 | rows apart, times the size |
| `rise` | 18 | px it rises as it fades in |
| `fade` | 0.45 | seconds its fade takes (a duration) |
| `wrap` | true | wrap to `layout.text_width` |

On-screen text has no line breaks or tabs (refused at load): captions wrap
by themselves.

Motion is one-shot: everything eases in once on its cue and holds. Nothing
loops.

## Patterns

Each pattern's `settings` are checked by the pattern. Consilience uses
seven of the ten (`loop`, `crowd` and `chart` came after it):

| Pattern | Shot | Settings |
| --- | --- | --- |
| `map-fit` | S1 | `map` (asset), `appear {for}`, `from`/`to` views `{lon, lat, r, cy}`; cues `slide` (the continents close), `edge` (coral edge lines) |
| `tear` | S2 | `sheet {x,y,w,h}`, `rows`, `row_top`, `row_step`, `seed` (mulberry32, as the web), `row_every {for}`; cues `paper`, `tear`, `apart`, `fit`, `print` |
| `map-links` | S3 | `map`, `view`, `edge_alpha`, `draw {for}`, `rows {y, step, size}`, `links [{cue, name, rest, sa:[lon,lat], af:[lon,lat]}]`: each link's label in italic plus roman, `↔` from the maths face |
| `ridge` | S4 | `plot {x,y,w,h}`, `appear {cue, after}`, `appear_for`, `reversals` (0–1 along a flank), `crest_label`; cues `centre`, `spread`, `mirror` |
| `letter-grid` | S5 | `grid` (asset: rows, skip, hits), `y`, `cell {w,h}`, `size`, `hit_every {for}`; cues `grid`, `hit` |
| `terms` | S6 | `y`, `step`, `size`, `terms [{cue, text}]`, `dim {cue, after, by, for}` |
| `loop` | (cybernetics) | `ring`, `nodes [{cue, label, side}]` (3 to 5), `passes [{cue, to, overshoot}]`, `relabel`, `error`, `highlight`; below |
| `crowd` | (GPU vs CPU) | `cpu {count, label}`, `sums {items}`, `gpu {cols, rows, label}`, `step_every`, `flash_for`; cues `cpu`, `steps`, `gpu`, `flash`; below |
| `chart` | (GPU vs CPU) | `kind` (`line` or `bars`), `box`, `size`; a line's `x`, `y` (`log`), `points`, `draw`, `bend`; bars' `max`, `bars [{label, value, value_label, cue, coral, to}]`, `grow_for`; cues `chart`, `draw` and each move's own; below |
| `end-card` | S7 | `image` (asset), `on` (the cue the avatar rises in on, default `c`), `size`, `y`, `name`, `name_y`; a `fade` cue fades to black by `end` |

A new pattern is a new file in `crates/delve-explainer/src/patterns/` and a row here.

### `loop` (after Consilience: cybernetics S2 to S4)

A feedback loop as a diagram: 3 to 5 labelled nodes on a thin bone ring,
joined by arcs with small arrowheads for the direction of travel; each
label sits outside the ring, clear of it over its whole width. A coral dot
goes round **once per pass cue** and stops; each node it reaches lights
(bone to coral and back). Nothing moves between passes. Test sheet:
[fixtures/explainers/loop/loop.json](../fixtures/explainers/loop/loop.json)
(thermostat with the error bar, governor with an overshoot, hand with the
bar shrinking each pass).

| Setting | Type | Default | What |
| --- | --- | --- | --- |
| `ring` | `{ cx, cy, rx, ry, shape }` | `cx` 520, `cy` 790, `rx` 300, `ry` = `rx`, `shape` `ellipse` | centre and radii in px (each at least 60); `shape` is `ellipse` (a circle when `rx` = `ry`) or `rounded` (a loop with rounded corners). The default sits left of Shorts' buttons and above the bottom quarter |
| `nodes` | list of `{ cue, label, side }`, 3 to 5 | required | in the order the dot travels; `label` is the words (not empty; they wrap and are evened out over their rows); `cue` is when the label lands (several nodes may share one); `side` is `above`, `below`, `left` or `right` (default: outward from the ring) |
| `start_angle` | degrees | −90 − 180 / n | where node 0 sits (0 right, 90 down); the default puts two nodes at the top for 4 |
| `direction` | text | `clockwise` | or `anticlockwise` |
| `size` | px | 40 | the labels' size; at least `layout.small` |
| `face` | face | `serif` | the labels' face |
| `label_width` | px | 400 | how wide a label wraps |
| `appear` | `{ cue, after }` | `start` | when the ring draws on, round from node 0; each node's mark shows as the pen reaches it |
| `appear_for` | `{ for }` | 0.8 | how long it takes; 0: there at once (use 0 for a ring that carries on from the shot before, so only the words cross-fade) |
| `dot` | `{ node, cue, after }` | node 0, when the ring has drawn | where the dot rests first and when it shows |
| `passes` | list of `{ cue, to, overshoot, light }` | none | one trip each, on a cue with a `for` (the trip's length); trips run one after another, always forward. `to` is the node it stops at (left out: a full lap back to where it set off). `overshoot` (degrees, under half the way to the next node): it swings past `to`, back a little short and settles, once. `light` (true): nodes light as it reaches them |
| `light_for` | `{ for }` | 0.6 | how long a reached node takes to go back to bone (it comes up in 0.1 s) |
| `relabel` | list of `{ cue, labels }` | none | new words for every node (one per node); each starts once the one before has faded in; the words cross-fade, nothing else moves |
| `relabel_for` | `{ for }` | 0.5 | how long that cross-fade takes |
| `error` | `{ node, label, from, by, width, at }` | none | a small bar inside the ring by `node` (shown with that node's label) that shrinks by `by` (0.25, of full) each time a pass reaches that node, over 0.5 s; `from` (1) is how full it starts; `label` is an optional word over it (mono, `layout.small`); `width` 180 px; `at` `[x, y]` moves its centre |
| `highlight` | `{ node }` or `{ arc }`, with `cue`, `after` | none | one node (mark and words) or one arc (node k to k+1) in coral, from the start or fading in on the cue (`after` only with a `cue`) |

Captions, `strip` and `source` are the shot's own, as for every pattern.
For a held frame to show the end state, the step's `settle` takes in the
last pass's end plus `light_for` and 0.1 s. Sound: `pluck-nodes` on a
pass's cue plucks once per node the dot reaches, at the moment it reaches
it (`freq` 392 for the first, rising `semitones`, 2, each). `chime` with
`after` set to the pass's length marks the landing.

`delve explainer check` also names, per loop shot: a label (any relabel's
too) off the frame, past Shorts' right edge (140 px) or in the frame's
bottom quarter; two labels overlapping; a label or the error bar crossing
the ring; and `pluck-nodes` on a cue that isn't a pass.

### `crowd` (GPU vs CPU)

A few big cores against a field of small ones. The top group is N large
squares, outlined in thin bone, with a short row of sums under them; on
the `steps` cue a coral mark steps through the sums **one at a time, one
step per beat**, then stops and holds (a sum it leaves can show its
answer, `3+4=7`). The bottom group is a field of M small dots at rest; on
the `flash` cue every dot lights **at once**, one coral flash that settles
back to bone and holds. The mark is the only coral until the flash. Both
groups carry a label in words. Test sheet:
[fixtures/explainers/crowd/crowd.json](../fixtures/explainers/crowd/crowd.json)
(20 cores, five sums, 96 × 64 = 6,144 dots).

Cues: `cpu` (the top group fades in), `steps` (the mark's first step),
`gpu` (the field fades in) and `flash` (every dot lights). A group with
its own `appear` doesn't need its cue.

| Setting | Type | Default | What |
| --- | --- | --- | --- |
| `cpu` | `{ count, cols, x, y, size, gap, label, label_size, appear, appear_for }` | required | `count` 1 to 64 squares; `cols` the squares in a row (default: one row up to 10, else two even rows); `x` the group's centre (default: the middle of the room left of Shorts' buttons); `y` its top (300), where its label sits; `size` a square's side (56 px); `gap` between squares (14 px); `label` its words (not empty); `label_size` 40 px, at least `layout.small`; `appear` `{ cue, after }` (default the `cpu` cue) and `appear_for` `{ for }` (0.5 s) |
| `sums` | `{ items, y, size, answers, leave }` | required | `items` 1 to 8 sums as text (`"3+4"`), set in a row under the squares; `y` their baseline (default: under the squares); `size` 40 px, at least `layout.small`; `answers` (false): a sum the mark has left shows its answer in bone (each sum is then two whole numbers and `+`, `−`, `×` or `÷`); `leave` (false): after the last sum's beat the mark leaves, and that sum shows its answer too (else the mark rests on it) |
| `gpu` | `{ cols, rows, count, x, y, pitch, dot, label, label_size, appear, appear_for }` | required | the field: `cols` × `rows` dots, or a `count` (with `cols`, or alone: about 3 wide to 2 high); given all three, `count` must be `cols × rows`; 1 to 20,000 dots. `x` its centre, `y` its top (790); `pitch` dot centre to centre (7 px); `dot` a dot's width (4 px); `label`, `label_size`, `appear` (default the `gpu` cue) and `appear_for` as for `cpu` |
| `step_every` | `{ for }` | 0.5 | one beat: the mark steps to sum k at `steps` + k × `step_every`; above 0 |
| `flash_for` | `{ for }` | 0.6 | how long the field takes to go from coral back to resting bone; above 0 |

The mark takes 0.15 s to step (at most half a beat) and an answer 0.2 s to
fade in, so a frame inside a beat's hold is still. The dots are drawn as
one path in one colour, so they can't light out of step. For a held frame
to show the end state, the step's `settle` takes in the last step's
moment plus 0.2 s, or the flash plus `flash_for`.

Captions, `strip` and `source` are the shot's own, as for every pattern.
Sound, one per visual event from the voices the synth has: a `thock` per
step, written one per sum on the `steps` cue with `after` set to k ×
`step_every` (0, 0.5, 1.0, … for a 0.5 s beat), and one `chime` (or
`sweep`) on the `flash` cue.

`delve explainer check` also names, per crowd shot: a label or a group
(its squares and sums, or its field) off the frame, past Shorts' right
edge (140 px) or in the frame's bottom quarter, and the two groups over
each other.

### `chart` (GPU vs CPU)

Numbers as a picture, in two kinds. A **line** is a plot box with thin
ash axes and labelled ticks (an optional log y scale); on its `draw` cue
the line draws itself **left to right, once**, through the sheet's points
in straight segments, the pen crossing x at an even pace, and holds. One
optional **bend** (a point on the line, by its x) gets a small coral dot
with a thin ring and a coral label on its own cue, never before the pen
has reached it. **Bars** are 1 to 4 horizontal bars on one scale (`max`),
stacked and centred in the box; each grows from 0 to its value on its
own cue; at most one is coral; a bar with a `to` moves once more to a new
value while its value's words hand over to the new ones (the old fade
out in the move's first half, the new fade in during its second, so they
never print over each other). The pattern
never invents, fits or smooths a value: it draws the sheet's numbers.
Test sheet:
[fixtures/explainers/chart/chart.json](../fixtures/explainers/chart/chart.json)
(a 33-point line on a log scale that bends, a bar that shrinks, two bars
that compare).

Cues: `chart` (the axes, or the bars' labels and baseline, fade in;
not needed with `appear`), `draw` (the line; with a `for`, its length),
the bend's cue (`bend` unless it names one) and each bar's and `to`'s own.

| Setting | Type | Default | What |
| --- | --- | --- | --- |
| `kind` | text | required | `line` or `bars` |
| `box` | `{ x, y, w, h }` | from `layout.margin` to a margin short of Shorts' right 140 px (x 90 to 850 on a 1080 frame), y 420 to 1250 | the plot area, px; `w` and `h` above 0. A line's y tick labels sit left of it and its x tick labels under it, so leave them room |
| `appear` | `{ cue, after }` | the `chart` cue | when the axes or the bars' labels fade in |
| `appear_for` | `{ for }` | 0.5 | how long that fade takes |
| `size` | px | 40 | every label's size; at least `layout.small` |
| `face` | face | `mono` | every label's face |
| `x` | `{ min, max, ticks, title }` | line: required | linear; `ticks` 2 to 12 `{ at, label }` inside `min` to `max`, each label's words from the sheet; `title` (optional) centred under the tick labels |
| `y` | `{ min, max, log, ticks, title }` | line: required | as `x`; `log` (false) puts it on a log scale (`min` above 0); `title` sits over the axis, above the box |
| `points` | `[[x, y], …]` or an asset name | line: required | 2 to 2,000 points, x rising strictly, each inside the axes (on a log scale, above 0). An asset is a `.json` file holding the same list |
| `draw` | `{ cue, after, for }` | the `draw` cue and its `for` | when the line draws and how long it takes (above 0) |
| `bend` | `{ x, label, cue, after, side, width }` | none | the mark sits on the line at `x` (the line's own y there, between points if it falls between); `label` its words (coral); `cue` (`bend`) and `after` when it fades in (0.3 s), at or after the pen reaches `x`; `side` where the label sits from the mark (`above`, `below`, `left`, `right`, `above-left`, `above-right`, `below-left`, `below-right`; default `above`); `width` (400 px) how wide it wraps |
| `max` | number | bars: required | the scale's full width (the box's `w`); above 0 and at least every bar's value and `to` value |
| `bars` | list of `{ label, value, value_label, cue, after, coral, to }`, 1 to 4 | bars: required | `label` its words (above the bar, or left of it); `value` its length on the scale (0 to `max`); `value_label` its value's words, at the bar's end; `cue` and `after` when it grows; `coral` (false) the one bar to watch; `to` `{ value, value_label, cue, after, for }` a second move, once, over `for` (0.8 s, above 0), at or after the bar has landed |
| `grow_for` | `{ for }` | 0.6 | how long a bar takes to grow; above 0 |
| `gap`, `thickness` | px | 56, 56 | the room between bars, a bar's thickness |
| `labels` | text | `above` | where the bars' labels sit: `above` or `left` |

The line is bone, 3 px; the axes and tick labels ash; the titles and bars
bone; only the bend (mark and label) or the one coral bar is coral. A bar
lands at its cue plus `grow_for`; a `to` lands at its cue plus its `for`.

Captions, `strip` and `source` are the shot's own, as for every pattern.
Sound: a sound marks a move, and a step carries at most one. Put each
sounded move in its own step: a `scratch` on the `draw` cue with `for` set
to the draw's length; a `pluck` (or `chime`) on the bend's cue; for a bar,
a `pluck` or `chime` on its cue with `after` set to `grow_for` (its
landing), or on a `to` cue with `after` set to the move's `for`.

`delve explainer check` also names, per chart shot: a label or the plot
box off the frame, past Shorts' right edge (140 px), in the frame's
bottom quarter or in the strip and source band (from `layout.foot_y` − 98
down, where the kit darkens and writes over them), and two labels over
each other (a bar's words before and after its `to` excepted: they
cross-fade on one spot).

## Steps

```json
{ "id": "slide", "shot": "fit", "start": { "at": 1.2 }, "settle": { "at": 3.2 },
  "cues": ["fit.slide"],
  "page": "bullard-everett-and-smith-fitted-the-atlantic-continents-by",
  "source": "Bullard et al. 1965",
  "read": { "for": 2.5 },
  "sounds": [ { "cue": "fit.slide", "voice": "rumble", "for": 2.3, "gain": 0.35 } ] }
```

- `start`, `settle`: when its first move begins and its last has finished
  (times).
- `cues`: `"shot.cue"` names. Every cue of every shot belongs to exactly
  one step, of that step's own shot, and lies in the step's window (its
  start up to the next step's start).
- `page`: the library page id it rests on (lower-case words joined by `-`).
- `source`: the source line for that page.
- `read` (optional): how long autoplay holds it still, at 1×. When it's
  there it wins. Without it, autoplay reads for 0.9 s + 0.28 s a new word
  the step shows, at least 1.5 s. Either way the hold
  is divided by the speed, and no hold drops under 1.2 s at any speed.
- `sounds`: sound events, each on one of the step's cues plus `after`,
  with a `voice` (`thock`, `scratch`, `pluck`, `chime`, `ping-run`,
  `tick-stripes`, `pluck-nodes` (a `loop` pass: a pluck per node reached), `bell`, `tear`, `sweep`, `rumble`) and its numbers
  (`freq`, `gain`, `for`, `pan`, `seed`, `count`, `every`, `semitones`,
  `step_freq`; `hit` is the web draft's and isn't read). Anything else is
  named by the check. Synthesised natively
  (`crates/delve-explainer/src/synth.rs`): the player plays them on each step
  (through `ns-audio` on the default output), and the export mixes
  them, evened to −14 LUFS.

## Piece time and step time

`crates/delve-explainer/src/time.rs` holds the one time model.

- **Piece time** is the video: the sheet as written, 0 to `end`.
- **Step time** shifts each step's cues so the step before it has finished
  and paused (`margin`) before this one starts. The shift is the
  prototype's (`warp.ts`): it only ever grows, and durations are kept.
  Each step then has `from` (where the step before holds), `to` (its
  settle, shifted) and `hold` (just before the next step's first move).
- **Going to step N** draws step time `hold` of step N.
- **Arriving at step N** plays from `from` to `hold` (`--arriving s`):
  the moves play once and hold; they never loop. With reduced motion it
  cuts straight to `hold`.
- **Autoplay** maps wall time to step time: each step plays its moves
  (divided by the speed), then holds to read. Reduced motion skips the
  moves and keeps the reads.

The player, autoplay and export all call this model; nothing else
knows about time.

## Rendering

```
delve explainer new NAME --parent PAGE [--dir LIBRARY] [--music DIR]
delve explainer sheet PAGE FILE [--dir LIBRARY]
delve explainer check SHEET [--dir LIBRARY]
delve explainer render SHEET --at 12.4 --out frame.png
delve explainer render SHEET --step 9 [--arriving 0.5] --out frame.png
delve explainer render SHEET --frames DIR [--fps 30] [--from S] [--to S]
                                         [--autoplay SPEED [--reduced-motion]]
```

`--fps` goes up to 240. `--frames` without `--autoplay` is piece time (the
video as written); with it, `--from` and `--to` are wall seconds of the
autoplay.

Frames are drawn headless on the CPU (tiny-skia), each shot on its own
transparent layer, composited in linear light over the background with
the cross-fade, then the post (bloom when the sheet asks, shoulder,
vignette, fade to black). Only
the bundled fonts in `share/fonts/` are used, so frames are the same on
every machine. Nothing is fetched and no model is called.

### Bloom

`"post": { "bloom": 0.55 }` turns on a glow round bright lines and type
(off by default; a sheet without it draws exactly what it drew before).
The starter sheet from `delve explainer new` has it on at 0.55 (new pieces
glow by default; older sheets stay as they are). It adds
about a quarter to the export: Consilience took 254 s off, 315 s on.
It is the web engine's bloom, done on the CPU in linear light before the
shoulder: each pixel's brightest channel goes through a soft-knee
threshold (`bloom_threshold`, `bloom_knee`), a pyramid of seven
ever-halved levels spreads it (`bloom_radius`), and the sum is added at
`bloom / 3`. One change from the web: the first level takes the
brightest pixel of each 4 × 4 px box, not the mean, so a 2 px bone or
coral line glows instead of being averaged under the threshold.

- The glow keeps a line's hue: coral glows coral, bone glows bone.
- The soft knee starts the glow at `bloom_threshold − bloom_knee` (0.35
  linear, about sRGB 160, at the defaults), not at the threshold itself:
  any colour brighter than that glows a little. Ash, graphite and ink are
  under it and get none, so the source lines on their strips stay crisp;
  a new mid-grey above about #a0a0a0 would glow.
- The pyramid is sized from the sheet's `frame`, not the size drawn, so
  the player's preview glows as the export does.
- A lower `bloom_threshold` lights more, but much under 0.85 lifts the
  whole ink field to grey (0.3 did, on Consilience).
- Still left out from the web: halation, chromatic aberration and grain
  (grain would move on its own every frame).
