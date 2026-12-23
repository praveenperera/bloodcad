// builds versions of one reference model and checks them
// node test-one.ts PART reference|coarse|FLAW ... [--full]
import { mkdirSync, rmSync } from "node:fs";
import { check, FULL, Known, QUICK, readDelivery } from "./facts.ts";
import { modelOf, targetOf } from "./ladder.ts";
import { writeStl } from "./mesh.ts";
import { COARSE, FINE, trianglesOf, type Model } from "./models/kit.ts";

const [id, ...args] = process.argv.slice(2), full = args.includes("--full"), versions = args.filter((a) => a !== "--full");
const target = targetOf(id), loaded = await modelOf(target);
if (!loaded) throw new Error(`${id} has no reference model`);
const model: Model = loaded;
for (const version of versions) if (version !== "reference" && version !== "coarse" && !model.flaws[version]) throw new Error(`${id} has no version "${version}"`);

const cpu = () => { const { user, system } = process.cpuUsage(); return (user + system) / 1e6; };
const known = new Known(), start = cpu();
// test.ts looks for the last line of each version, because a kernel that runs out of memory ends the whole program
for (const version of versions) console.log(`done ${version}: ${run(version) ? "right" : "wrong"}`);
if (process.env.LADDER_TIME) console.log(`time ${id}: ${versions.length} versions, ${start.toFixed(1)} s to load, ${(cpu() - start).toFixed(1)} s to build and check, ${(process.resourceUsage().maxRSS / 1024).toFixed(0)} MB`);

function run(version: string): boolean {
  let right = true;
  const say = (ok: boolean, text: string) => { if (!ok) { right = false; process.exitCode = 1; } console.log(`${ok ? "ok  " : "FAIL"} ${id}: ${text}`); };
  const flaw = version === "reference" || version === "coarse" ? undefined : model.flaws[version];
  const folder = new URL(`../../out/ladder/${id}/${flaw ? "wrong-" : ""}${version.replaceAll(" ", "-")}`, import.meta.url).pathname;
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const shapes = model.build(flaw && version);
  for (const file of target.files) writeStl(`${folder}/${file}.stl`, trianglesOf(shapes[file], version === "coarse" ? model.coarse ?? COARSE : model.fine ?? FINE));
  // a wrong version is caught by the default run, so it has to be caught there
  const delivery = readDelivery(target, folder, known), results = check(target, delivery, full && !flaw ? FULL : QUICK, known);
  const wrong = results.filter((r) => !r.ok);

  if (flaw) {
    // a star stands for every fact that starts like this
    const due = flaw.caughtBy.flatMap((f) => (f.endsWith("*") ? target.facts.map((t) => t.id).filter((name) => name.startsWith(f.slice(0, -1))) : [f]));
    const failed = wrong.map((r) => r.id), missed = due.filter((f) => !failed.includes(f)), extra = failed.filter((f) => !due.includes(f));
    say(failed.length > 0 && !missed.length && !extra.length, `"${version}" is refused because ${flaw.what}${missed.length ? `, but not by ${missed.join(", ")}` : ""}${extra.length ? `, but also by ${extra.join(", ")}` : ""}`);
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
  return right;
}
