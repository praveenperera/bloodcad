// builds one version of a reference model and checks it
// node test-one.ts PART reference|coarse|FLAW [--full]
import { mkdirSync, rmSync } from "node:fs";
import { check, FULL, QUICK, readDelivery } from "./facts.ts";
import { modelOf, targetOf } from "./ladder.ts";
import { writeStl } from "./mesh.ts";
import { COARSE, FINE, trianglesOf } from "./models/kit.ts";

const [id, version, option] = process.argv.slice(2);
const target = targetOf(id), model = await modelOf(target);
if (!model) throw new Error(`${id} has no reference model`);
const flaw = version === "reference" || version === "coarse" ? undefined : model.flaws[version];
if (!flaw && version !== "reference" && version !== "coarse") throw new Error(`${id} has no version "${version}"`);

const say = (ok: boolean, text: string) => { if (!ok) process.exitCode = 1; console.log(`${ok ? "ok  " : "FAIL"} ${id}: ${text}`); };
const start = performance.now();
const folder = new URL(`../../out/ladder/${id}/${flaw ? "wrong-" : ""}${version.replaceAll(" ", "-")}`, import.meta.url).pathname;
rmSync(folder, { recursive: true, force: true });
mkdirSync(folder, { recursive: true });
const shapes = model.build(flaw && version);
for (const file of target.files) writeStl(`${folder}/${file}.stl`, trianglesOf(shapes[file], version === "coarse" ? model.coarse ?? COARSE : model.fine ?? FINE));
const built = performance.now();
// a wrong version is caught by the default run, so it has to be caught there
const delivery = readDelivery(target, folder), results = check(target, delivery, option === "--full" && !flaw ? FULL : QUICK);
const wrong = results.filter((r) => !r.ok);

if (flaw) {
  // a star stands for every fact that starts like this
  const due = flaw.caughtBy.flatMap((f) => (f.endsWith("*") ? target.facts.map((t) => t.id).filter((name) => name.startsWith(f.slice(0, -1))) : [f]));
  const failed = wrong.map((r) => r.id), missed = due.filter((f) => !failed.includes(f)), extra = failed.filter((f) => !due.includes(f));
  say(failed.length > 0 && !missed.length && !extra.length, `refused because ${flaw.what}${missed.length ? `, but not by ${missed.join(", ")}` : ""}${extra.length ? `, but also by ${extra.join(", ")}` : ""}`);
} else {
  const count = [...delivery.solids.values()].reduce((sum, s) => sum + s.triangles.length / 9, 0);
  say(wrong.length === 0, `${version === "coarse" ? "coarse mesh" : "reference"} holds ${results.length - wrong.length} of ${results.length} facts, ${count} triangles`);
  for (const r of wrong) console.log(`       ${r.id}\n         wanted   ${r.wanted}\n         measured ${r.measured}`);
}
// the volumes in the targets are worked out from the sizes by hand, so a close match confirms both
if (version === "reference") for (const fact of target.facts) if (fact.kind === "volume" && !fact.estimate) {
  const hand = (fact.range[0] + fact.range[1]) / 2, mesh = Number(results.find((r) => r.id === fact.id)?.measured);
  if (Math.abs(mesh / hand - 1) < 0.005) console.log(`sure ${id}: ${fact.piece} has ${mesh} mm³, and ${hand.toFixed(1)} mm³ worked out from its sizes`);
}
if (process.env.LADDER_TIME) console.log(`     ${id} ${version}: built in ${((built - start) / 1000).toFixed(1)} s, checked in ${((performance.now() - built) / 1000).toFixed(1)} s`);
