// writes docs/ladder.md from the targets, or with --check compares it
import { readFileSync, writeFileSync } from "node:fs";
import { wanted, type Target } from "./facts.ts";
import { targets } from "./ladder.ts";

const levels = {
  1: "Plates, brackets and boxes with holes",
  2: "Fits, roundings, text and patterns",
  3: "Threads, snap fits, ribs, hinges, swept bars and gears",
  4: "Joints printed in place, changing outlines, blends, lattices and split parts",
  5: "Machines",
} as const;

const cell = (text: string) => text.replaceAll("|", "\\|");
const files = (target: Target) => (target.files.length === 1 ? "One STL file" : `A folder with ${target.files.map((f) => `\`${f}.stl\``).join(", ")}`);
const direction = (up: readonly number[]) => ["x", "y", "z"].flatMap((axis, k) => (up[k] ? [`${up[k] < 0 ? "-" : "+"}${axis}`] : [])).join("");

function describe(target: Target): string {
  const up = Object.entries(target.up ?? {}).map(([file, way]) => `${target.files.length === 1 ? "the part" : file} prints with ${direction(way)} up`);
  return `### ${target.title}

\`${target.id}\`

${target.ask}

${target.sizes.map((s) => `- ${s}`).join("\n")}

**Placement.** ${target.placement}

**What it does.** ${target.does}

**Deliver.** ${files(target)}${up.length ? `. ${up.join(", ").replace(/^./, (c) => c.toUpperCase())}` : ""}.
${(target.align ?? []).map((a) => `\n${a.why}\n`).join("")}
<details><summary>${target.facts.length} facts</summary>

| Fact | Wanted | Why these numbers |
| --- | --- | --- |
${target.facts.map((f) => `| ${cell(f.id)} | ${cell(wanted(f))} | ${cell(f.why)} |`).join("\n")}

</details>
`;
}

const intro = `# The ladder

${targets.length} parts that decide whether BloodCAD can make complex things. They were chosen
before the features they need, so they show what is missing as well as what works.
Each part has a request in plain words, its sizes, and facts that a finished
part must meet. All sizes are in millimeters.

Nothing here says how to model a part. The facts only look at the finished mesh,
so any way of building it is fine. \`models/ladder/\` makes some of the parts of levels 3 to 5 with
BloodCAD, and \`scripts/test-models.sh\` checks them.

This file is written by \`verify/ladder/document.ts\` from
\`verify/ladder/targets/\`. Change it there.

## Checking a part

\`\`\`sh
npm --prefix verify ci
cd verify/ladder
export PATH="$PWD/../node_modules/.bin:$PATH"   # Node.js 24
node check.ts wall-plate my-plate.stl
node check.ts lidded-box my-box/
\`\`\`

A part made of several pieces is a folder with the named STL files, all in the
position given under Placement. A folder with a \`parts.json\` file, as described
in the format \`printable-parts\` version 1, works too. Each mesh then lies the way it
prints, and its \`assembly_transform\` takes it to the position under Placement.

Curves have to be cut into flat pieces that stay within 0.05 mm of the true
surface. The checker prints each fact with what it measured, and ends with an
error if one fails. \`--json\` prints the same for programs. \`--full\` cuts each movement
five times finer and looks for thin places at thirteen times as many points.

Every part has to pass three more facts:

- **closed**: every edge joins exactly two triangles that face the same way
- **clean**: no surfaces overlap or are inside out. Stretches up to 0.02 mm are
  allowed for rounding
- **fits the printer**: at most 256 mm in each direction, the size of the bed

## Checking the ladder

\`node test.ts\` builds a reference model of each part with brepjs 20.32.3 and checks that
it meets every fact. It also builds wrong versions, such as one with a missing
hole, and checks that exactly the facts that should notice do so. The volumes in
the facts are worked out from the sizes by hand and agree with the reference
meshes. \`node test.ts --full\` takes longer and looks closer. The reference meshes
are left in \`out/ladder/\` to compare with.

\`node audit.ts PART\` looks for sizes that no fact notices. It moves each surface of the
reference mesh by 0.6 mm and prints the moves that pass. What is left is open in
the request, such as the shapes of the letters on the tag, the ends of the threads
and the rounding at the roots of the gears.
`;

const text = [intro, ...([1, 2, 3, 4, 5] as const).flatMap((level) => {
  const own = targets.filter((t) => t.level === level);
  return own.length ? [`## Level ${level}. ${levels[level]}\n`, ...own.map(describe)] : [];
})].join("\n");
const path = new URL("../../docs/ladder.md", import.meta.url);
if (process.argv.includes("--check")) {
  if (readFileSync(path, "utf8") !== text) { console.error("docs/ladder.md is out of date, run node document.ts"); process.exitCode = 1; }
} else writeFileSync(path, text);
