// builds the reference model of one part and its wrong versions, and checks them all
// node test-one.ts PART [--full]
import { mkdirSync } from "node:fs";
import { check, FULL, QUICK, readDelivery, type Delivery } from "./facts.ts";
import { modelOf, targetOf } from "./ladder.ts";
import { writeStl } from "./mesh.ts";

const [id, option] = process.argv.slice(2);
const target = targetOf(id), model = await modelOf(target);
let bad = false;
const say = (ok: boolean, text: string) => { bad ||= !ok; console.log(`${ok ? "ok  " : "FAIL"} ${id}: ${text}`); };
const start = performance.now();
if (!model) say(false, "has no reference");
else {
  const { COARSE, FINE, trianglesOf } = await import("./models/kit.ts");
  const deliver = (folder: string, shapes: ReturnType<typeof model.build>, fineness = FINE) => {
    mkdirSync(folder, { recursive: true });
    for (const file of target.files) writeStl(`${folder}/${file}.stl`, trianglesOf(shapes[file], fineness));
    return readDelivery(target, folder);
  };
  const base = new URL(`../../out/ladder/${id}/`, import.meta.url).pathname;
  const effort = option === "--full" ? FULL : QUICK;
  const passes = (name: string, delivery: Delivery) => {
    const results = check(target, delivery, effort), wrong = results.filter((r) => !r.ok);
    say(wrong.length === 0, `${name} holds ${results.length - wrong.length} of ${results.length} facts, ${[...delivery.solids.values()].reduce((sum, s) => sum + s.triangles.length / 9, 0)} triangles`);
    for (const r of wrong) console.log(`       ${r.id}\n         wanted   ${r.wanted}\n         measured ${r.measured}`);
    return results;
  };
  const results = passes("reference", deliver(`${base}reference`, model.build()));
  // a correct part may come as the coarsest mesh that the ladder allows
  passes("coarse reference", deliver(`${base}coarse`, model.build(), COARSE));
  // the volumes in the targets are worked out from the sizes by hand, so a close match confirms both
  for (const fact of target.facts) if (fact.kind === "volume" && fact.range[1] / fact.range[0] < 1.07) {
    const hand = (fact.range[0] + fact.range[1]) / 2, mesh = Number(results.find((r) => r.id === fact.id)!.measured);
    if (Math.abs(mesh / hand - 1) < 0.005) console.log(`sure ${id}: ${fact.piece} has ${mesh} mm³, and ${hand.toFixed(1)} mm³ worked out from its sizes`);
  }
  for (const [flaw, { what, caughtBy }] of Object.entries(model.flaws)) {
    const failed = check(target, deliver(`${base}wrong-${flaw.replaceAll(" ", "-")}`, model.build(flaw)), QUICK).filter((r) => !r.ok).map((r) => r.id);
    const missed = caughtBy.filter((f) => !failed.includes(f)), extra = failed.filter((f) => !caughtBy.includes(f));
    say(failed.length > 0 && !missed.length && !extra.length, `refused because ${what}${missed.length ? `, but not by ${missed.join(", ")}` : ""}${extra.length ? `, but also by ${extra.join(", ")}` : ""}`);
  }
}
if (process.env.LADDER_TIME) console.log(`     ${id}: ${((performance.now() - start) / 1000).toFixed(1)} s`);
process.exitCode = bad ? 1 : 0;
