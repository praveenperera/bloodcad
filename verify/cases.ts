// compares the cases that BloodCAD built with brepjs: node cases.ts FOLDER
import { compareAll, loadCases } from "./harness.ts";

const folder = process.argv[2];
if (!folder) throw new Error("usage: node cases.ts FOLDER");
const verdicts = await compareAll(folder, await loadCases());
for (const { name, problems } of verdicts) {
  console.log(`${problems.length ? "FAIL" : "ok  "} ${name}`);
  for (const problem of problems) console.log(`       ${problem}`);
}
const failed = verdicts.filter((v) => v.problems.length > 0).length;
console.log(`${verdicts.length - failed} of ${verdicts.length} cases agree`);
process.exitCode = failed > 0 || verdicts.length === 0 ? 1 : 0;
