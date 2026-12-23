// checks `check facts` on the files that test.ts wrote: the lines of a request hold for the right models, and
// for every wrong version of them at least one line does not
// node lines.ts [PART ...]
import { execFile } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { basename } from "node:path";
import { fileURLToPath } from "node:url";
import { modelOf, targetOf } from "./ladder.ts";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const program = here("../../build/check"), folder = here("lines/");
const names = process.argv.length > 2 ? process.argv.slice(2) : readdirSync(folder).map((file) => basename(file, ".txt"));
const start = performance.now();
const jobs: { id: string; version: string; right: boolean }[] = [];
for (const id of names) {
  const model = await modelOf(targetOf(id));
  if (!model) throw new Error(`${id} has no reference model`);
  for (const version of ["reference", "coarse", ...Object.keys(model.flaws)]) jobs.push({ id, version, right: !(version in model.flaws) });
}
const total = jobs.length;
let failed = 0, lines = 0;
for (const id of names) lines += readFileSync(`${folder}${id}.txt`, "utf8").split("\n").filter((line) => line.trim() && !line.trim().startsWith("#")).length;
// each run uses several cores by itself
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let job = jobs.shift(); job; job = jobs.shift()) {
    const { id, version, right } = job;
    const files = here(`../../out/ladder/${id}/${right ? version : `wrong-${version.replaceAll(" ", "-")}`}`);
    const { status, out } = await new Promise<{ status: unknown; out: string }>((done) => {
      if (!existsSync(files)) return done({ status: "missing", out: `there is no ${files}. test.ts writes it` });
      execFile(program, ["facts", files, `${folder}${id}.txt`], { maxBuffer: 1 << 26 }, (error, out, err) => done({ status: error ? error.code : 0, out: out + err }));
    });
    const wrong = out.match(/^FAIL.*\n.*/gm) ?? [];
    if (status === (right ? 0 : 1) && right === !wrong.length) continue;
    failed++;
    console.log(`FAIL ${id}, ${version}: ${status === 0 ? "all lines hold for a wrong version" : wrong.length ? wrong.join("\n  ") : out.trim()}`);
  }
}));
console.log(`${failed ? `${failed} of ${total} versions come out wrong` : `ok   ${lines} lines about ${names.length} parts hold for the right models, and each of the ${total - 2 * names.length} wrong versions fails`}, in ${((performance.now() - start) / 1000).toFixed(0)} s`);
process.exitCode = failed ? 1 : 0;
