//! deadsh0w's binary: a thin shell over the library.
//!
//! All of the work lives in `deadsh0w::cli` and `deadsh0w::server`; the binary
//! only gathers the process arguments and hands them to [`deadsh0w::main_entry`].

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::ExitCode::from(deadsh0w::main_entry(args))
}

#[cfg(test)]
mod tests {
    #[test]
    fn main_delegates_to_the_cli() {
        // The test harness's own arguments are not a deadsh0w subcommand, so
        // this renders a default frame and returns success without exiting.
        let code = super::main();
        assert_eq!(code, std::process::ExitCode::from(0));
    }
}
