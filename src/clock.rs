//! The time, read in one place, so a shot and a test can hold it still.
//!
//! - `wall()`: seconds since 1970, for what a picture prints (run cards,
//!   the run log, "today", growth this week, debrief times). A shot pins it
//!   to `SHOT_NOW` (`pin_wall`), so two runs of `bin/shots` draw the same
//!   clock; the window reads the real one.
//! - `now()`: the `Instant` the scene starts its eases and fades at. A test
//!   fakes it (`fake`), on its own thread, so a loaded machine can't move it;
//!   everywhere else it's `Instant::now()`.
//! - `today_start`, `local_day`, `local_date`: the desktop's own day
//!   (moved here from the run log, refactor 2a).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The wall clock every shot draws at: Sunday Nov 29 2026, 3 pm EST.
/// `bin/shots` writes its made-up cost ledger at this time too (`T=`).
pub const SHOT_NOW: u64 = 1_795_982_400;

/// The pinned wall clock (0: the real one).
static PINNED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// A test's own `Instant` (None: the real one).
    static FAKE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// From now on `wall()` says `secs` (a shot's whole run).
pub fn pin_wall(secs: u64) {
    PINNED.store(secs, Ordering::Relaxed);
}

/// Seconds since 1970: the pinned clock, else the real one.
/// In debug/test builds (`cfg(debug_assertions)`), `DELVE_TEST_NOW` pins the
/// clock for an isolated test process; release builds always use the real clock.
pub fn wall() -> u64 {
    match PINNED.load(Ordering::Relaxed) {
        0 => {
            #[cfg(debug_assertions)]
            if let Some(secs) = std::env::var("DELVE_TEST_NOW").ok().and_then(|v| v.parse::<u64>().ok()).filter(|&n| n > 0) {
                return secs;
            }
            SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
        }
        pinned => pinned,
    }
}

/// `wall()` as a `SystemTime`.
pub fn wall_time() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(wall())
}

/// The scene's "now": a test's fake one, else `Instant::now()`.
pub fn now() -> Instant {
    FAKE.with(Cell::get).unwrap_or_else(Instant::now)
}

/// The desktop's offset from UTC, in seconds (`date +%z`, read once). 0
/// when it can't be read.
pub fn local_offset() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        let out = std::process::Command::new("date").arg("+%z").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output();
        out.ok().and_then(|o| parse_offset(String::from_utf8_lossy(&o.stdout).trim())).unwrap_or(0)
    })
}

/// "+0100", "-0500" as seconds.
fn parse_offset(text: &str) -> Option<i64> {
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i64 = digits[..2].parse().ok()?;
    let minutes: i64 = digits[2..].parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

/// When today began here, in seconds since 1970.
pub fn today_start(now: u64) -> u64 {
    start_of_day(now, local_offset())
}

/// Today here: the weekday (Monday 0) and the day of the month (from 1),
/// for `delve cost`'s week and month.
pub fn local_day(now: u64) -> (u64, u64) {
    day_at(now, local_offset())
}

pub(crate) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Today here as "2026-11-28" (an explainer export's file name).
pub fn local_date(now: u64) -> String {
    date_at(now, local_offset())
}

/// Today here as "Dec 21 2026" (for hunt search notes).
pub fn local_day_words(now: u64) -> String {
    day_words_at(now, local_offset())
}

fn day_at(now: u64, offset: i64) -> (u64, u64) {
    let day = (now as i64 + offset).div_euclid(86_400);
    // 1970-01-01 was a Thursday.
    let weekday = (day + 3).rem_euclid(7) as u64;
    (weekday, u64::from(civil(day).2))
}

fn date_at(now: u64, offset: i64) -> String {
    let (y, m, d) = civil((now as i64 + offset).div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

fn day_words_at(now: u64, offset: i64) -> String {
    let (y, m, d) = civil((now as i64 + offset).div_euclid(86_400));
    format!("{} {d} {y:04}", MONTHS[(m as usize).clamp(1, 12) - 1])
}

/// Midnight before `at`, `offset` seconds from UTC.
pub fn start_of_day(at: u64, offset: i64) -> u64 {
    let local = at as i64 + offset;
    (local - local.rem_euclid(86_400) - offset).max(0) as u64
}

/// Year, month (1–12), day from days since 1970 (Howard Hinnant's method).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Tests: `now()` says `at` on this thread until set again. With `gui`
/// too, for the program's tests, which build the library without `test`.
#[cfg(any(test, feature = "gui"))]
#[doc(hidden)]
pub fn fake(at: Instant) {
    FAKE.with(|f| f.set(Some(at)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faked_now_holds_still_on_its_thread_only() {
        let at = Instant::now() + Duration::from_secs(3600);
        fake(at);
        assert_eq!(now(), at);
        assert_eq!(now(), at, "still");
        let other = std::thread::spawn(now).join().unwrap();
        assert!(other < at, "another thread keeps the real clock");
    }

    /// Only `clock.rs` reads the real wall clock, so a shot's pinned day
    /// reaches everything it draws. The places below never reach a picture,
    /// each with its reason; a new one goes through `wall()` (retro Dec 2
    /// 2026: the timeline's "now" read the real clock and its shots drifted).
    #[test]
    fn only_the_clock_reads_the_wall_clock() {
        const ALLOWED: &[(&str, usize, &str)] = &[
            ("crates/delve-render/src/editor.rs", 1, "a kept copy's file name"),
            ("src/page.rs", 1, "a scratch folder's unique name"),
            ("src/cli/read.rs", 1, "`delve health`, command line only"),
            ("src/cli/write.rs", 1, "the gardener's brief, command line only"),
            ("src/explainer.rs", 1, "an exported video's file name"),
        ];
        let root = crate::source_tree::repo();
        // (Each allowed file must exist, so a moved one can't leave a
        // stale entry behind.)
        for (file, _, _) in ALLOWED {
            assert!(root.join(file).is_file(), "{file} is on the allow-list but isn't there");
        }
        for (file, n) in &wall_clock_reads(root) {
            let allowed = ALLOWED.iter().find(|a| a.0 == file).map_or(0, |a| a.1);
            assert!(*n <= allowed, "{file} reads the real clock {n} time(s): use clock::wall(), so shots hold still");
        }
    }

    /// Each `.rs` file of `repo` but this one that reads the real clock,
    /// with how often, read whole (test blocks too, as it always was).
    fn wall_clock_reads(repo: &std::path::Path) -> Vec<(String, usize)> {
        // (The explainer kit's own crate too, refactor 2a, and the render
        // crate, refactor 2c.)
        let roots = ["src", "crates/delve-explainer/src", "crates/delve-render/src"];
        crate::source_tree::rust_files_in(repo, &roots)
            .into_iter()
            .filter(|rel| rel != "src/clock.rs")
            .map(|rel| {
                let n = crate::source_tree::read_in(repo, &rel).matches(concat!("SystemTime", "::now()")).count();
                (rel, n)
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// 10.5a: a clock read planted three folders down, after a `mod
    /// tests;` line, is found, and so is one inside an inline test block
    /// (this guard reads files whole).
    #[test]
    fn the_clock_guard_reads_nested_files_and_test_blocks() {
        let dir = crate::testdir::TestDir::new("clock-plant");
        let call = concat!("SystemTime", "::now()");
        let text = format!("#[cfg(test)]\nmod tests;\nfn f() {{ {call}; }}\n#[cfg(test)]\nmod more {{\n    fn t() {{ {call}; }}\n}}\n");
        for (rel, text) in [("src/scene/a/b/c.rs", text.as_str()), ("crates/delve-explainer/src/m.rs", ""), ("crates/delve-render/src/m.rs", "")] {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        }
        assert_eq!(wall_clock_reads(&dir), vec![("src/scene/a/b/c.rs".to_string(), 2)]);
    }

    /// Refactor 2a (Dec 3 2026): the local day moved here from the run log
    /// (`scene/runlog.rs`), so the explainer crate and the window read the
    /// same one. It reads as it did there.
    #[test]
    fn the_local_day_reads_as_the_run_log_read_it() {
        assert_eq!(parse_offset("-0500"), Some(-5 * 3600));
        assert_eq!(parse_offset("+0130"), Some(5400));
        assert_eq!(parse_offset("UTC"), None);
        // 2026-11-27 19:05 UTC, a Friday: 2:05 PM at -0500, 4:05 AM the
        // next day at +0900.
        let now = 1_795_806_300;
        let (west, east) = (-5 * 3600, 9 * 3600);
        assert_eq!(date_at(now, west), "2026-11-27");
        assert_eq!(date_at(now, east), "2026-11-28");
        assert_eq!(day_words_at(now, west), "Nov 27 2026");
        assert_eq!(day_words_at(now, east), "Nov 28 2026");
        assert_eq!(day_words_at(1_796_817_600, 0), "Dec 9 2026");
        assert_eq!(local_day_words(now), day_words_at(now, local_offset()));
        assert_eq!(day_at(now, west), (4, 27), "Friday (Monday 0), the 27th");
        assert_eq!(day_at(now, east), (5, 28));
        assert_eq!(start_of_day(now, west), now - (14 * 3600 + 5 * 60), "local midnight");
        assert_eq!(start_of_day(now, east), now - (4 * 3600 + 5 * 60));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_784), (2026, 11, 27));
        // The public ones are these at the desktop's own offset.
        let here = local_offset();
        assert_eq!(local_date(now), date_at(now, here));
        assert_eq!(local_day(now), day_at(now, here));
        assert_eq!(today_start(now), start_of_day(now, here));
    }

    /// The made-up cost ledger in `bin/shots` (when present) is written at the
    /// shots' own time, so its "today" is the pictures' today.
    #[test]
    fn bin_shots_writes_its_ledger_at_the_shot_time() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("bin/shots");
        let Ok(script) = std::fs::read_to_string(&path) else {
            return;
        };
        assert!(script.contains(&format!("T={SHOT_NOW}")), "bin/shots: T={SHOT_NOW}");
        assert!(!script.contains("$(date +%s)"), "no real clock in bin/shots' made-up data");
    }
}
