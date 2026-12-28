//! The page's types, generated from the Rust ones that cross to it.
//!
//! Every argument and answer of every command, with everything it is made of,
//! is exported into a temporary directory and compared file by file with
//! `src/lib/api/generated/`. A type that changed on one side alone fails here;
//!
//!     RIGGER_BLESS=1 cargo test -p rigger-desktop --test bindings
//!
//! writes the folder anew. An ordinary run writes nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ts_rs::{Config, TS};

fn generated() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("src/lib/api/generated")
}

fn export_all(dir: &Path) {
    let config = Config::from_env().with_out_dir(dir);
    macro_rules! export {
        ($($ty:ty),* $(,)?) => { $(<$ty as TS>::export_all(&config).unwrap();)* };
    }
    export!(
        rigger::window::RecordAt,
        rigger::window::Face,
        rigger::window::Inbox,
        rigger::window::Answer,
        rigger::window::Row,
        rigger::window::Turn,
        rigger::window::Plan,
        rigger::window::Stood,
        rigger::window::OfTask,
        rigger::window::Shelf,
        rigger::window::Reading,
        rigger::window::Whole,
        rigger::window::Kept,
        rigger::window::Journal,
        rigger::window::Lane,
        rigger::window::Went,
        rigger::window::CommandLine,
        rigger_desktop::problem::Problem,
        rigger::releases::Channel,
        rigger_desktop::updates::NewRigger,
    );
}

/// The files under `dir` by name, line endings aside.
fn files(dir: &Path) -> BTreeMap<String, String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| {
            let text = std::fs::read_to_string(entry.path()).unwrap().replace("\r\n", "\n");
            (entry.file_name().to_string_lossy().into_owned(), text)
        })
        .collect()
}

#[test]
fn the_pages_types_are_the_ones_rust_sends() {
    let fresh = tempfile::tempdir().unwrap();
    export_all(fresh.path());
    let (fresh, kept) = (files(fresh.path()), files(&generated()));
    assert!(!fresh.is_empty(), "nothing was exported");
    if std::env::var_os("RIGGER_BLESS").is_some() {
        let _ = std::fs::remove_dir_all(generated());
        std::fs::create_dir_all(generated()).unwrap();
        for (name, text) in &fresh {
            std::fs::write(generated().join(name), text).unwrap();
        }
        return;
    }
    let stale: Vec<&String> = fresh.keys().chain(kept.keys()).filter(|name| fresh.get(*name) != kept.get(*name)).collect();
    assert!(
        stale.is_empty(),
        "the page's types are behind the Rust ones: {stale:?}\nRIGGER_BLESS=1 cargo test -p rigger-desktop --test bindings"
    );
}
