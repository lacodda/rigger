//! Why something asked for did not come about.
//!
//! The page says it in the language of the person in front of it, so what it
//! has words for comes as a kind. What the record itself refuses comes in the
//! words the command line would have printed.

use rigger::releases::Unanswered;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Problem {
    /// The record refused, in its own words.
    Refused { said: String },
    /// Nothing answered where the releases are.
    NoAnswer { cause: String },
    /// GitHub takes no more questions from this address for now.
    AskedTooOften,
    /// What came down is not signed with rigger's key.
    NotSigned,
    /// This copy was put here by no installer, and none replaces it.
    NotInstalled,
    /// There is nothing newer to install.
    NothingNewer,
    /// It came down and could not be put in place.
    NotPutInPlace { cause: String },
}

impl From<anyhow::Error> for Problem {
    fn from(cause: anyhow::Error) -> Self {
        Self::Refused { said: format!("{cause:#}") }
    }
}

impl From<Unanswered> for Problem {
    fn from(why: Unanswered) -> Self {
        match why {
            Unanswered::NoAnswer(cause) => Self::NoAnswer { cause },
            Unanswered::AskedTooOften => Self::AskedTooOften,
        }
    }
}

pub type Result<T> = std::result::Result<T, Problem>;

/// Does `work` away from the thread that draws the window.
pub(crate) async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(done) => done,
        Err(cut) => Err(Problem::Refused { said: cut.to_string() }),
    }
}
