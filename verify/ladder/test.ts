// checks the ladder itself: every reference model passes and every wrong version fails
// node test.ts [--full] [PART ...]
import { execFile, execFileSync } from "node:child_process";
import { availableParallelism } from "node:os";
import { modelOf, targetOf, targets } from "./ladder.ts";

const args = process.argv.slice(2), full = args.includes("--full"), names = args.filter((a) => a !== "--full");
const chosen = names.length ? names.map(targetOf) : targets;
const start = performance.now();
let failed = 0;
const fail = (text: string) => { failed++; console.log(`FAIL ${text}`); };

const jobs: { id: string; level: number; versions: string[] }[] = [];
const flaws = new Map<number, number>(), sure = new Map<number, Set<string>>();
for (const target of chosen) {
  const model = await modelOf(target);
  if (!model) { fail(`${target.id}: has no reference model`); continue; }
  const wrong = Object.keys(model.flaws);
  flaws.set(target.level, (flaws.get(target.level) ?? 0) + wrong.length);
  jobs.push({ id: target.id, level: target.level, versions: ["reference", "coarse", ...wrong] });
}
const total = jobs.reduce((sum, { versions }) => sum + versions.length, 0);
if (!names.length) for (const file of ["test-checker.ts", "document.ts", "given.ts"]) {
  try { process.stdout.write(execFileSync(process.execPath, [new URL(file, import.meta.url).pathname, "--check"])); } catch (error: any) { process.stdout.write(error.stdout ?? ""); fail(`${file} found errors`); }
}
// the last parts of the ladder take the longest, so they go first
jobs.reverse();
const script = new URL("test-one.ts", import.meta.url).pathname;
/** Runs one program for some versions of a part, and tells which of them it did not get to */
const run = (id: string, level: number, versions: string[]) => new Promise<string[]>((done) => execFile(process.execPath, [script, id, ...versions, ...(full ? ["--full"] : [])], { maxBuffer: 1 << 26 }, (error, out, err) => {
  if (/^sure/m.test(out)) sure.set(level, (sure.get(level) ?? new Set()).add(id));
  const ends = [...out.matchAll(/^done (.+): (right|wrong)\n/gm)], left = versions.filter((v) => !ends.some(([, version]) => version === v));
  const wrong = ends.filter(([, , how]) => how === "wrong").length;
  failed += wrong;
  process.stdout.write(out.replace(/^done .*\n/gm, ""));
  // a version that fails even in a program of its own has no other chance
  if (left.length && versions.length === 1) { fail(`${id}, ${versions[0]}: ${err || error?.message}`); left.pop(); }
  // it ends with 1 after a wrong version, and with 0 otherwise
  const end = error ? error.code ?? error.signal : 0;
  if (ends.length === versions.length && end !== (wrong ? 1 : 0)) fail(`${id}, ${versions.join(", ")}: the program ended with ${end} after its checks: ${err || error?.message}`);
  done(left);
}));
// the versions of a part share a program, as they share most of their shapes, and starting the kernel takes longer than
// most versions do. If the kernel ends one early, the version that it stopped at gets a program of its own
await Promise.all(Array.from({ length: Math.min(12, availableParallelism()) }, async () => {
  for (let job = jobs.shift(); job; job = jobs.shift()) {
    const { id, level } = job;
    for (let versions = job.versions; versions.length; ) {
      const [stopped, ...rest] = await run(id, level, versions);
      if (stopped) await run(id, level, [stopped]);
      versions = rest;
    }
  }
}));

if (names.length === 0) for (const level of new Set(targets.map((t) => t.level))) {
  const parts = targets.filter((t) => t.level === level).length, volumes = sure.get(level)?.size ?? 0, wrong = flaws.get(level) ?? 0;
  const text = `level ${level}: ${parts} parts, ${wrong} wrong versions, volumes of ${volumes} parts confirmed within 0.5% by hand`;
  if (parts < 6 || wrong < 2 || volumes < 3) fail(text); else console.log(`ok   ${text}`);
}
console.log(`${failed ? `${failed} checks failed` : `all ${total} versions of ${chosen.length} parts come out as they should`}, in ${((performance.now() - start) / 1000).toFixed(0)} s`);
process.exitCode = failed ? 1 : 0;
