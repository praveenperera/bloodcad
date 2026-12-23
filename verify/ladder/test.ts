// checks the ladder itself: every reference model passes and every wrong version fails
// node test.ts [--full] [PART ...]
import { execFile } from "node:child_process";
import { availableParallelism } from "node:os";
import { targets } from "./ladder.ts";

const args = process.argv.slice(2), full = args.includes("--full"), names = args.filter((a) => !a.startsWith("--"));
const queue = targets.filter((t) => names.length === 0 || names.includes(t.id));
if (queue.length === 0) throw new Error("no such part");
const script = new URL("test-one.ts", import.meta.url).pathname;
let failed = 0;
const sure = new Map<number, number>();
const start = performance.now(), count = queue.length;
// each part gets a process of its own, so a kernel that runs out of memory takes only one part with it
await Promise.all(Array.from({ length: Math.min(12, availableParallelism()) }, async () => {
  for (let target = queue.shift(); target; target = queue.shift()) {
    const { id } = target;
    await new Promise<void>((done) => execFile(process.execPath, [script, id, ...(full ? ["--full"] : [])], { maxBuffer: 1 << 26 }, (error, out, err) => {
      if (error) failed++;
      if (/^sure/m.test(out)) sure.set(target!.level, (sure.get(target!.level) ?? 0) + 1);
      process.stdout.write(out + (error && !/^FAIL/m.test(out) ? `FAIL ${id}: ${err || error.message}\n` : ""));
      done();
    }));
  }
}));
console.log(`${count - failed} of ${count} parts of the ladder are right, in ${((performance.now() - start) / 1000).toFixed(0)} s`);
if (names.length === 0) for (const level of new Set(targets.map((t) => t.level))) {
  const count = sure.get(level) ?? 0;
  if (count < 3) failed++;
  console.log(`${count < 3 ? "FAIL" : "ok  "} level ${level}: ${count} parts have a volume confirmed within 0.5% by hand`);
}
process.exitCode = failed ? 1 : 0;
