# Architecture plan (draft 1, 2026-12-02)

Goal: one shared world model that every system reads and writes, with a few
cheap specialised solvers on top, so digging, carving, felling, weathering and
crafting are the same operations on the same data.

## 1. The world model (the core)
**Material field.** The world is chunks of a sparse voxel/SDF grid.
- Large-scale terrain: heightfield (cheap, huge areas).
- Where the player edits or carves: switch that area to voxels (hybrid).
- Small objects (spoon, bowl, axe handle): their own high-resolution voxel grids
  (e.g. 2-5 mm cells), same format.
Each cell stores: material id, density, moisture, compaction, temperature,
grain direction (wood), damage. Materials are data (a table of strength,
cohesion, angle of repose by moisture, burn point, buoyancy...), not code.

**Edits.** Every change (dig, chop, carve, place dirt) is one operation:
"remove or add volume along a tool's swept shape, limited by force vs material
strength and grain". Saves store edits as deltas over a procedurally generated
base world, so saves stay small.

## 2. Solvers on top of the field
| Solver | Method | Rate | Notes |
|---|---|---|---|
| Soil and gravel | cellular automaton for slumping, angle of repose from material + moisture + compaction | active cells only, GPU compute | dirt piles, cut banks collapse, footprints compact soil |
| Water | shallow-water "pipe model" on the heightfield | GPU, per frame near player | rivers, rain run-off, pooling; freezes in winter |
| Erosion and weathering | hydraulic erosion coupled to water; slow rain/freeze-thaw pass that lowers cohesion of exposed earth | slow tick (seconds to minutes) | a dirt hut wears down |
| Rigid bodies | off-the-shelf physics engine | per frame | anything that detaches (log, rock, raft) becomes a rigid body; voxels -> compound collider |
| Structure | connectivity graph + simple stress estimate | on edit | "is this still held up?" for walls, overhangs, trees |
| Trees | trunk as a chain of beam segments with cross-section; chopping removes area at the cut; fall when bending load (lean + weight + wind) exceeds remaining wood; hinge from notch geometry decides direction | on chop + per frame while falling | realistic felling, barber-chair, wind surprises |
| Wind | coarse 3D grid with gusts, shaped by terrain | slow | drives trees, fire, wind chill, scent for animals |
| Heat and fire | coarse temperature grid; fire spreads by fuel and moisture | slow | player body-heat model reads it |
| Ropes, nets | position-based dynamics chains; knots as constraints | per frame when active | net mesh size emerges from how it is tied |
| Liquids in objects | cheap test: flood-fill the object's real shape for cup volume; small particle sim only when spilling | on use | flat spoon holds no soup |

## 3. Crafting = shaping real geometry
- No recipes. A crafted item is a voxel object with materials.
- Its function is computed from shape + material: capacity (flood fill),
  sharpness (edge curvature), buoyancy (displaced volume), strength (cross-sections),
  insulation (thickness, material).
- Input: mouse/controller motion drives the tool; speed, angle and pressure decide
  the cut. Fatigue, cold hands and skill add wobble. No AI needed here; it is a
  geometry tool. Add assist modes so it is not tedious.
- Wood splits along grain; green vs seasoned wood behaves differently.

## 4. Animals and ecology
- Behaviour: utility AI or behaviour trees with needs (food, water, safety, mating,
  season). Proven, cheap, predictable. Learned models are optional later.
- Senses: sight (line of sight), sound, scent carried by the wind grid.
- Tracking emerges from the world: animals write footprints, broken twigs,
  droppings into the soil/snow field; rain and time erase them.
- Movement: navigation rebuilt locally when terrain changes; procedural animation
  + IK for feet on uneven ground. Optional later: small learned locomotion
  policies.
- Ecology: seasons drive plant growth, fish runs, migrations, ice.
- Where modern AI models could help: animation (motion matching), optional
  narration/journal text. Not needed for the core loop.

## 5. Scale, time and performance
- Simulate fully only near the player; distant regions get statistical updates.
- When returning to an area after N days, apply weathering/growth analytically
  for the elapsed time instead of simulating every tick.
- Heavy solvers on GPU compute; the rest on a CPU job system.
- Meshing: dual contouring or marching cubes per dirty chunk, off the main thread.

## 6. Milestones (vertical slice first)
1. Dig and pile dirt with slumping and moisture (heightfield + voxels).
2. Fell a tree per chop, with hinge and wind.
3. Water: a stream that erodes a bank you dug.
4. Carve a spoon; it holds or spills soup.
5. Survival loop: hunger, cold, fire, the burning-cabin opening.
6. One animal with senses and tracks.
Ship 1-3 as short clips to test interest (wishlists) before building more.

## Recommended stack
Unity (C#) with Burst/Jobs and HLSL compute shaders: fastest route for a small
team to a shippable Steam game, good tooling, physics built in. Keep the
simulation code engine-agnostic (compute shaders + plain data) so the engine can
change later. Alternatives: Unreal (C++), if C++ is comfortable; Godot 4 with
C++ extensions (open source); Rust + Bevy (great language, but editor,
animation and tooling are far less mature for a large 3D game).

## Ground rule
Learn from other games by playing and observing them and from public talks and
papers. Do not decompile or extract code or assets from other games
(including Dirt Town).
