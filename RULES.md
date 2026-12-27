# Rules for every cloud worker
You work on a fork of a Rust remake of Napoleon: Total War. Your task file names the base branch, the branch to push and the task.
- Check the base branch out first, then read its CLAUDE.md (section "Outside contributors" applies).
- Setup: Rust 1.95+ (`rustup update stable`). For `-p napoleon`: `apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev`.
  Disk is small: build only the crates you touch; if it runs out, `CARGO_PROFILE_DEV_DEBUG=0`.
- No game files, no Ghidra, no graphics. Tests that need game data skip themselves: never claim they ran, never claim an in-game check.
  Never guess the original exe's behaviour: tag what is ours PROVISIONAL, or skip and report.
- Smallest change that fully does the task, a test where meaningful, no `cargo fmt`, no new dependencies.
- Do not edit .github/, .mcp.json, CLAUDE.md, AGENTS.md, tools/, docs/BACKLOG.md, docs/HANDOFF.md. No personal names, emails or paths.
- Finish: cargo test and cargo clippy --all-targets for the touched crates; push only to the branch your task names. No pull request,
  never push to dev, main or claude/queue, nothing to the upstream repository. End with a report of at most 120 words.
