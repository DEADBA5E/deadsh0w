# deadsh0w

How to work in this repo: merge through `hive mq` only; `sh test.sh` is the test; repo.json says the rest.

- Build and test via cargo: `cargo build` and `cargo test` (the gate, `sh test.sh`, runs both; on wing1, cargo comes from nix when it is not already on `PATH`).
- Where work is made: ctx terms/operations.md (headless agents in worktrees, csquared in their own checkout, everything through hive mq).
