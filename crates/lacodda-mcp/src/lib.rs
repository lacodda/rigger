#![doc = include_str!("../README.md")]

mod arguments;
mod server;
mod stdout;
mod tool;

pub use server::{PROTOCOL_VERSIONS, ProtocolError, Server, Session, Waiting};
pub use tool::{Answer, Call, Client, Tool};
