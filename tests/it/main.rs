//! The tests of the built program, all in one of their own.
//!
//! Each file here was once a program of its own: linked apart, and run after
//! the one before it had finished, however few of the machine's cores that one
//! kept busy at its end. In one program they are linked once and share the
//! cores to the last test. One file of them runs with
//! `cargo test --test it queue::`.

mod common;
mod numbers;
mod old_record;

mod adopt;
mod answers;
mod asks;
mod card;
mod card_activity;
mod changes;
mod checks;
mod cli;
mod code;
mod connect;
mod copies;
mod corrections;
mod damaged;
mod days;
mod desk;
mod exits;
mod export;
mod fit;
mod folder;
mod gate;
mod go;
mod handoff;
mod history;
mod hubview;
mod incoming;
mod installers;
mod json_contract;
mod later;
mod lessons;
mod line;
mod links;
mod mcp;
mod milestone;
mod moves;
mod names;
mod names_typed;
mod newer_record;
mod one_skill;
mod owner;
mod pages;
mod plan;
mod profile;
mod prose;
mod queue;
mod refactor;
mod registry;
mod reimport;
mod release_consistency;
mod release_due;
mod renumber;
mod report;
mod retire;
mod rules;
mod search;
mod session;
mod shipped;
mod snooze;
mod status;
mod sync;
mod tail;
mod theme;
mod today;
mod tray;
mod unwritten;
// No build goes out for an Intel Mac, so there is nothing to update to there;
// CI has such machines, and checks the rest on them.
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
mod update;
mod whole_hub;
mod why;
mod wishes;
