// every target and its reference model
import type { Target } from "./facts.ts";
import type { Model } from "./models/kit.ts";
import { level1 } from "./targets/level1.ts";
import { level2 } from "./targets/level2.ts";
import { level3 } from "./targets/level3.ts";
import { level4 } from "./targets/level4.ts";
import { level5 } from "./targets/level5.ts";
import { level6 } from "./targets/level6.ts";
import { level7 } from "./targets/level7.ts";

export const targets: Target[] = [...level1, ...level2, ...level3, ...level4, ...level5, ...level6, ...level7];

export function targetOf(id: string): Target {
  const found = targets.find((target) => target.id === id);
  if (!found) throw new Error(`no part "${id}" in the ladder. There are ${targets.map((t) => t.id).join(", ")}`);
  return found;
}

/** Loads the reference model. The checker itself never does, so it needs no geometry kernel */
export async function modelOf(target: Target): Promise<Model | undefined> {
  const file = await import(`./models/level${target.level}.ts`);
  return file[`level${target.level}`][target.id];
}
