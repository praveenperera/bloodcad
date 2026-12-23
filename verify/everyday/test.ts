// shows that the checker accepts good answers, and refuses wrong ones for the right reason
// node test.ts [REQUEST ...] [--slice] [--more FOLDER]
import { execFile } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { check } from "./check.ts";
import { answerKit, writeAnswer, type Answer, type AnswerKit } from "./answers/answer.ts";
import { first } from "./answers/first.ts";
import { second } from "./answers/second.ts";
import { third } from "./answers/third.ts";
import { listsOf, requestsOf } from "./requests/index.ts";
import { readScene } from "./scene.ts";
import { sliceOf } from "./slice.ts";

const args = process.argv.slice(2), at = args.indexOf("--more"), extra = at >= 0 ? args.splice(at, 2)[1] : undefined;
// another folder with requests has its answers in a folder of its own
const requests = await requestsOf(extra), answers = extra ? await listsOf<AnswerKit, Answer>(join(extra, "answers"), "answers", answerKit) : [...first, ...second, ...third];
const slice = args.includes("--slice"), only = args.filter((a) => !a.startsWith("--"));
const lost = requests.filter((r) => !answers.some((a) => a.request === r.id)).map((r) => r.id), strange = only.filter((id) => !answers.some((a) => a.request === id));
if (strange.length || lost.length) { console.error([...strange.map((id) => `no request "${id}" has answers`), ...lost.map((id) => `the request "${id}" has no answers`)].join("\n")); process.exit(2); }
/** Requests that are judged at the same time, each by a program of its own */
const BESIDE = 4;
const wished = answers.map((a) => a.request).filter((id) => only.length === 0 || only.includes(id));
if (wished.length > 1) {
  const left = [...wished];
  let bad = 0;
  await Promise.all(Array.from({ length: BESIDE }, async () => {
    for (let id = left.shift(); id; id = left.shift()) await new Promise<void>((done) => execFile(process.execPath, [import.meta.filename, id!, ...(slice ? ["--slice"] : []), ...(extra ? ["--more", extra] : [])], { maxBuffer: 1 << 26 }, (error, out, err) => {
      process.stdout.write(out.replace(/^(\d+ answers are judged wrongly|every answer is judged rightly)\n/m, "") + err);
      if (error) bad++;
      done();
    }));
  }));
  console.log(bad ? `${bad} of ${wished.length} requests have an answer that is judged wrongly` : `every answer to ${wished.length} requests is judged rightly`);
  process.exit(bad ? 1 : 0);
}
const root = new URL("../../out/everyday/", import.meta.url).pathname;
mkdirSync(root, { recursive: true });
let wrong = 0;
for (const a of answers) {
  if (only.length && !only.includes(a.request)) continue;
  const request = requests.find((r) => r.id === a.request)!;
  for (const version of [undefined, ...Object.keys(a.shapes ?? {}), ...Object.keys(a.flaws)]) {
    const start = performance.now(), name = version ? `${a.request}, ${version}` : a.request, folder = `${root}${version ? `${a.request}-${version}` : a.request}`;
    const flaw = version === undefined ? undefined : a.flaws[version], what = flaw?.what ?? (version && a.shapes![version]);
    writeAnswer(folder, a.make(version));
    // a change is measured against the good answer to the request before it
    const before = request.after ? `${root}before-${request.id}` : undefined;
    if (before) writeAnswer(before, answers.find((b) => b.request === request.after)!.make());
    const scene = readScene(request, folder, before ? () => readScene(requests.find((r) => r.id === request.after)!, before) : undefined);
    const facts = check(scene);
    const sliced = slice && (!flaw || flaw.sliced);
    if (sliced) facts.push(...await sliceOf(scene));
    const failed = facts.filter((f) => !f.ok), wanted = flaw ? [...flaw.caughtBy, ...(sliced ? ["slice: *"] : [])] : [];
    const fits = (id: string, rule: string) => (rule.endsWith("*") ? id.startsWith(rule.slice(0, -1)) : id === rule);
    const extra = failed.filter((f) => !wanted.some((w) => fits(f.id, w))), missed = wanted.filter((w) => !failed.some((f) => fits(f.id, w)));
    const ok = extra.length === 0 && missed.length === 0;
    if (!ok) wrong++;
    console.log(`${ok ? "ok  " : "FAIL"} ${name} (${((performance.now() - start) / 1000).toFixed(1)} s)${what ? `: ${what}` : ""}`);
    for (const f of extra) console.log(`       should hold: ${f.id}\n         wanted   ${f.wanted}\n         measured ${f.measured}`);
    for (const m of missed) console.log(`       should fail: ${m}\n         ${facts.filter((f) => fits(f.id, m)).map((f) => `${f.id}: ${f.measured}`).join("\n         ") || "no such fact"}`);
  }
}
console.log(wrong ? `${wrong} answers are judged wrongly` : "every answer is judged rightly");
process.exitCode = wrong ? 1 : 0;
