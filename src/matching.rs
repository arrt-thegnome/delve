//! Forgiving matches between typed words and pages (Nov 28 2026): what
//! `Graph::find` (Ctrl+K, the Ctrl+N box, the `[[` pick list) and
//! `delve find` use, so a second "Secret societies" page isn't made beside
//! "Secret society".
//!
//! A page matches in one of these ways, best first:
//! - **title**: every typed word sits inside the title (as before Nov 28),
//!   or is a whole title word, ignoring case, accents and punctuation;
//! - **plural**: a word matches once plurals are taken off ("societies"
//!   finds "society");
//! - **typo**: a word is one letter off (two for words of 8 letters or
//!   more; words under 5 letters must be exact);
//! - **id**: the words match the page's id instead of its title;
//! - **subject**: the words match its subjects (with its title and id).
//!
//! Small words (the, a, of…) are ignored, unless that's all that's typed.
//!
//! A match is **close** when the whole title is the typed words, plurals
//! forgiven, and typos only in words of 8 letters or more ("Russia" isn't
//! "Prussia"): a likely duplicate, put above NEW in the Ctrl+N box.

/// How a page matched, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Title,
    Plural,
    Typo,
    Id,
    Subject,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Title => "title",
            Why::Plural => "plural",
            Why::Typo => "typo",
            Why::Id => "id",
            Why::Subject => "subject",
        }
    }
}

/// One page's match: how, whether its whole title is the typed words
/// (`close`: a likely duplicate), and its place in the order (lower first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub why: Why,
    pub close: bool,
    pub rank: usize,
}

/// Words that don't tell one title from another.
const SMALL: [&str; 13] = ["a", "an", "the", "of", "and", "or", "s", "in", "on", "at", "to", "for", "by"];

/// Accented letters and the plain letters they're typed as.
const FOLD: [(&str, &str); 23] = [
    ("àáâãäåāăą", "a"),
    ("æ", "ae"),
    ("çćĉċč", "c"),
    ("ďđð", "d"),
    ("èéêëēĕėęě", "e"),
    ("ĝğġģ", "g"),
    ("ĥħ", "h"),
    ("ìíîïĩīĭįı", "i"),
    ("ĵ", "j"),
    ("ķ", "k"),
    ("ĺļľŀł", "l"),
    ("ñńņňŉ", "n"),
    ("òóôõöøōŏő", "o"),
    ("œ", "oe"),
    ("ŕŗř", "r"),
    ("śŝşšș", "s"),
    ("ß", "ss"),
    ("ţťŧț", "t"),
    ("ùúûüũūŭůűų", "u"),
    ("ŵ", "w"),
    ("ýÿŷ", "y"),
    ("źżž", "z"),
    ("þ", "th"),
];

/// Lower case, accents off, and anything not a letter or digit a space.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if let Some((_, plain)) = FOLD.iter().find(|(from, _)| from.contains(c)) {
            out.push_str(plain);
        } else if c.is_alphanumeric() {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out
}

/// The words that count: folded, without the small ones (unless only
/// small ones are there).
pub fn words(text: &str) -> Vec<String> {
    let all: Vec<String> = fold(text).split_whitespace().map(str::to_string).collect();
    let big: Vec<String> = all.iter().filter(|w| !SMALL.contains(&w.as_str())).cloned().collect();
    if big.is_empty() { all } else { big }
}

/// A word without its plural ending: societies → society, spies → spy,
/// plays → play, boxes → box, conferences → conference. Words ending in
/// ss, us or is keep their s. A last y stays ("Germany" isn't "Germans").
fn stem(word: &str) -> String {
    let n = word.len();
    if !word.is_ascii() {
        return word.to_string();
    }
    if n > 4 && word.ends_with("ies") {
        format!("{}y", &word[..n - 3])
    } else if n > 4 && word.ends_with("es") && ["s", "x", "z", "ch", "sh"].iter().any(|end| word[..n - 2].ends_with(end)) {
        word[..n - 2].to_string()
    } else if n > 3 && word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        word[..n - 1].to_string()
    } else {
        word.to_string()
    }
}

/// Every singular a word could have, the word itself first: movies →
/// movie, movy; heroes → hero; spies → spy; plays → play. `stem` picks one;
/// a plural test needs them all ("movies" is "movie", not "movy").
fn singulars(word: &str) -> Vec<String> {
    let n = word.len();
    let mut all = vec![word.to_string()];
    if !word.is_ascii() {
        return all;
    }
    if n > 4 && word.ends_with("ies") {
        all.push(format!("{}y", &word[..n - 3]));
    }
    if n > 4 && word.ends_with("es") && ["s", "x", "z", "ch", "sh", "o"].iter().any(|end| word[..n - 2].ends_with(end)) {
        all.push(word[..n - 2].to_string());
    }
    if n > 3 && word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        all.push(word[..n - 1].to_string());
    }
    all
}

/// One word is the other's plural (either way round).
fn plural_of(a: &str, b: &str) -> bool {
    let (sa, sb) = (singulars(a), singulars(b));
    sa.iter().any(|x| x == b) || sb.iter().any(|x| x == a)
}

/// Letters to change, add or take away to turn `a` into `b`, up to `most`
/// (more is `most + 1`).
fn distance(a: &str, b: &str, most: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > most {
        return most + 1;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut next = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            next[j + 1] = (row[j] + usize::from(ca != cb)).min(row[j + 1] + 1).min(next[j] + 1);
        }
        row = next;
    }
    row[b.len()].min(most + 1)
}

/// How one typed word matches one page word, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Word {
    Exact,
    /// The page word starts with it (a word still being typed).
    Start,
    Plural,
    Typo,
}

/// `whole`: comparing two whole titles (is it the same page?): a word
/// still being typed doesn't count, and a typo only in words of 8 letters
/// or more ("Russia" isn't "Prussia", "Freud" isn't "Fraud").
fn word_match(typed: &str, page: &str, whole: bool) -> Option<Word> {
    if typed == page {
        return Some(Word::Exact);
    }
    if !whole && page.starts_with(typed) {
        return Some(Word::Start);
    }
    let (a, b) = (stem(typed), stem(page));
    if a == b || a == page || b == typed || plural_of(typed, page) {
        return Some(Word::Plural);
    }
    // Letters allowed off, by the shorter of the two words: "societ" (a
    // word still being typed) and "secret" are two off, too many for six
    // letters.
    let most = |x: &str, y: &str| match x.chars().count().min(y.chars().count()) {
        0..=4 => None,
        5..=7 if whole => None,
        5..=7 => Some(1),
        _ => Some(2),
    };
    let off = |x: &str, y: &str| most(x, y).is_some_and(|m| distance(x, y, m) <= m);
    (off(typed, page) || off(&a, &b)).then_some(Word::Typo)
}

/// Every typed word matched by some page word: the worst match needed and
/// how many words needed more than an exact or started match.
fn cover(typed: &[String], page: &[String], whole: bool) -> Option<(Word, usize)> {
    let mut worst = Word::Exact;
    let mut loose = 0;
    for t in typed {
        let best = page.iter().filter_map(|p| word_match(t, p, whole)).min()?;
        worst = worst.max(best);
        loose += usize::from(best > Word::Start);
    }
    Some((worst, loose))
}

/// Two titles that say the same thing under these rules: every word of
/// each matches a whole word of the other (plurals forgiven, and typos in
/// words of 8 letters or more).
pub fn same(a: &[String], b: &[String]) -> bool {
    !a.is_empty() && !b.is_empty() && cover(a, b, true).is_some() && cover(b, a, true).is_some()
}

/// The typed text, read once for many pages.
pub struct Query {
    raw: Vec<String>,
    folded: Vec<String>,
    words: Vec<String>,
}

impl Query {
    pub fn new(text: &str) -> Query {
        Query {
            raw: text.split_whitespace().map(str::to_lowercase).collect(),
            folded: fold(text).split_whitespace().map(str::to_string).collect(),
            words: words(text),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty() || self.words.is_empty()
    }

    /// How a page with this title, id and subjects matches, if it does.
    pub fn score(&self, title: &str, id: &str, subjects: &[String]) -> Option<Hit> {
        if self.is_empty() {
            return None;
        }
        let title_words = words(title);
        let close = same(&self.words, &title_words);
        // Every typed word inside the title: the order kept from before
        // Nov 28 (titles starting with the first word, then shorter ones).
        let lower = title.to_lowercase();
        let folded = fold(title);
        let inside = |words: &[String], title: &str| !words.is_empty() && words.iter().all(|w| title.contains(w.as_str()));
        if inside(&self.raw, &lower) || inside(&self.folded, &folded) {
            let starts = lower.starts_with(self.raw[0].as_str()) || self.folded.first().is_some_and(|w| folded.starts_with(w.as_str()));
            let rank = if starts { 0 } else { 1000 } + lower.len();
            return Some(Hit { why: Why::Title, close, rank });
        }
        // Then forgiving matches on the title's words, the fewest forgiven first.
        let tier = |n: usize| (n + 1) * 100_000;
        if let Some((worst, loose)) = cover(&self.words, &title_words, false) {
            let why = match worst {
                Word::Exact | Word::Start => Why::Title,
                Word::Plural => Why::Plural,
                Word::Typo => Why::Typo,
            };
            return Some(Hit { why, close, rank: tier(0) + loose.min(9) * 10_000 + lower.len() });
        }
        let id_words = words(id);
        if cover(&self.words, &id_words, false).is_some() {
            return Some(Hit { why: Why::Id, close, rank: tier(1) + lower.len() });
        }
        // Subjects, with the title's and id's words beside them ("mkultra history").
        let mut all: Vec<String> = subjects.iter().flat_map(|s| words(s)).collect();
        if all.is_empty() {
            return None;
        }
        all.extend(title_words);
        all.extend(id_words);
        cover(&self.words, &all, false).map(|_| Hit { why: Why::Subject, close, rank: tier(2) + lower.len() })
    }
}

/// The plain letters a lower-case accented letter is typed as ("é" →
/// "e", "æ" → "ae"); None when it has no accent to take off. `fold`'s
/// table, for a search that keeps each letter's place (`pdf::find`).
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(crate) fn plain_letters(c: char) -> Option<&'static str> {
    FOLD.iter().find(|(from, _)| from.contains(c)).map(|(_, plain)| *plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(query: &str, title: &str) -> Option<Why> {
        Query::new(query).score(title, "x", &[]).map(|h| h.why)
    }

    #[test]
    fn plurals_and_suffixes_are_forgiven() {
        assert_eq!(hit("secret societies", "Secret society"), Some(Why::Plural));
        assert_eq!(hit("conferences", "Macy conferences"), Some(Why::Title));
        assert_eq!(hit("macy conference", "Macy conferences"), Some(Why::Title), "inside the title, as before");
        assert_eq!(hit("macy conferences", "Macy conference"), Some(Why::Plural));
        assert_eq!(hit("boxes", "The box"), Some(Why::Plural));
        assert_eq!(hit("gnostics", "Plotinus wrote against the Gnostic"), Some(Why::Plural));
        assert_eq!(stem("analysis"), "analysis", "words ending in is keep their s");
        assert_eq!(stem("witches"), "witch");
        assert!(!same(&words("Germany"), &words("Germans")), "a last y isn't a plural");
        assert!(!same(&words("Army"), &words("Arms")));
        // A word and its plural, every way round.
        for (one, many) in [("play", "plays"), ("spy", "spies"), ("lens", "lenses"), ("society", "societies"), ("box", "boxes"), ("movie", "movies"), ("hero", "heroes"), ("zombie", "zombies")] {
            assert_eq!(hit(many, one), Some(Why::Plural), "{many} finds {one}");
            assert!(hit(one, many).is_some(), "{one} finds {many}");
            assert!(same(&words(one), &words(many)), "{one} = {many}");
        }
    }

    #[test]
    fn small_typos_are_forgiven() {
        assert_eq!(hit("gnosticsm", "What is Gnosticism?"), Some(Why::Typo));
        assert_eq!(hit("cybernectics", "Cybernetics"), Some(Why::Typo));
        assert_eq!(hit("secret societ", "Secret society"), Some(Why::Title), "inside");
        assert_eq!(hit("societ secr", "Secret society"), Some(Why::Title), "started, in any order");
        assert_eq!(hit("societi", "Secret society"), Some(Why::Typo));
        assert_eq!(hit("plato", "Pluto"), Some(Why::Typo), "one off at 5 letters");
        assert_eq!(hit("macy", "Mary"), None, "under 5 letters must be exact");
        assert_eq!(hit("techoncrat", "Technocrat"), Some(Why::Typo), "two off at 8+ letters");
        assert_eq!(hit("tecxhoncrat", "Technocrat"), None, "three off is too many");
        assert_eq!(hit("secret societies", "NATO's Secret Armies"), None, "society and secret are three off: too many");
        assert_eq!(hit("societies", "The CIA had secret ties"), None);
    }

    #[test]
    fn case_accents_punctuation_and_small_words_are_ignored() {
        assert_eq!(hit("lukasiewicz", "Three-valued logic (Łukasiewicz)"), Some(Why::Title));
        assert_eq!(hit("LUKASIEWICZ third", "Łukasiewicz proposed a third truth value"), Some(Why::Title));
        assert_eq!(hit("three valued", "Three-valued logic"), Some(Why::Title));
        assert_eq!(hit("the rhodes secret society", "Rhodes's secret society: a 'Church' for the Empire"), Some(Why::Title));
        assert_eq!(hit("order of the secret societies", "Secret society order"), Some(Why::Plural));
        assert_eq!(fold("Über-Größe"), "uber grosse");
    }

    #[test]
    fn id_and_subjects_rank_below_titles() {
        let q = Query::new("mkultra history");
        let subject = q.score("The 1977 Senate hearing", "senate-1977", &["history".into(), "mkultra".into()]).unwrap();
        assert_eq!(subject.why, Why::Subject);
        let id = Query::new("bluebird").score("A CIA program", "bluebird-program", &[]).unwrap();
        assert_eq!(id.why, Why::Id);
        let title = Query::new("bluebird").score("Bluebirds over Dover", "dover", &[]).unwrap();
        let typo = Query::new("bluebird").score("Blubird", "b", &[]).unwrap();
        assert!(title.rank < typo.rank && typo.rank < id.rank && id.rank < subject.rank);
        assert!(Query::new("nothing").score("Something else", "else", &["history".into()]).is_none());
    }

    #[test]
    fn close_means_the_whole_title() {
        let q = Query::new("secret societies");
        assert!(q.score("Secret society", "s", &[]).unwrap().close);
        assert!(!q.score("Secret societies, the occult, and AI as religion", "s", &[]).unwrap().close);
        assert!(!Query::new("macy").score("Macy conferences", "m", &[]).unwrap().close);
        assert!(!Query::new("macy conf").score("Macy conferences", "m", &[]).unwrap().close, "a word still being typed isn't close");
        assert!(same(&words("The Macy conference"), &words("Macy conferences")));
        // A typo makes a whole title the same only in long words.
        for (a, b) in [("Russia", "Prussia"), ("Police", "Policy"), ("Freud", "Fraud"), ("Germans", "Germany"), ("Parts", "Party"), ("Arms", "Army")] {
            assert!(!same(&words(a), &words(b)), "{a} isn't {b}");
            assert!(!Query::new(a).score(b, "x", &[]).is_some_and(|h| h.close), "{a} isn't close to {b}");
        }
        assert!(same(&words("Cybernectics"), &words("Cybernetics")));
    }

    #[test]
    fn distances() {
        assert_eq!(distance("kitten", "sitting", 5), 3);
        assert_eq!(distance("abc", "abcdefg", 2), 3, "capped");
        assert_eq!(distance("łuk", "luk", 2), 1);
    }
}
