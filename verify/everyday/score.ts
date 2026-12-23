// scores the answers that a tool gave to the everyday requests
// node score.ts FOLDER [--no-slice] [--json] [--more FOLDER]
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import type { Request } from "./request.ts";
import { requestsOf } from "./requests/index.ts";
import { meshesIn, type Outcome } from "./scene.ts";

/** Answers that are looked at at the same time. Each one may start a slicer */
const BESIDE = 4;
/** The checker looks at one answer for at most this long, in ms */
const PATIENCE = 20 * 60_000;

type Scored = { request: string; sort: string } & ({ is: "right"; facts: number } | { is: "wrong"; facts: number; failed: Outcome[] } | { is: "unreadable"; why: string } | { is: "missing" });
type Broken = { request: string; is: "unchecked"; why: string };

/** Changes with the requests and the way they are measured. Only scores of the same version compare */
function versionOf(extra?: string): string {
  const hash = createHash("sha256"), here = new URL(".", import.meta.url).pathname;
  const read = (folder: string) => { for (const name of readdirSync(folder).sort()) if (name.endsWith(".ts") && !name.startsWith("test")) hash.update(name).update(readFileSync(join(folder, name))); };
  for (const folder of [here, join(here, "requests"), ...(extra ? [extra] : [])]) read(folder);
  for (const name of ["ladder/mesh.ts", "ladder/gap.ts", "ladder/vec.ts", "threemf.ts", "orca/check.ts", "orca/gcode.ts", "orca/project.ts", "orca/write.ts", "orca/Dockerfile"]) hash.update(name).update(readFileSync(join(here, "..", name)));
  return hash.digest("hex").slice(0, 12);
}

function checked(request: Request, folder: string, options: string[]): Promise<Scored | Broken> {
  const about = { request: request.id, sort: request.sort }, own = join(folder, request.id);
  // a folder with a places.txt and no mesh is an answer too, but not a readable one
  if (!existsSync(own) || (meshesIn(own).length === 0 && !existsSync(join(own, "places.txt")))) return Promise.resolve({ ...about, is: "missing" });
  // a program for each answer, so that a mesh that ends the checker takes no other one with it
  return new Promise((done) => execFile(process.execPath, [new URL("check.ts", import.meta.url).pathname, request.id, own, "--json", ...options], { maxBuffer: 1 << 28, timeout: PATIENCE }, (error, out, err) => {
    let report: { facts: Outcome[] } | { unreadable: string } | undefined;
    try { report = JSON.parse(out); } catch { /* the checker ended early, which is said below */ }
    if (!report) { done({ request: request.id, is: "unchecked", why: (err || error?.message || "the checker said nothing").trim().split("\n").slice(-3).join(" ") }); return; }
    if ("unreadable" in report) { done({ ...about, is: "unreadable", why: report.unreadable }); return; }
    const failed = report.facts.filter((f) => !f.ok), facts = report.facts.length;
    done(failed.length ? { ...about, is: "wrong", facts, failed } : { ...about, is: "right", facts });
  }));
}

async function main(): Promise<number> {
  const args = process.argv.slice(2), at = args.indexOf("--more"), extra = at >= 0 ? args.splice(at, 2)[1] : undefined;
  const flags = args.filter((a) => a.startsWith("--")), [folder, rest] = args.filter((a) => !a.startsWith("--")), strange = flags.find((f) => f !== "--json" && f !== "--no-slice");
  if (!folder || rest || strange || (at >= 0 && !extra)) {
    console.error(`${strange ? `unknown option ${strange}\n` : ""}usage: node score.ts FOLDER [--no-slice] [--json] [--more FOLDER]`);
    return 2;
  }
  if (!existsSync(folder) || !statSync(folder).isDirectory()) { console.error(`${folder} is not a folder`); return 2; }
  const requests = await requestsOf(extra), sliced = !flags.includes("--no-slice"), options = [...(sliced ? [] : ["--no-slice"]), ...(extra ? ["--more", extra] : [])];
  const results: (Scored | Broken)[] = new Array(requests.length), left = requests.map((request, i) => ({ request, i }));
  await Promise.all(Array.from({ length: BESIDE }, async () => { for (let job = left.shift(); job; job = left.shift()) results[job.i] = await checked(job.request, folder, options); }));
  const broken = results.filter((r) => r.is === "unchecked"), scored = results.filter((r) => r.is !== "unchecked");
  if (broken.length) {
    for (const b of broken) console.error(`the checker gave up on ${b.request}: ${b.why}`);
    console.error("so there is no score");
    return 2;
  }
  const right = scored.filter((r) => r.is === "right").length, version = versionOf(extra);
  if (flags.includes("--json")) { console.log(JSON.stringify({ version, sliced, right, requests: scored.length, results: scored }, null, 2)); return right === scored.length ? 0 : 1; }
  for (const r of scored) {
    console.log(`${r.is.padEnd(10)} ${r.request}`);
    if (r.is === "unreadable") console.log(`             ${r.why}`);
    if (r.is === "wrong") for (const f of r.failed) console.log(`             ${f.id}\n               wanted   ${f.wanted}\n               measured ${f.measured}`);
  }
  for (const name of readdirSync(folder).filter((n) => !n.startsWith(".") && !requests.some((r) => r.id === n))) console.log(`note: ${name} is not the name of a request`);
  const count = (is: Scored["is"]) => scored.filter((r) => r.is === is).length;
  console.log(`\nscore: ${right} of ${scored.length} answers right. ${count("wrong")} wrong, ${count("unreadable")} unreadable, ${count("missing")} missing`);
  console.log(`test version ${version}${sliced ? "" : ", without slicing"}`);
  return right === scored.length ? 0 : 1;
}

process.exitCode = await main();
