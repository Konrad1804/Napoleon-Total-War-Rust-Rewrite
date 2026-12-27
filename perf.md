# Bundle perf: two measured performance fixes, one commit each
Base: origin/dev. Push: claude/perf. Card id on the second line of each commit message. All gains below are inferred from samples: do not
claim a speed-up you did not measure. Paths relative to crates/.
1. perf-aiworld (end turn, about 0.4 s): `AiWorld::from_model_for` (ntw_ai campaign/world.rs ~254) is 64 % of the turn. `region_effect_set`
   (ntw_sim campaign/economy.rs ~1363) sums the governing faction's effects again for every region, twice per region, although `fx`
   (world.rs ~259) already holds them. Pass the computed effects into public order and construction options and build one set per region.
   Results must be bit-identical: keep the f32 summation order. Add a test comparing the old and new path for every region.
2. perf-grid (campaign load, about 2/3 of it): `grid_from_pathfinding` (ntw_campaign pathing.rs ~62) calls `RegionMap::region_at`
   (ntw_formats campaign_map.rs ~648), which tests every triangle, for each border cell. Rasterise the regions once (`rasterise_region`
   exists) and look border cells up. The first region wins on shared edges exactly as `region_at` does. Test: grid equal cell by cell
   against the old path on a synthetic map with shared edges.
