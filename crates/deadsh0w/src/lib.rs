//! deadsh0w (DEADSHOW): the deadguild renderer app.
//!
//! The binary is a thin shell over this library: [`main_entry`] opens the
//! window for a bare `deadsh0w`, and dispatches subcommands (`render`, a viz
//! name) to [`cli`]. The window opens to the show screen ([`show_screen`]:
//! auto-pilot on air), with the sources screen ([`sources`]) and the cut
//! editor ([`app`]) beside it: egui draws the controls and the renderer draws
//! live to the window.

pub mod app;
pub mod cdb;
pub mod channel;
pub mod cli;
pub mod deck;
pub mod listener;
pub use prodjlink;
pub mod readings;
pub mod rekordbox;
pub mod show;
pub mod show_screen;
pub mod sources;
pub mod theme;

/// The binary's entry point: a bare `deadsh0w` opens the window; a subcommand
/// goes to the CLI.
///
/// Returns the process exit code (0 on success, 1 on a window/render failure,
/// 2 on a missing render output path), so the real `main` can pass it to
/// [`std::process::exit`] without any of the logic living in the binary.
pub fn main_entry(args: Vec<String>) -> u8 {
    if args.is_empty() {
        return match app::run() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("deadsh0w: window failed: {e}");
                1
            }
        };
    }
    cli::run(&args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_entry_routes_subcommands_to_the_cli() {
        // A viz name renders a frame summary.
        assert_eq!(main_entry(vec!["sand".to_string()]), 0);
        // `render` without an output is a usage error.
        assert_eq!(main_entry(vec!["render".to_string()]), 2);
    }
}
