//! deadsh0w (DEADSHOW): the deadguild renderer app.
//!
//! The binary is a thin shell over this library: [`main_entry`] parses the
//! process arguments and dispatches to [`cli`] or [`server`]. Everything
//! testable lives here so the gate can cover it all.

pub mod cdb;
pub mod cli;
pub mod deck;
pub mod prodjlink;
pub mod rekordbox;
pub mod server;
pub mod show;

/// The binary's entry point: dispatch the process arguments to the CLI.
///
/// Returns the process exit code (0 on success, 1 on a serve/render failure,
/// 2 on a missing render output path), so the real `main` can pass it to
/// [`std::process::exit`] without any of the logic living in the binary.
pub fn main_entry(args: Vec<String>) -> u8 {
    cli::run(&args)
}
