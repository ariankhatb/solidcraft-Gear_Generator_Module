# Unified engine idea and market viability (discussion 2026-12-02)

Figures and examples here are from general knowledge, not sourced; verify before relying on them.

## Unified engine idea
Shared core: one material field (voxel or SDF) where every cell carries
material properties (density, strength, moisture, grain/fibre direction).
- Digging, carving, chopping, splitting are all "remove volume subject to
  material strength": one edit operation.
- Support/collapse: one stability check (does this chunk still connect to
  something strong?). Covers tree falling, dirt-hut walls, cut banks.
- Buoyancy for rafts: voxelise the object, sum displaced volume.
- Weathering: one moisture/erosion pass over the same field.
Candidate solver families: Material Point Method (soil, snow, wood bending,
fracture in one framework; heavy), position-based dynamics (cheaper, stable),
voxel + rigid bodies (Teardown style).
Risks: a single solver for everything tends to be mediocre at each job and
expensive at map scale. Likely better: one shared data model and edit API, with a
few cheap specialised solvers on top (granular soil, beam/hinge trees, shallow
water for rivers, spring-node graphs for nets).

## Market view
- Survival-crafting is one of Steam's biggest genres (Valheim, Rust, The Forest /
  Sons of the Forest, Subnautica, Green Hell, Project Zomboid, The Long Dark).
- Destruction and terrain deformation sell as spectacle (Teardown, Deep Rock
  Galactic, Astroneer).
- Realistic bushcraft is a smaller, passionate niche; "Alone" has a real TV
  audience but no obvious game.
- Risks: crowded genre, most Steam games earn little, simulation depth is hard
  to show in a trailer, scope is large.
- Mitigation: build a small vertical slice (felling a tree in wind, digging and
  weathering a dirt hut), cut short clips for social media, gather wishlists,
  demo at a Steam Next Fest, then decide on early access.
