//! deadsh0w's binary: a thin shell over the library.
//!
//! All of the work lives in `deadsh0w::app` (the window) and `deadsh0w::cli`
//! (the offline render); the binary only gathers the process arguments and
//! hands them to [`deadsh0w::main_entry`].

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::ExitCode::from(deadsh0w::main_entry(args))
}
