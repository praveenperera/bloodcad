// scores what a tool made of the ladder
// node score.ts FOLDER [--full] [--json]
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { joinedText, type Report } from "./check.ts";
import { listIn, meshesIn, type Outcome, type Target } from "./facts.ts";
import { targets } from "./ladder.ts";
import { isMain } from "./main.ts";
import type { Joining } from "./mesh.ts";

/** Every part comes with `closed`, `clean` and `fits the printer` on top of its own facts */
const BASE = 3;
/** The checker looks at one part for at most this long, in ms */
const PATIENCE = 30 * 60 * 1000;

/** What became of one part. `held` counts the facts that hold, and facts that could not be looked at do not */
export type Scored = { part: string; level: number; facts: number } & (
  | { is: "right"; held: number; joined: Record<string, Joining> }
  | { is: "wrong"; held: number; joined: Record<string, Joining>; failed: Outcome[] }
  /** The files are there, but are no meshes, not the ones that were asked for, or so broken that nothing could be measured */
  | { is: "unreadable"; held: 0; why: string }
  | { is: "missing"; held: 0 }
);
/** The checker itself gave up on a part, so there is no score */
type Broken = { part: string; is: "unchecked"; why: string };

/** The part that a file or a folder is named after */
const partOf = (name: string): string | undefined => targets.find((t) => t.id === name.replace(/\.(stl|3mf)$/i, ""))?.id;

/** Where the delivery of a part is: a folder or a file with its name */
export function deliveryOf(folder: string, target: Target): string | { why: string } | undefined {
  // a folder that still holds nothing but its request is no delivery
  const empty = (path: string) => statSync(path).isDirectory() && !listIn(path) && meshesIn(target, path).length === 0;
  const found = readdirSync(folder).filter((name) => partOf(name) === target.id && !empty(join(folder, name)));
  if (found.length > 1) return { why: `there is more than one delivery: ${found.sort().join(", ")}` };
  return found.length ? join(folder, found[0]) : undefined;
}

/** Turns the report of the checker into a score. Facts that it did not get to count as failed */
export function scoreOf(target: Target, report: Report): Scored {
  const about = { part: target.id, level: target.level, facts: target.facts.length + BASE };
  if ("unreadable" in report) return { ...about, is: "unreadable", held: 0, why: report.unreadable };
  const failed = report.facts.filter((f) => !f.ok), held = report.facts.length - failed.length;
  // a surface with holes has one failed fact, and nothing else about it was measured
  if (failed.length === 0 && held === about.facts) return { ...about, is: "right", held, joined: report.joined };
  return { ...about, is: "wrong", held, joined: report.joined, failed };
}

/** The files that decide a score: those that this one imports, directly or not, those that write the requests, and what comes with them */
export function decisive(): string[] {
  const here = new URL(".", import.meta.url), found = new Set<string>(), left = ["score.ts", "check.ts", "request.ts"].map((name) => new URL(name, here).href);
  for (let file = left.pop(); file; file = left.pop()) {
    if (found.has(file)) continue;
    found.add(file);
    // a type changes no score, and the reference models are only known by theirs
    for (const [, path] of readFileSync(new URL(file), "utf8").matchAll(/^import (?!type\b).* from "(\.[^"]+)";$/gm)) left.push(new URL(path, file).href);
  }
  for (const name of readdirSync(new URL("given/", here))) found.add(new URL(`given/${name}`, here).href);
  return [...found].map((file) => file.slice(new URL("../", here).href.length)).sort();
}

/** Changes with the requests, the facts and the way they are measured. Only scores of the same version compare */
export function versionOf(): string {
  const hash = createHash("sha256");
  for (const file of decisive()) hash.update(file).update("\0").update(readFileSync(new URL(`../${file}`, import.meta.url))).update("\0");
  return hash.digest("hex").slice(0, 12);
}

function checked(target: Target, folder: string, full: boolean): Promise<Scored | Broken> {
  const path = deliveryOf(folder, target);
  if (path === undefined) return Promise.resolve({ part: target.id, level: target.level, facts: target.facts.length + BASE, is: "missing", held: 0 });
  if (typeof path !== "string") return Promise.resolve(scoreOf(target, { part: target.id, unreadable: path.why }));
  // a program for each part, so that a mesh that ends the checker takes no other part with it
  return new Promise((done) => execFile(process.execPath, [fileURLToPath(new URL("check.ts", import.meta.url)), target.id, path, "--json", ...(full ? ["--full"] : [])], { maxBuffer: 1 << 28, timeout: PATIENCE }, (error, out, err) => {
    let report: Report | undefined;
    // a mesh that takes this long is not one of these parts, and the others still get their score
    if (error?.killed) report = { part: target.id, unreadable: `the checker was not done after ${PATIENCE / 60_000} minutes` };
    else try { report = JSON.parse(out); } catch { /* the checker ended early, which is said below */ }
    done(report ? scoreOf(target, report) : { part: target.id, is: "unchecked", why: (err || error?.message || "the checker said nothing").trim().split("\n").slice(-3).join(" ") });
  }));
}

const share = (some: number, all: number) => `${((100 * some) / all).toFixed(1)}%`;

async function main(): Promise<number> {
  const flags = process.argv.slice(2).filter((a) => a.startsWith("--")), [folder, more] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
  const strange = flags.find((f) => f !== "--full" && f !== "--json"), json = flags.includes("--json"), full = flags.includes("--full");
  if (!folder || more || strange) {
    console.error(`${strange ? `unknown option ${strange}\n` : ""}usage: node score.ts FOLDER [--full] [--json]`);
    return 2;
  }
  if (!existsSync(folder) || !statSync(folder).isDirectory()) { console.error(`${folder} is not a folder`); return 2; }
  const results: (Scored | Broken)[] = new Array(targets.length), left = targets.map((target, i) => ({ target, i })).reverse();
  await Promise.all(Array.from({ length: Math.min(8, availableParallelism()) }, async () => {
    // the last parts of the ladder take the longest, so they go first
    for (let job = left.shift(); job; job = left.shift()) results[job.i] = await checked(job.target, folder, full);
  }));
  const broken = results.filter((r) => r.is === "unchecked"), scored = results.filter((r) => r.is !== "unchecked");
  if (broken.length) {
    for (const b of broken) console.error(`the checker gave up on ${b.part}: ${b.why}`);
    console.error("so there is no score");
    return 2;
  }
  const count = (is: Scored["is"], among = scored) => among.filter((r) => r.is === is).length;
  const right = count("right"), held = scored.reduce((sum, r) => sum + r.held, 0), facts = scored.reduce((sum, r) => sum + r.facts, 0);
  const levels = [...new Set(scored.map((r) => r.level))].map((level) => { const own = scored.filter((r) => r.level === level); return { level, right: count("right", own), parts: own.length }; });
  const version = versionOf();
  // a name that fits no part is easy to miss, and its part counts as missing
  const strangers = readdirSync(folder).filter((name) => !name.startsWith(".") && !partOf(name)).sort();
  if (json) {
    console.log(JSON.stringify({ version, effort: full ? "full" : "quick", right, parts: scored.length, held, facts, levels, strangers, results: scored }, null, 2));
    return right === scored.length ? 0 : 1;
  }
  for (const r of scored) {
    console.log(`${r.is.padEnd(10)} ${r.part.padEnd(20)} ${r.is === "missing" ? "" : `${r.held} of ${r.facts} facts`}`.trimEnd());
    if (r.is === "unreadable") console.log(`             ${r.why}`);
    if (r.is === "right" || r.is === "wrong") for (const line of joinedText(r.joined)) console.log(`             note: ${line}`);
    if (r.is === "wrong") {
      for (const f of r.failed) console.log(`             ${f.id}\n               wanted   ${f.wanted}\n               measured ${f.measured}`);
      const unseen = r.facts - r.held - r.failed.length;
      if (unseen) console.log(`             ${unseen} more facts could not be measured`);
    }
  }
  console.log();
  for (const name of strangers) console.log(`note: ${name} is not the name of a part`);
  for (const l of levels) console.log(`level ${l.level}: ${l.right} of ${l.parts} parts right`);
  console.log(`score: ${right} of ${scored.length} parts right, ${share(right, scored.length)}. ${count("wrong")} wrong, ${count("unreadable")} unreadable, ${count("missing")} missing`);
  console.log(`facts: ${held} of ${facts} hold, ${share(held, facts)}. A part with one wrong fact is still a wrong part`);
  console.log(`test version ${version}${full ? ", checked with --full" : ""}`);
  return right === scored.length ? 0 : 1;
}

if (isMain(import.meta.url)) process.exitCode = await main();
