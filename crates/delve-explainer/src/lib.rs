//! Explainers, native (wave 1: the kit). An explainer is a cue sheet (data);
//! Delve draws it from shot patterns built once in Rust, as steps or as the
//! video, from the same function. No window here: `delve explainer render`
//! draws frames headless. The player is wave 3.
//!
//! - `sheet`: the cue sheet format and its loader (docs/explainer-cues.md).
//! - `lengths`: the five named move lengths, and the check that holds a
//!   sheet to them (`strict_lengths`).
//! - `time`: piece time, step time, arriving at a step, autoplay.
//! - `patterns`: the shot patterns and the kit they share.
//! - `canvas`: 2D drawing on tiny-skia, linear-light compositing and post.
//! - `fonts`: the bundled faces, shaping and glyph outlines.
//! - `render`: one frame of a sheet at a time.
//! - `export`: frames out: PNGs, and the mp4 through ffmpeg (wave 3).
//! - `synth`: the step sounds, made from the sheet (wave 3).
//! - `sound`: the player's sound on/off and level, behind a backend.
//! - `player`: the step player's state and words (wave 3; drawn by
//!   `scene/player_pane.rs`).
//! - `worker`: the player's frames, drawn off the window's thread.
//!
//! Its own workspace crate since refactor 2a (Dec 3 2026), so it compiles
//! and tests apart from the window. It can't use the `delve` library (the
//! `delve` program depends on this crate, and cargo refuses a package
//! cycle), so what reads or writes library pages stays in the program's
//! `src/explainer.rs`: `delve explainer new` and `sheet` (its
//! `scaffold.rs`), and the library lookup behind `check`.

pub mod canvas;
pub mod export;
pub mod fonts;
mod json;
pub mod lengths;
pub mod patterns;
pub mod player;
pub mod render;
pub mod sheet;
pub mod sound;
pub mod synth;
#[cfg(test)]
mod tests;
pub mod time;
pub mod worker;

use std::path::{Path, PathBuf};

use render::Renderer;
use sheet::Sheet;
use time::{Autoplay, Plan};

/// What `delve explainer render` was asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Want {
    At(f64),
    Step { n: usize, arriving: Option<f64> },
    Frames { dir: PathBuf, fps: f64, from: Option<f64>, to: Option<f64>, autoplay: Option<f64>, reduced: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The sheet, and the library its steps rest on (None: the default).
    Check(PathBuf, Option<PathBuf>),
    Render { sheet: PathBuf, want: Want, out: Option<PathBuf> },
    Export { sheet: PathBuf, speed: f64, sound: bool, piece: Option<String>, out: Option<PathBuf> },
    /// A new piece (`scaffold.rs`); None: defaults from config.toml / library.
    New { name: String, parent: String, dir: Option<PathBuf>, music: Option<PathBuf>, by: Option<String>, avatar: Option<PathBuf> },
    /// Points a video page at its cue sheet.
    Point { page: String, sheet: String, dir: Option<PathBuf> },
}

/// How a starter's placeholder shots (and pages it has no id for) begin:
/// `todo-s1` (`delve explainer new`). The check names every step still in
/// one.
pub const PLACEHOLDER: &str = "todo-";

/// A piece's name: `word-SLUG` for a word's history, `explain-SLUG` for
/// anything else (the music repo's rule), lower-case a-z, 0-9 and -.
pub fn check_name(name: &str) -> Result<&str, String> {
    let slug = name.strip_prefix("word-").or_else(|| name.strip_prefix("explain-"));
    match slug {
        Some(s) if !s.is_empty() && !s.starts_with('-') && !s.ends_with('-') && !s.contains("--") && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') => Ok(s),
        _ => Err(format!("\"{name}\" isn't a piece's name: word-SLUG for a word's history or explain-SLUG for anything else (lower-case a-z, 0-9 and -)")),
    }
}

const HELP: &str = "delve explainer new NAME --parent PAGE [--dir LIBRARY] [--music DIR] [--by AUTHOR] [--avatar FILE] | delve explainer sheet PAGE FILE [--dir LIBRARY] | delve explainer check SHEET [--dir LIBRARY] | delve explainer render SHEET (--at SECONDS --out FRAME.png | --step N [--arriving SECONDS] --out FRAME.png | --frames DIR [--fps 30] [--from S] [--to S] [--autoplay SPEED] [--reduced-motion]) | delve explainer export SHEET [--speed 1] [--sound] [--piece NAME] [--out FILE.mp4]";

/// `--dir X`, `--music X` and the like, after `from`: each flag once, each
/// with its value, and nothing else.
fn folder_flags(args: &[String], from: usize, verb: &str, allowed: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut i = from;
    while i < args.len() {
        let flag = args[i].as_str();
        if !allowed.contains(&flag) {
            return Err(format!("{verb} doesn't take {flag}. {HELP}"));
        }
        let value = args.get(i + 1).filter(|v| !v.starts_with("--")).ok_or_else(|| format!("{flag} needs a value"))?;
        if out.iter().any(|(f, _)| f == flag) {
            return Err(format!("{flag} is given twice"));
        }
        out.push((flag.to_string(), value.clone()));
        i += 2;
    }
    Ok(out)
}

fn flag(flags: &[(String, String)], name: &str) -> Option<String> {
    flags.iter().find(|(f, _)| f == name).map(|(_, v)| v.clone())
}

fn number(args: &[String], i: usize, flag: &str) -> Result<f64, String> {
    let v = args.get(i).ok_or_else(|| format!("{flag} needs a number"))?;
    v.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(|| format!("{flag} needs a number of 0 or more, not \"{v}\""))
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let verb = args.first().map(String::as_str).ok_or_else(|| format!("what to do? {HELP}"))?;
    match verb {
        "new" => {
            let name = args.get(1).filter(|a| !a.starts_with("--")).ok_or("which piece? delve explainer new NAME --parent PAGE (NAME is word-SLUG or explain-SLUG)")?.clone();
            check_name(&name)?;
            let flags = folder_flags(args, 2, "new", &["--parent", "--dir", "--music", "--by", "--avatar"])?;
            let parent = flag(&flags, "--parent").ok_or("new needs --parent PAGE: the library page the video hangs under (its id)")?;
            return Ok(Command::New {
                name,
                parent,
                dir: flag(&flags, "--dir").map(PathBuf::from),
                music: flag(&flags, "--music").map(PathBuf::from),
                by: flag(&flags, "--by"),
                avatar: flag(&flags, "--avatar").map(PathBuf::from),
            });
        }
        "sheet" => {
            let page = args.get(1).filter(|a| !a.starts_with("--")).ok_or("which video page? delve explainer sheet PAGE FILE")?.clone();
            let file = args.get(2).filter(|a| !a.starts_with("--")).ok_or("which sheet? delve explainer sheet PAGE FILE (a file name in the piece's music folder)")?.clone();
            let flags = folder_flags(args, 3, "sheet", &["--dir"])?;
            return Ok(Command::Point { page, sheet: file, dir: flag(&flags, "--dir").map(PathBuf::from) });
        }
        _ => {}
    }
    let sheet = PathBuf::from(args.get(1).filter(|a| !a.starts_with("--")).ok_or_else(|| format!("which cue sheet? {HELP}"))?);
    match verb {
        "check" => {
            let flags = folder_flags(args, 2, "check", &["--dir"])?;
            Ok(Command::Check(sheet, flag(&flags, "--dir").map(PathBuf::from)))
        }
        "export" => {
            let (mut speed, mut sound, mut piece, mut out) = (1.0, false, None, None);
            let mut i = 2;
            while i < args.len() {
                let flag = args[i].as_str();
                match flag {
                    "--speed" => {
                        let s = number(args, i + 1, flag)?;
                        if !time::SPEEDS.contains(&s) {
                            return Err(format!("--speed is one of {}", time::SPEEDS.iter().map(|s| time::trim_speed(*s)).collect::<Vec<_>>().join(", ")));
                        }
                        speed = s;
                    }
                    "--sound" => {
                        sound = true;
                        i += 1;
                        continue;
                    }
                    "--piece" => piece = Some(args.get(i + 1).ok_or("--piece needs a name")?.clone()),
                    "--out" => {
                        let o = PathBuf::from(args.get(i + 1).ok_or("--out needs a file")?);
                        if o.extension().is_none_or(|e| e != "mp4") {
                            return Err("--out needs a file ending .mp4".into());
                        }
                        out = Some(o);
                    }
                    other => return Err(format!("export doesn't take {other}. {HELP}")),
                }
                i += 2;
            }
            Ok(Command::Export { sheet, speed, sound, piece, out })
        }
        "render" => {
            let (mut at, mut step, mut arriving, mut frames, mut fps, mut from, mut to, mut autoplay, mut reduced, mut out) = (None, None, None, None, None, None, None, None, false, None);
            let mut i = 2;
            while i < args.len() {
                let flag = args[i].as_str();
                match flag {
                    "--at" => at = Some(number(args, i + 1, flag)?),
                    "--step" => {
                        let n = number(args, i + 1, flag)?;
                        if n < 1.0 || n.fract() != 0.0 {
                            return Err("--step needs a step number, from 1".into());
                        }
                        step = Some(n as usize);
                    }
                    "--arriving" => arriving = Some(number(args, i + 1, flag)?),
                    "--frames" => frames = Some(PathBuf::from(args.get(i + 1).ok_or("--frames needs a folder")?)),
                    "--fps" => fps = Some(number(args, i + 1, flag)?).filter(|f| *f > 0.0).or(Some(-1.0)),
                    "--from" => from = Some(number(args, i + 1, flag)?),
                    "--to" => to = Some(number(args, i + 1, flag)?),
                    "--autoplay" => autoplay = Some(number(args, i + 1, flag)?),
                    "--out" => out = Some(PathBuf::from(args.get(i + 1).ok_or("--out needs a file")?)),
                    "--reduced-motion" => {
                        reduced = true;
                        i += 1;
                        continue;
                    }
                    other => return Err(format!("render doesn't take {other}. {HELP}")),
                }
                i += 2;
            }
            if fps.is_some_and(|f| f <= 0.0 || f > 240.0) {
                return Err("--fps needs a number above 0, up to 240".into());
            }
            if reduced && autoplay.is_none() {
                return Err("--reduced-motion goes with --autoplay (piece time is the video, as written)".into());
            }
            let chosen = [at.is_some(), step.is_some(), frames.is_some()].iter().filter(|b| **b).count();
            if chosen != 1 {
                return Err(format!("render needs one of --at, --step or --frames. {HELP}"));
            }
            if arriving.is_some() && step.is_none() {
                return Err("--arriving goes with --step".into());
            }
            if frames.is_none() && (fps.is_some() || from.is_some() || to.is_some() || autoplay.is_some() || reduced) {
                return Err("--fps, --from, --to, --autoplay and --reduced-motion go with --frames".into());
            }
            if autoplay.is_some_and(|s| s <= 0.0) {
                return Err("--autoplay needs a speed above 0 (1 is as written)".into());
            }
            let want = if let Some(t) = at {
                Want::At(t)
            } else if let Some(n) = step {
                Want::Step { n, arriving }
            } else {
                let dir = frames.unwrap_or_default();
                if out.is_some() {
                    return Err("--frames writes into its folder; --out is for one frame".into());
                }
                Want::Frames { dir, fps: fps.unwrap_or(30.0), from, to, autoplay, reduced }
            };
            if !matches!(want, Want::Frames { .. }) && out.is_none() {
                return Err("one frame needs --out FRAME.png".into());
            }
            Ok(Command::Render { sheet, want, out })
        }
        other => Err(format!("\"{other}\" isn't an explainer command. {HELP}")),
    }
}

/// Every on-screen string drawn from its own face: (text, face, missing characters).
pub fn glyph_gaps(sheet: &Sheet, fonts: &mut fonts::Fonts) -> Vec<(String, &'static str, Vec<char>)> {
    sheet
        .strings()
        .into_iter()
        .filter_map(|(text, face)| {
            let missing = fonts.missing(&text, face);
            (!missing.is_empty()).then(|| (text, face.name(), missing))
        })
        .collect()
}

/// Where a pattern's own words land badly (a `loop` label off the frame,
/// under Shorts' captions, over another label or across the ring; a
/// `crowd` label or group off the frame, under Shorts' captions or over the
/// other group; a `chart` label off the frame, under Shorts' captions or
/// over another), each in words with its shot.
pub fn layout_gaps(sheet: &Sheet, fonts: &mut fonts::Fonts) -> Vec<String> {
    let mut out = Vec::new();
    for (i, shot) in sheet.shots.iter().enumerate() {
        let found = match &shot.pattern {
            patterns::Pattern::Loop(l) => l.layout_problems(fonts, sheet),
            patterns::Pattern::Crowd(c) => c.layout_problems(fonts, sheet),
            patterns::Pattern::Chart(c) => c.layout_problems(fonts, sheet),
            // Every pattern is named, so a new one has to say whether it has a layout check.
            patterns::Pattern::MapFit(_) | patterns::Pattern::MapLinks(_) | patterns::Pattern::Tear(_) | patterns::Pattern::Ridge(_) | patterns::Pattern::LetterGrid(_) | patterns::Pattern::Terms(_) | patterns::Pattern::EndCard(_) => Vec::new(),
        };
        out.extend(found.into_iter().map(|p| format!("S{} \"{}\": {p}", i + 1, shot.id)));
    }
    out
}

/// What a sheet gets wrong that loading doesn't catch, each in words with
/// its step number: a sound the synth can't make (an unknown voice or
/// number), and, given the library (`has_page`: is this page id in it?), a
/// step resting on a page that isn't in it. Then, by shot, the moves'
/// lengths a sheet with `strict_lengths` gets wrong. (Loading refuses the
/// rest: an unknown pattern or field, a step with no page, a sound on a cue
/// that isn't its step's, type under the floor.)
pub fn problems(sheet: &Sheet, has_page: Option<&dyn Fn(&str) -> bool>) -> Vec<String> {
    let mut out = step_problems(sheet, has_page);
    out.extend(lengths::problems(sheet));
    out
}

fn step_problems(sheet: &Sheet, has_page: Option<&dyn Fn(&str) -> bool>) -> Vec<String> {
    let mut out = Vec::new();
    for (n, step) in sheet.steps.iter().enumerate() {
        let n = n + 1;
        let shot = &sheet.shots[step.shot].id;
        if shot.starts_with(PLACEHOLDER) {
            out.push(format!("step {n} \"{}\" is in the shot \"{shot}\", still a placeholder from delve explainer new: give it its pattern, cues and lines from the shot list, and a shot id of its own", step.id));
        }
        for (k, sound) in step.sounds.iter().enumerate() {
            let k = k + 1;
            if !synth::VOICES.contains(&sound.voice.as_str()) {
                out.push(format!("step {n} \"{}\": sound {k} asks for the voice \"{}\", which the synth doesn't have ({})", step.id, sound.voice, synth::VOICES.join(", ")));
            }
            for key in sound.params.keys().filter(|key| !synth::SOUND_KEYS.contains(&key.as_str())) {
                out.push(format!("step {n} \"{}\": sound {k} has \"{key}\", which no voice reads (a sound takes cue, voice, after, {})", step.id, synth::SOUND_KEYS.join(", ")));
            }
            // A pluck per node lit needs a loop's pass to follow.
            if sound.voice == "pluck-nodes" {
                let pass = sound.cue.split_once('.').and_then(|(s, c)| match &sheet.shots.iter().find(|x| x.id == s)?.pattern {
                    patterns::Pattern::Loop(l) => l.pass_on(c),
                    _ => None,
                });
                if pass.is_none() {
                    out.push(format!("step {n} \"{}\": sound {k} is pluck-nodes on \"{}\", which isn't a loop's pass (it plucks once per node the dot reaches)", step.id, sound.cue));
                }
            }
        }
        if let Some(has_page) = has_page {
            if !has_page(&step.page) {
                out.push(format!("step {n} \"{}\" rests on the page \"{}\", which isn't in the library", step.id, step.page));
            }
        }
    }
    out
}

/// `delve explainer export`: the mp4, at `out` or in the videos folder
/// under the piece's name and `today` ("2026-11-28").
pub fn export_video(sheet: &Path, speed: f64, sound: bool, piece: Option<String>, out: Option<PathBuf>, today: &str) -> Result<(), String> {
    let piece = piece.unwrap_or_else(|| export::piece_name(sheet));
    let out = out.unwrap_or_else(|| export::video_path(&export::videos_folder(), &piece, speed, today));
    let mut job = export::Job::start(export::Ask { sheet: sheet.to_path_buf(), speed, sound, out })?;
    let made = job.wait()?;
    println!(
        "{} → {} ({}, {} frames at {} fps, {}, {})",
        sheet.display(),
        made.path.display(),
        time::mmss(made.seconds),
        made.frames,
        export::FPS,
        export::size_words(made.bytes),
        if made.sound { format!("sound evened to {} LUFS, peaks under {} dB", export::LUFS, export::PEAK) } else { "no sound track".into() }
    );
    Ok(())
}

/// `delve explainer check`: a loaded sheet against the library at
/// `library` (`has_page`: is this page id in it?), printed; an error when
/// anything is wrong. The program loads the library (this crate can't
/// depend on it: the program depends on this crate).
pub fn check(sheet: &Sheet, library: &Path, has_page: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let mut fonts = fonts::Fonts::new();
    let gaps = glyph_gaps(sheet, &mut fonts);
    let plan = Plan::new(sheet);
    println!("{}: {} × {}, {} s, {} shots, {} steps ({} s as steps)", sheet.title, sheet.width, sheet.height, sheet.end, sheet.shots.len(), sheet.steps.len(), round2(plan.end));
    for (i, shot) in sheet.shots.iter().enumerate() {
        let steps: Vec<usize> = plan.steps.iter().filter(|s| s.shot == i).map(|s| s.index + 1).collect();
        let range = match (steps.first(), steps.last()) {
            (Some(a), Some(b)) if a != b => format!("steps {a}–{b}"),
            (Some(a), _) => format!("step {a}"),
            _ => "no steps".into(),
        };
        println!("  S{} {:<6} {:>5.2} s  {:<12} {range}", i + 1, shot.id, shot.start(), pattern_name(&shot.pattern));
    }
    let autoplay = Autoplay::new(&plan, 1.0, false);
    println!("  autoplay at 1×: {} s", round2(autoplay.length));
    let mut found = step_problems(sheet, Some(has_page));
    found.extend(layout_gaps(sheet, &mut fonts));
    for p in &found {
        println!("{p}");
    }
    if found.is_empty() {
        println!("steps: every step's page is in {}, every sound is one the synth makes", library.display());
    }
    let off = lengths::problems(sheet);
    for p in &off {
        println!("{p}");
    }
    for e in lengths::exceptions(sheet) {
        println!("lengths: an exception, {e}");
    }
    if sheet.strict_lengths && off.is_empty() {
        println!("lengths: every move takes one of the five, or says why");
    }
    if gaps.is_empty() {
        println!("glyphs: every string draws from its own face");
    } else {
        for (text, face, missing) in &gaps {
            println!("glyphs: {face} can't draw {} in \"{text}\"", missing.iter().collect::<String>());
        }
    }
    let mut wrong = Vec::new();
    if !found.is_empty() {
        wrong.push(format!("{} problems with the steps", found.len()));
    }
    if !off.is_empty() {
        wrong.push(format!("{} problem{} with the moves' lengths", off.len(), if off.len() == 1 { "" } else { "s" }));
    }
    if !gaps.is_empty() {
        wrong.push(format!("{} strings have characters their face can't draw", gaps.len()));
    }
    match wrong.pop() {
        None => Ok(()),
        Some(last) if wrong.is_empty() => Err(last),
        Some(last) => Err(format!("{}, and {last}", wrong.join(", "))),
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn pattern_name(p: &patterns::Pattern) -> &'static str {
    use patterns::Pattern::*;
    match p {
        MapFit(_) => "map-fit",
        MapLinks(_) => "map-links",
        Tear(_) => "tear",
        Ridge(_) => "ridge",
        LetterGrid(_) => "letter-grid",
        Loop(_) => "loop",
        Terms(_) => "terms",
        EndCard(_) => "end-card",
        Crowd(_) => "crowd",
        Chart(_) => "chart",
    }
}

/// `delve explainer render`: a frame, a step's frame or a folder of frames.
pub fn render(path: &Path, want: &Want, out: Option<&Path>) -> Result<(), String> {
    let sheet = Sheet::load(path)?;
    let mut r = Renderer::new();
    match want {
        Want::At(t) => {
            let out = out.unwrap_or(Path::new("frame.png"));
            r.frame(&sheet, *t).save_png(out)?;
            println!("{} at {t} s → {}", sheet.title, out.display());
        }
        Want::Step { n, arriving } => {
            let plan = Plan::new(&sheet);
            if *n > plan.steps.len() {
                return Err(format!("there are {} steps; no step {n}", plan.steps.len()));
            }
            let stepped = plan.step_sheet(&sheet);
            let t = match arriving {
                Some(e) => plan.arriving(n - 1, *e, false),
                None => plan.held(n - 1),
            };
            let out = out.unwrap_or(Path::new("frame.png"));
            r.frame(&stepped, t).save_png(out)?;
            let s = &plan.steps[n - 1];
            println!("step {n} \"{}\" (S{}, page {}) at step time {} s → {}", s.id, s.shot + 1, s.page, round2(t), out.display());
        }
        Want::Frames { dir, fps, from, to, autoplay, reduced } => {
            export::prepare_dir(dir)?;
            let plan = Plan::new(&sheet);
            let stepped = autoplay.map(|_| plan.step_sheet(&sheet));
            let play = autoplay.map(|speed| Autoplay::new(&plan, speed, *reduced));
            let length = play.as_ref().map_or(sheet.end, |p| p.length);
            let (a, b) = (from.unwrap_or(0.0).min(length), to.unwrap_or(length).min(length));
            if b <= a {
                return Err(format!("nothing to render: --from {a} is not before --to {b}"));
            }
            let first = (a * fps).round() as usize;
            let last = ((b * fps).round() as usize).max(first + 1);
            let started = std::time::Instant::now();
            for (k, f) in (first..last).enumerate() {
                let wall = f as f64 / fps;
                let frame = match (&play, &stepped) {
                    (Some(p), Some(s)) => r.frame(s, p.at(wall).1),
                    _ => r.frame(&sheet, wall),
                };
                export::write_frame(dir, k + 1, &frame)?;
            }
            let n = last - first;
            println!("{n} frames ({} fps, {} to {} s{}) → {} in {:.1} s", fps, round2(a), round2(b), autoplay.map_or(String::new(), |s| format!(", steps autoplayed at {s}×{}", if *reduced { ", reduced motion" } else { "" })), dir.display(), started.elapsed().as_secs_f64());
        }
    }
    Ok(())
}
