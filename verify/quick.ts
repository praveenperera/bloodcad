// compares the calls and types in docs/quick.md with what `blood show` says about them, and keeps the page short
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const PAGE = "docs/quick.md";
/** Agents read all of this page for every part, so what goes in has to push something else out */
const MOST_BYTES = 12_000;

/** Everything that the page leaves out on purpose, or writes in a shorter way */
function short(text: string): string {
  return text
    .replace(/,? ?\btolerance: Tolerance = Tolerance\.standard\(\)/g, "")
    // an empty list of options is `.{}` wherever it stands
    .replace(/: (\w+) = \1 \{\}/g, ": $1 = .{}")
    .replace(/(\w): f64\b/g, "$1")
    .replace(/\bmove |\bmut /g, "")
    .trim();
}

/** `cad.box(x, y, z)` of a function, or `solid.moved(m: Affine)` of a method, with its errors apart */
export function callOf(name: string, declared: string): { call: string; fails: string } {
  const open = declared.indexOf("(");
  let close = open;
  for (let depth = 0; close < declared.length; close++) {
    if (declared[close] === "(") depth++;
    if (declared[close] === ")" && --depth === 0) break;
  }
  const own = /^pub fn ([\w.]+)$/.exec(declared.slice(0, open))?.[1];
  const after = /^(?: -> (.+?))?(?: needs \{[^}]*\})?(?: fails \{ (.*) \})?$/.exec(declared.slice(close + 1));
  if (own === undefined || after === null) throw new Error(`cannot read the signature of ${name}: ${declared}`);
  const inside = declared.slice(open + 1, close);
  const [, gives = "()", errors = "nothing"] = after;
  const [space = ""] = name.split(".");
  const [type = "", method] = own.split(".");
  let written = short(inside);
  let start = `${space}.${own}`;
  // the value before the dot is the first parameter
  const first = /^(?:move |mut )?\w+: (\w+)(?:, |$)/.exec(inside);
  if (method !== undefined && first?.[1] === type) {
    start = `${type.charAt(0).toLowerCase()}${type.slice(1)}.${method}`;
    written = short(inside.slice(first[0].length));
  }
  const errorNames = errors.split(", ").map(error => (error === "nothing" ? error : `${space}.${error}`)).join(", ");
  return { call: `${start}(${written})${gives === "Solid" ? "" : ` -> ${gives}`}`, fails: errorNames };
}

/** `RingOptions { at: V3 = ORIGIN }` from the source of a type */
export function typeOf(name: string, source: string): string {
  const lines = source.split("\n").map(line => line.replace(/^\s*\d+ \|\s*/, "").trim()).filter(line => line !== "" && !line.startsWith("//") && !line.startsWith("namespace "));
  const [head = "", ...rest] = lines.join("\n").split(/\{ ?\n?/);
  if (!new RegExp(`pub (struct|enum) ${name}\\b`).test(head)) throw new Error(`cannot read the type ${name}`);
  const body = rest.join("{ ").replace(/\}\s*$/, "").replace(/\bpub /g, "").replace(/\n/g, ", ").replace(/,(\s*,)+/g, ",").replace(/(, |\s)+$/, "");
  return `${name} { ${short(body).replace(/, $/, "")} }`;
}

/** Whether a line of the page says the same as the source, up to a `..` that leaves out the rest */
export function says(line: string, truth: string): boolean {
  const [start = "", end] = line.split(/,? ?\.\.(?=[ )])/);
  return end === undefined ? line === truth : truth.startsWith(start) && truth.length > line.length && truth.endsWith(end.replace(/^\)/, ")"));
}

/** The name that `blood show` knows a line by. Values start with a small letter, and their types with a large one */
export function nameOf(line: string): string {
  const [name = ""] = line.split(/[( ]/);
  if (/^(cad|kit)\./.test(name)) return name;
  const space = /^(printer|design|d|Fit)\b/.test(name) ? "kit" : "cad";
  return `${space}.${name.charAt(0).toUpperCase()}${name.slice(1)}`;
}

function show(...args: string[]): string {
  return execFileSync("blood", ["show", ...args], { encoding: "utf8" });
}

if (import.meta.main) {
  const page = readFileSync(PAGE, "utf8");
  const problems: string[] = [];
  if (Buffer.byteLength(page) > MOST_BYTES) problems.push(`${PAGE} has ${Buffer.byteLength(page)} bytes, more than ${MOST_BYTES}. Leave something out`);
  const block = /^```calls\n(.*?)^```$/ms.exec(page)?.[1];
  if (block === undefined) throw new Error(`${PAGE} has no block of calls`);
  const lines = block.split("\n").map(line => line.replace(/\s+\/\/.*/, "").trim()).filter(line => line !== "");
  const isType = (line: string) => /^[A-Z]\w* \{/.test(line);
  const calls = lines.filter(line => !isType(line) && !line.startsWith("fails "));
  const declared = show("--sig", ...calls.map(nameOf)).split("\n").filter(line => line.startsWith("pub fn "));
  if (declared.length !== calls.length || calls.length < 40) throw new Error(`blood shows ${declared.length} of the ${calls.length} calls in ${PAGE}`);
  let group = "";
  let at = 0;
  for (const line of lines) {
    if (line.startsWith("fails ")) group = line.slice("fails ".length).replace(", so without `?`", "");
    else if (isType(line)) {
      const [name = ""] = line.split(" ");
      const truth = typeOf(name, show(nameOf(line)));
      if (!says(line, truth)) problems.push(`the page:   ${line}\nthe source: ${truth}`);
    } else {
      const { call, fails } = callOf(nameOf(line), declared[at++] ?? "");
      if (!says(line, call)) problems.push(`the page:   ${line}\nthe source: ${call}`);
      if (fails !== group) problems.push(`${line}\nstands under \`fails ${group}\`, but fails ${fails}`);
    }
  }
  if (problems.length > 0) {
    console.error(problems.join("\n\n"));
    process.exit(1);
  }
  console.log(`ok: ${PAGE} has ${Buffer.byteLength(page)} bytes, and its ${calls.length} calls are those of the source`);
}
