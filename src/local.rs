//! Search by meaning through a local Ollama (step 10.1a): pages close in
//! meaning even when they share no words. Delve is only Ollama's client:
//! no model runs in Delve. Every page but a list page gets a vector
//! (`pieces`), kept in an index under the state folder (`index`), never in
//! the library; `near` and `meaning_dupes` read it. Only a loopback
//! `http://` endpoint is used, so no page text leaves the machine.

//!
//! `delve query` (step 10.1b) reads the same index: the pages closest to
//! a question (`query`), a local chat model's answer from them (`chat`),
//! and every cite in it checked against the library (`cite`), then each
//! claim against the words of the note it cites (`claims`).

mod chat;
mod cite;
mod claims;
#[doc(hidden)]
pub mod fake;
mod index;
mod near;
mod ollama;
mod pieces;
mod query;

pub use chat::{parse_chat_reply, Chat, NUM_CTX};
pub use cite::{check, cites_in, sentences, sides, sources, Cite, Mark, Sentence, SideBlock, Source};
pub use claims::{check_claims, to_check, ClaimCheck, ClaimChecks, Finding, Part, Says, CHECK_LIMIT, REACHED};
pub use index::{index_path, last_model, library_key, load, update, Entry, Index, Loaded, Update, VERSION};
pub use near::{meaning_dupes, near, Near};
pub use ollama::{endpoint, parse_embed_reply, Ollama};
pub use pieces::{pieces, text_hash, Piece};
pub use query::{find, nothing, prompt, Found, Passage, Prompt, DEFAULT_LIMIT, PAGES_BUDGET, RULES};

/// The embedding model when neither `--model` nor an earlier index names
/// one. Measured on a library of about 1,500 pages against
/// nomic-embed-text: it ranked known duplicates higher and scored
/// unrelated pages lower, so close pairs stand out.
pub const DEFAULT_MODEL: &str = "bge-m3";

/// Two short pages at or over this cosine are listed by `delve dupes
/// --meaning`. Set for bge-m3 (unrelated pages there score about 0.45,
/// at most about 0.6); another model scores on its own scale.
pub const DUPES_THRESHOLD: f32 = 0.86;

/// How many texts go to Ollama in one call (measured: the size barely
/// changes the time, as Ollama embeds one text after another).
pub const BATCH: usize = 16;

/// What makes vectors from text: Ollama, or a test's fake.
pub trait Embedder {
    /// The model's name, as the index records it.
    fn model(&self) -> &str;
    /// Ok when the model can answer now; else one sentence with the fix.
    fn ready(&self) -> Result<(), String>;
    /// One vector per text, in order.
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String>;
}

/// A question whose best page scores under this gets "the library has
/// nothing on this", and no chat call. Set for bge-m3 on a library of
/// about 1,500 pages: 20 questions it answers scored 0.61 to 0.81 at best,
/// 20 it has nothing on 0.40 to 0.49; this is the middle of the gap.
pub const NOTHING_THRESHOLD: f32 = 0.55;

/// The chat model `delve query` asks when `--chat` names none. Of four
/// tried on 10 questions it had the most cites that check out, left no
/// sentence uncited, and said plainly when the pages didn't answer (the
/// faster gemma4:e4b didn't), at about 7 s an answer on a 12 GB card.
pub const DEFAULT_CHAT_MODEL: &str = "qwen3.5:9b";

/// The model that checks an answer's claims, whatever `--chat` names. Of
/// the four tried on made-up claims with known answers it got the most
/// right. It also answers by default, so the two can share a blind spot.
pub const CHECK_MODEL: &str = "qwen3.5:9b";

#[cfg(test)]
mod tests;
#[cfg(test)]
mod query_tests;
