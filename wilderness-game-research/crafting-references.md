# Free-form, simulated crafting

Goal: no crafting table. You carve a spoon yourself; its real shape decides how
it works (a flat spoon cannot hold soup). Items are simulated objects, not recipes.

Engine implication: crafted items are geometry in the same material field as
terrain. "Does it hold liquid" = fluid/volume test on the actual shape;
"is it sharp", "does it float", "will it snap" = properties computed from shape
plus material, never from a recipe flag.

## Closest references found (2026-12-02)
- Primitier (VR): cut and bond wood/stone freely; physics decides behaviour and
  damage. Closest match. https://kotaku.com/games/primitier
- Vintage Story: adze carving mode removes material step by step (dugout canoe);
  grid-based, not free-form. https://www.vintagestory.at/forums/topic/294-new-tool-the-adze-2-new-items-the-dugout-canoe-and-the-log-wooden-pestle
- Woodwork Simulator Prototype: realistic woodworking, not survival.
  https://80.lv/articles/indie-dev-shows-a-prorotype-of-a-woodworking-game-and-it-s-amazing
- Sons of the Forest: praised for tactile crafting (still recipe-based).
  https://www.nme.com/?p=3403809
- Design warning from a woodworking-game dev: too-realistic cutting resistance
  gets annoying. Balance realism against fun.
- PC Gamer, "the worst part of crafting games is the crafting":
  https://pcgamer.com/games/survival-crafting/somehow-the-worst-part-of-crafting-games-is-the-crafting
