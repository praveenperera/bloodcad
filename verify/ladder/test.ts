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

const jobs: { id: string; version: string; level: number }[] = [];
const flaws = new Map<number, number>(), sure = new Map<number, Set<string>>();
for (const target of chosen) {
  const model = await modelOf(target);
  if (!model) { fail(`${target.id}: has no reference model`); continue; }
  const wrong = Object.keys(model.flaws);
  flaws.set(target.level, (flaws.get(target.level) ?? 0) + wrong.length);
  for (const version of ["reference", "coarse", ...wrong]) jobs.push({ id: target.id, version, level: target.level });
}
const total = jobs.length;
if (!names.length) for (const file of ["test-checker.ts", "document.ts", "given.ts"]) {
  try { process.stdout.write(execFileSync(process.execPath, [new URL(file, import.meta.url).pathname, "--check"])); } catch (error: any) { process.stdout.write(error.stdout ?? ""); fail(`${file} found errors`); }
}
// the last parts of the ladder take the longest, so they go first
jobs.reverse();
const script = new URL("test-one.ts", import.meta.url).pathname;
// each version gets a process of its own, so a kernel that runs out of memory takes nothing else with it
await Promise.all(Array.from({ length: Math.max(1, Math.min(12, availableParallelism() >> 1)) }, async () => {
  for (let job = jobs.shift(); job; job = jobs.shift()) {
    const { id, version, level } = job;
    await new Promise<void>((done) => execFile(process.execPath, [script, id, version, ...(full ? ["--full"] : [])], { maxBuffer: 1 << 26 }, (error, out, err) => {
      if (error) failed++;
      if (/^sure/m.test(out)) sure.set(level, (sure.get(level) ?? new Set()).add(id));
      process.stdout.write(out + (error && !/^FAIL/m.test(out) ? `FAIL ${id}, ${version}: ${err || error.message}\n` : ""));
      done();
    }));
  }
}));

if (names.length === 0) for (const level of new Set(targets.map((t) => t.level))) {
  const parts = targets.filter((t) => t.level === level).length, volumes = sure.get(level)?.size ?? 0, wrong = flaws.get(level) ?? 0;
  const text = `level ${level}: ${parts} parts, ${wrong} wrong versions, volumes of ${volumes} parts confirmed within 0.5% by hand`;
  if (parts < 6 || wrong < 2 || volumes < 3) fail(text); else console.log(`ok   ${text}`);
}
console.log(`${failed ? `${failed} checks failed` : `all ${total} versions of ${chosen.length} parts come out as they should`}, in ${((performance.now() - start) / 1000).toFixed(0)} s`);
process.exitCode = failed ? 1 : 0;
