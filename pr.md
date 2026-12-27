# Take over the three open upstream pull requests
Base: origin/dev. Push: claude/pr-int. The branches origin/claude/pr-4, pr-6, pr-8 are the open pull requests of the upstream project, by another
contributor. Keep their commits and authors (merge, do not squash or rewrite). Read their diffs before building; report anything that
does not belong to the feature (build scripts, new dependencies, network or file access outside the game) instead of merging it.
Order: pr-4 (Linux install and user folders, approved upstream), pr-8 (battle cutscenes, approved), pr-6 (battle mouse orders, changes requested).
- Conflicts with dev come from our own Linux path fixes and battle changes: both intentions survive; use the PR's one install lookup.
- pr-6 and pr-8 conflict in BATTLE_FIDELITY.md: keep sections 59.6 to 59.9 in order.
- pr-6, the two open points, one extra commit: `side_results` was inserted under `refresh_facts`' doc comment (battle/hud.rs), give each its own;
  `prune_selection` needs a PROVISIONAL tag (when the original drops a destroyed, routed-off or held-back unit from the selection, and whether
  scripts hear `selection(id, false)`, is untraced), and the review-fix note in section 59.6 says the same.
Then cargo test and clippy for every crate the merges touch, one crate at a time, -p napoleon included.
