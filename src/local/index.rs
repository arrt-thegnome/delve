//! The meaning index: one file per library and model, at
//! `state/delve/index/<library key>/<model>.idx`, never in the library.
//! The file is one line of JSON (format, version, model, dimensions,
//! library path, build time and each piece's page, place, heading and text
//! hash), then the vectors as little-endian `f32`, one after another in
//! the pieces' order. It's written to a temporary file and renamed, so a
//! killed run never leaves half of one; a file that doesn't read back
//! whole is ignored and rebuilt, never trusted.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{pieces, text_hash, Embedder, Piece, BATCH};
use crate::graph::Graph;

/// The index file's format version.
pub const VERSION: u32 = 1;
const FORMAT: &str = "delve-meaning-index";

/// One piece's place in the index.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub page: String,
    pub n: u32,
    pub heading: String,
    pub hash: u64,
}

/// A library's vectors for one model.
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    pub model: String,
    pub dims: usize,
    /// The library's canonical path.
    pub library: String,
    pub built_at: u64,
    pub entries: Vec<Entry>,
    /// `entries.len() * dims` numbers, each vector of length 1.
    pub vectors: Vec<f32>,
}

/// What reading the saved index found.
#[derive(Debug)]
pub enum Loaded {
    Missing,
    /// A file that can't be trusted, and why in words.
    Ignored(String),
    Found(Index),
}

/// What an update did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Update {
    pub pages: usize,
    pub pieces: usize,
    pub new: usize,
    pub changed: usize,
    pub gone: usize,
    pub embedded: usize,
    /// Set when a saved file was ignored and rebuilt: why.
    pub ignored: Option<String>,
    pub wrote: bool,
}

#[derive(Serialize, Deserialize)]
struct Header {
    format: String,
    version: u32,
    model: String,
    dims: usize,
    library: String,
    built_at: u64,
    pieces: Vec<HeaderPiece>,
}

#[derive(Serialize, Deserialize)]
struct HeaderPiece {
    page: String,
    n: u32,
    heading: String,
    hash: String,
}

impl Index {
    pub fn vector(&self, i: usize) -> &[f32] {
        &self.vectors[i * self.dims..(i + 1) * self.dims]
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let pieces = self.entries.iter().map(|e| HeaderPiece { page: e.page.clone(), n: e.n, heading: e.heading.clone(), hash: format!("{:016x}", e.hash) }).collect();
        let header = Header { format: FORMAT.into(), version: VERSION, model: self.model.clone(), dims: self.dims, library: self.library.clone(), built_at: self.built_at, pieces };
        let mut out = serde_json::to_vec(&header).unwrap_or_default();
        out.push(b'\n');
        out.reserve(self.vectors.len() * 4);
        for x in &self.vectors {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out
    }

    /// The file's bytes, checked whole against the model and library they
    /// should be for; Err says why not, in words.
    pub fn from_bytes(bytes: &[u8], model: &str, library: &str) -> Result<Index, String> {
        let end = bytes.iter().position(|b| *b == b'\n').ok_or("cut short")?;
        let header: Header = serde_json::from_slice(&bytes[..end]).map_err(|_| "not a meaning index Delve can read".to_string())?;
        if header.format != FORMAT || header.version != VERSION {
            return Err(format!("from another version of Delve (format {})", header.version));
        }
        if header.model != model {
            return Err(format!("made with another model ({})", header.model));
        }
        if header.library != library {
            return Err(format!("for another library ({})", header.library));
        }
        let block = &bytes[end + 1..];
        let size = header.pieces.len().checked_mul(header.dims).and_then(|n| n.checked_mul(4));
        if (header.dims == 0 && !header.pieces.is_empty()) || size != Some(block.len()) {
            return Err("cut short or the wrong size".into());
        }
        let mut entries = Vec::with_capacity(header.pieces.len());
        for p in header.pieces {
            let hash = u64::from_str_radix(&p.hash, 16).map_err(|_| "unreadable".to_string())?;
            entries.push(Entry { page: p.page, n: p.n, heading: p.heading, hash });
        }
        let vectors = block.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        Ok(Index { model: header.model, dims: header.dims, library: header.library, built_at: header.built_at, entries, vectors })
    }

    /// Pages new, changed or gone since this index was built.
    pub fn changed_pages(&self, pieces: &[Piece]) -> usize {
        let (now, then) = (by_page(pieces.iter().map(|p| (p.page.as_str(), p.hash))), by_page(self.entries.iter().map(|e| (e.page.as_str(), e.hash))));
        now.iter().filter(|(page, hashes)| then.get(*page) != Some(hashes)).count() + then.keys().filter(|page| !now.contains_key(*page)).count()
    }

    /// Writes the file (a temporary one, then renamed over it).
    pub fn save(&self, library: &Path) -> Result<(), String> {
        let path = index_path(library, &self.model);
        let folder = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
        let temp = path.with_extension(format!("idx.tmp-{}", std::process::id()));
        std::fs::write(&temp, self.to_bytes()).and_then(|()| std::fs::rename(&temp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("can't write {}: {e}", path.display())
        })
    }
}

fn by_page<'a>(hashes: impl Iterator<Item = (&'a str, u64)>) -> BTreeMap<&'a str, Vec<u64>> {
    let mut out: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (page, hash) in hashes {
        out.entry(page).or_default().push(hash);
    }
    out
}

fn canonical(library: &Path) -> String {
    std::fs::canonicalize(library).unwrap_or_else(|_| library.to_path_buf()).to_string_lossy().into_owned()
}

/// A short hash of the library's canonical path, so two libraries never
/// share an index.
pub fn library_key(library: &Path) -> String {
    format!("{:016x}", text_hash(&canonical(library)))
}

/// `state/delve/index/<library key>/<model>.idx` (a model name's `:` and
/// `/` become `_`).
pub fn index_path(library: &Path, model: &str) -> PathBuf {
    let name: String = model.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_') { c } else { '_' }).collect();
    delve_base::state::home().join("delve/index").join(library_key(library)).join(format!("{name}.idx"))
}

/// The model the library's index was last built with (its newest file).
pub fn last_model(library: &Path) -> Option<String> {
    let folder = index_path(library, "x").parent()?.to_path_buf();
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "idx"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    files.sort();
    let bytes = std::fs::read(&files.last()?.1).ok()?;
    let end = bytes.iter().position(|b| *b == b'\n')?;
    serde_json::from_slice::<Header>(&bytes[..end]).ok().map(|h| h.model)
}

pub fn load(library: &Path, model: &str) -> Loaded {
    let path = index_path(library, model);
    match std::fs::read(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Loaded::Missing,
        Err(e) => Loaded::Ignored(format!("The saved meaning index {} can't be read ({e})", path.display())),
        Ok(bytes) => match Index::from_bytes(&bytes, model, &canonical(library)) {
            Ok(index) => Loaded::Found(index),
            Err(why) => Loaded::Ignored(format!("The saved meaning index {} is {why}", path.display())),
        },
    }
}

/// Brings the index up to date (or rebuilds it) and saves it when it
/// changed: only pieces whose text is new are embedded, `BATCH` at a time.
/// `progress(done, total)` hears after each batch.
pub fn update(library: &Path, graph: &Graph, embedder: &dyn Embedder, rebuild: bool, progress: &mut dyn FnMut(usize, usize)) -> Result<(Index, Update), String> {
    let model = embedder.model().to_string();
    let mut done = Update::default();
    let old = match (rebuild, load(library, &model)) {
        (false, Loaded::Found(index)) => Some(index),
        (false, Loaded::Ignored(why)) => {
            done.ignored = Some(format!("{why}: it was ignored and rebuilt."));
            None
        }
        _ => None,
    };
    let now = pieces(graph);
    let (now_pages, old_pages) = (by_page(now.iter().map(|p| (p.page.as_str(), p.hash))), old.as_ref().map(|o| by_page(o.entries.iter().map(|e| (e.page.as_str(), e.hash)))).unwrap_or_default());
    done.pages = now_pages.len();
    done.pieces = now.len();
    done.new = now_pages.keys().filter(|p| !old_pages.contains_key(*p)).count();
    done.changed = now_pages.iter().filter(|(p, h)| old_pages.get(*p).is_some_and(|o| o != *h)).count();
    done.gone = old_pages.keys().filter(|p| !now_pages.contains_key(*p)).count();

    let mut known: HashMap<u64, Vec<f32>> = HashMap::new();
    if let Some(old) = &old {
        for (i, e) in old.entries.iter().enumerate() {
            known.entry(e.hash).or_insert_with(|| old.vector(i).to_vec());
        }
    }
    let mut dims = old.as_ref().map_or(0, |o| o.dims);
    let mut seen = std::collections::HashSet::new();
    let wanted: Vec<&Piece> = now.iter().filter(|p| !known.contains_key(&p.hash) && seen.insert(p.hash)).collect();
    for (b, batch) in wanted.chunks(BATCH).enumerate() {
        let texts: Vec<&str> = batch.iter().map(|p| p.text.as_str()).collect();
        let vectors = embedder.embed(&texts)?;
        for (p, v) in batch.iter().zip(vectors) {
            if dims != 0 && v.len() != dims {
                return Err(format!("{model} gave vectors of {} numbers where the index has {dims}: run `delve index --rebuild`.", v.len()));
            }
            dims = v.len();
            known.insert(p.hash, normal(v));
            done.embedded += 1;
        }
        progress((b * BATCH + batch.len()).min(wanted.len()), wanted.len());
    }
    let entries: Vec<Entry> = now.iter().map(|p| Entry { page: p.page.clone(), n: p.n, heading: p.heading.clone(), hash: p.hash }).collect();
    if let Some(old) = old.filter(|o| o.entries == entries) {
        return Ok((old, done));
    }
    let vectors = now.iter().flat_map(|p| known[&p.hash].iter().copied()).collect();
    let index = Index { model, dims, library: canonical(library), built_at: crate::clock::wall(), entries, vectors };
    index.save(library)?;
    done.wrote = true;
    Ok((index, done))
}

/// The vector scaled to length 1, so a dot product is the cosine.
pub(super) fn normal(mut v: Vec<f32>) -> Vec<f32> {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 {
        v.iter_mut().for_each(|x| *x /= length);
    }
    v
}
