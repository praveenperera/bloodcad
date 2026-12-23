// what a tool or a person is told about a part: everything but the facts
import type { Target } from "./facts.ts";

const files = (target: Target) => (target.files.length === 1 ? "One STL or 3MF file" : `A folder with ${target.files.map((f) => `\`${f}.stl\``).join(", ")}, or one 3MF file with objects of these names`);
export const deliver = (target: Target) => `${files(target)}, placed as above. The sizes are those of the finished model, so nothing is added for the printer, and curves stay within 0.05 mm.`;

/** How each piece has to lie, and whether it needs supports, as the facts will judge it */
export function printing(target: Target): string {
  const ways = target.files.flatMap((file) => {
    const up = target.up?.[file], hangs = target.facts.some((f) => f.kind === "overhang" && f.file === file), lies = target.facts.some((f) => f.kind === "bed" && f.file === file);
    const props = target.supports?.[file];
    if (!up && !hangs && !lies && !props) return [];
    return [{ file, way: `${up ? `with ${direction(up)} up` : "as placed"}${props ? `, with supports ${props}` : hangs ? ", without supports" : ""}` }];
  });
  if (ways.length === 0) return "";
  if (target.files.length === 1) return `The part prints ${ways[0].way}.`;
  // pieces that print the same way share a sentence
  return [...new Set(ways.map((w) => w.way))].map((way) => {
    const names = ways.filter((w) => w.way === way).map((w) => `\`${w.file}\``);
    return `${names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)} print` : `${names[0]} prints`} ${way}.`;
  }).join(" ");
}

/** An axis by its name, and any other way by its three parts */
const direction = (up: readonly number[]) => up.filter((x) => Math.abs(x) > 1e-9).length > 1 ? `(${up.map((x) => Number(x.toFixed(4))).join(", ")})` : ["x", "y", "z"].flatMap((axis, k) => (up[k] ? [`${up[k] < 0 ? "-" : "+"}${axis}`] : [])).join("");

/** What holds for every part. Each line is a check that a delivery can fail */
export const RULES = [
  "All sizes are in millimeters, and z points up. The mesh lies where Placement says, not where it fits on a print bed.",
  "Curves are cut into flat pieces that stay within 0.05 mm of the true surface.",
  "Each mesh is closed: every edge joins exactly two triangles, which face the same way.",
  "No surfaces overlap or are inside out. Bodies that belong together are joined into one, and no hollow is sealed inside.",
  "Each piece is at most 256 mm long in x, y and z the way it prints.",
  "A piece that prints without supports hangs nowhere more than 50° from upright, except for short bridges and arches, ledges up to 1 mm wide, and what is just above the bed. No layer starts in the air, not even at a small edge or point, unless the request names the place.",
];

/** The whole request as plain text, which needs nothing else to be understood */
export const requestOf = (target: Target): string => `${target.title}

${target.ask}

Sizes:
${target.sizes.map((s) => `- ${s}`).join("\n")}
${target.given ? `\nComes with: ${target.given.map((g) => `${g.file}, ${g.what}`).join("; ")}\n` : ""}
Placement: ${target.placement}

What it does: ${target.does}
${printing(target) ? `\nPrinting: ${printing(target)}\n` : ""}${(target.align ?? []).map((a) => `\n${a.why}\n`).join("")}
Deliver: ${deliver(target)}

Rules for every part:
${RULES.map((r) => `- ${r}`).join("\n")}
`.replaceAll("`", "");
