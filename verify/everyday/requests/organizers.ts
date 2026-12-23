// parts that keep things in order
import { pullOf } from "../hold.ts";
import type { Request } from "../request.ts";
import { block, together } from "../shapes.ts";
import { coins, sized } from "../things.ts";
import { tilted } from "../hold.ts";
import { STILL, type Vec } from "../../ladder/vec.ts";

const stack = (name: string, across: number, thick: number) => ({ name, ...coins(across, thick), pose: "a stack of 20 of them, standing. The middle of its underside is at the origin" });
/** A drawer that is 420 mm long inside, 300 mm wide and 90 mm deep */
const drawer = (long: number) => together(block([-160, -long / 2 - 12, -8], [160, long / 2 + 12, 0]), block([-160, long / 2, 0], [160, long / 2 + 12, 90]), block([-160, -long / 2 - 12, 0], [160, -long / 2, 90]), block([-162, -long / 2, 0], [-150, long / 2, 90]), block([150, -long / 2, 0], [162, long / 2, 90]));

export const organizers: Request[] = [{
  id: "coin-holder", sort: "organizer", title: "Coin holder for a market stall",
  ask: "I sell honey at a market and I'm tired of digging for change. I need a holder for euro coins that stands on the table: 2 euro, 1 euro and 50 cent, about 20 of each, each kind in its own place. It has to be quick to grab a few coins, and it shouldn't tip over when I do.",
  things: [stack("2 euro coins", 25.75, 2.2), stack("1 euro coins", 23.25, 2.33), stack("50 cent coins", 24.25, 2.38)],
  rules: [
    ...["2 euro coins", "1 euro coins", "50 cent coins"].map((what) => ({ id: `keeps the ${what}`, kind: "held" as const, what, ways: [[0, 0, -1] as Vec, ...tilted(12, 8)], most: 12, why: "a push at the table must not spill the coins" })),
    { id: "does not tip over", kind: "stands", degrees: 12, with: ["2 euro coins", "1 euro coins", "50 cent coins"], why: "full of coins" },
    { id: "does not tip over empty", kind: "stands", degrees: 12, with: [], why: "it is light then" },
  ],
  judge: ["Can fingers reach the coins without tipping the holder?", "Is it clear which coin goes where, by size or by a mark?"],
}, {
  id: "drawer-divider", sort: "large", title: "Divider for a long drawer",
  ask: "My kitchen drawer is 420 mm long from front to back on the inside, 300 mm wide and 90 mm high. I want one divider that goes all the way from front to back, so that the spatulas stay on one side. It should stand there by itself, without glue or screws. My printer can't print anything that long, so it will have to come in pieces that hold together.",
  things: [{ name: "drawer", fixed: true, ...sized(drawer, 419, 421), room: 0.05, pose: "the drawer. The middle of its floor is at the origin with the floor at z = 0, and its long side goes along y" }],
  rules: [
    { id: "goes from front to back", kind: "own", wanted: "412 to 419 mm long, and 40 to 90 mm high", why: "a drawer is off by up to 1 mm, and nothing should slip through at the ends", look: (scene) => {
      const { size, high } = scene.size();
      return { ok: size[1] >= 412 && size[1] <= 419 && high[2] >= 40 && high[2] <= 90, measured: `${size[1].toFixed(1)} mm long, ${high[2].toFixed(1)} mm high` };
    } },
    { id: "nothing slips through", kind: "own", wanted: "no hole of more than 15 mm along the drawer, 10, 20 and 35 mm above its floor", why: "it has to keep the spatulas on one side all the way", look: (scene) => {
      const { low, high } = scene.size(), trees = scene.parts.map((p) => p.body.tree);
      let widest = 0;
      for (const z of [10, 20, 35]) for (let y = low[1] + 1, open = 0; y < high[1]; y += 1) {
        open = trees.some((tree) => tree.stretches([low[0] - 1, y, z], [high[0] + 1, y, z]).some((s) => s.depth > 0)) ? 0 : open + 1;
        widest = Math.max(widest, open);
      }
      return { ok: widest <= 15, measured: widest ? `a hole of ${widest} mm` : "no hole" };
    } },
    { id: "stands by itself", kind: "stands", degrees: 8, with: [], why: "spatulas lean on it" },
    { id: "the pieces hold together", kind: "own", wanted: "no piece can be pulled off level by more than 2 mm, along or across the drawer", why: "it is lifted out in one go for cleaning", look: (scene) => {
      const loose = scene.parts.filter((part) => {
        const still = scene.parts.filter((p) => p !== part).map((p) => ({ tree: p.body.tree }));
        return still.length === 0 || pullOf(part.body, STILL, still, [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]], 2.5) > 2;
      });
      return { ok: scene.parts.length > 1 && loose.length === 0, measured: scene.parts.length < 2 ? "it is one piece" : loose.length ? `${loose.map((p) => p.name).join(", ")} can be pulled off` : "they hold" };
    } },
  ],
  judge: ["Is it easy to see how the pieces go together?"],
}];
