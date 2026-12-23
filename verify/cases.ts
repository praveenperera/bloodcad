// compares the cases that BloodCAD built with brepjs: node cases.ts FOLDER [--only AREA | --without AREA]
import { isArea } from "./areas.ts";
import { compareAll, loadCases } from "./harness.ts";

const [folder, part, area, ...rest] = process.argv.slice(2);
const parted = part === "--only" || part === "--without";
if (!folder || rest.length > 0 || (part !== undefined && !(parted && area !== undefined && isArea(area)))) {
  throw new Error("usage: node cases.ts FOLDER [--only AREA | --without AREA]");
}
const verdicts = await compareAll(folder, await loadCases(), (name) => !parted || (name === area) === (part === "--only"));
for (const { name, problems } of verdicts) {
  console.log(`${problems.length ? "FAIL" : "ok  "} ${name}`);
  for (const problem of problems) console.log(`       ${problem}`);
}
const failed = verdicts.filter((v) => v.problems.length > 0).length;
console.log(`${verdicts.length - failed} of ${verdicts.length} cases agree`);
process.exitCode = failed > 0 || verdicts.length === 0 ? 1 : 0;
