# Integrate finished branches
Base: origin/claude/pr-int if it exists, else origin/dev. Push: claude/int-1. Upstream pull request commits on the base are already reviewed.
Branches, in this order; use those that exist on origin, list the missing ones in the report:
s11-45fd30, sp-9998f5, sp-d5aa07, sp-582fd3, s11-52c12d, s6-072e5a, s5-2244b0, s11-34725c, easy-a, easy-b, easy-c, s12-778157, bl-3, perf (all under origin/claude/).
s12-93afe6 is NOT taken: pull request 4 in the base does the same. s12-778157 also touches the user folder: keep the base's lookup.
For each branch:
1. Review its own commits (`git log -p <merge-base>..<branch>`) as someone who did not write them: does it do what its message says, is
   vanilla behaviour kept, silent failures, duplicated rules, allocations on hot paths, comments still true, tests meaningful?
2. Sound: cherry-pick its commits onto claude/int-1 (keep them separate). Resolve conflicts so that both intentions survive; if you
   cannot be sure, leave the branch out. A small clear defect: fix it in an extra commit "fix <card>: ...". A real defect: leave the
   branch out and describe it (file:line, what fails, fix).
Then run cargo test and cargo clippy --all-targets for all touched crates, one crate at a time, and fix what the combination broke.
Write REVIEW-int-1.md at the root of the branch in ONE LAST separate commit (it will be dropped before merging): per branch one
line taken / fixed / left out with the reason, test counts, what needs game data or an in-game check.
