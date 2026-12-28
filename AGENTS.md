# deadsh0w

deadsh0w (DEADSHOW) is a desktop app — the deadguild renderer — that builds on
linux and mac. How to work in this repo: merge through `hive mq` only; `sh test.sh`
is the test; repo.json says the rest.

- Build and test via cargo: `cargo build` and `cargo test` (the gate, `sh test.sh`, runs `cargo fmt --check`, `cargo clippy -D warnings`, and `cargo test`; on wing1, cargo comes from nix when it is not already on `PATH`).
- Where work is made: ctx terms/operations.md (headless agents in worktrees, csquared in their own checkout, everything through hive mq).
