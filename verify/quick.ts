// compares the calls and types in docs/quick.md with what `blood show` says about them, and keeps the page short
import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { promisify } from "node:util";

const PAGE = "docs/quick.md";
/** Builds the code that stands between the lines of the page */
const SNIPPETS = "verify/docs/quick_tests.blood";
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

/** `cad.box`, its parameters, and what stands after them. The fields of a type count as its parameters */
function pieces(text: string): { name: string; parts: string[]; rest: string } {
  const open = text.search(/[({]/);
  const parts = [""];
  let at = open + 1;
  for (let depth = 1; at < text.length; at++) {
    const letter = text[at]!;
    if ("({[".includes(letter)) depth++;
    if (")}]".includes(letter) && --depth === 0) break;
    if (letter === "," && depth === 1) parts.push("");
    else parts[parts.length - 1] += letter;
  }
  return { name: text.slice(0, open + 1), parts: parts.map(part => part.trim()), rest: text.slice(at) };
}

/** Whether a line of the page says the same as the source. A `..` at its end leaves out variants, and only such parameters
 * and fields as have a default */
export function says(line: string, truth: string): boolean {
  const page = pieces(line);
  if (page.parts.at(-1) !== "..") return line === truth;
  const source = pieces(truth);
  const shown = page.parts.slice(0, -1);
  const hidden = source.parts.slice(shown.length);
  return page.name === source.name && page.rest === source.rest && shown.every((part, i) => part === source.parts[i])
    && hidden.length > 0 && hidden.every(part => /^[A-Z]/.test(part) || part.includes(" = "));
}

/** The names that the page mentions outside of its signatures, as `blood show` knows them */
export function mentioned(page: string): { definitions: string[]; options: string[]; fits: string[] } {
  const every = (text: string, pattern: RegExp) => [...text.matchAll(pattern)].map(([, name = ""]) => name);
  const also = [...page.matchAll(/^cad\.(\w+)\..*\/\/ also (.*)$/gm)].flatMap(([, type, names = ""]) => every(names, /`(\w+)`/g).map(name => `cad.${type}.${name}`));
  const options = /^`design\.part\(.*?(?:\n\n|(?![^]))/ms.exec(page)?.[0] ?? "";
  return {
    definitions: [...also, ...every(options, /`d\.(\w+)`/g).map(name => `kit.Dimensions.${name}`), ...every(page, /`a\.(\w+)\(/g).map(name => `cad.V3.${name}`)],
    options: every(options, /`(\w+): /g),
    fits: every(/^printer\.gap.*$/m.exec(page)?.[0] ?? "", /`\.(\w+)`/g),
  };
}

/** The name that `blood show` knows a line by. Values start with a small letter, and their types with a large one */
export function nameOf(line: string): string {
  const [name = ""] = line.split(/[( ]/);
  if (/^(cad|kit)\./.test(name)) return name;
  const space = /^(printer|design|d|Fit)\b/.test(name) ? "kit" : "cad";
  return `${space}.${name.charAt(0).toUpperCase()}${name.slice(1)}`;
}

/** The code between the lines of the traps and of the text before them, but for names, and for what is wrong on purpose */
export function inlineCode(page: string): string[] {
  const text = /^`namespace`.*?(?=^## Calls$)/ms.exec(page)?.[0] ?? "";
  const wrong = ["for x in [-1.0, 1.0]"];
  // the backticks of a fenced block would pair up with those of the text around it
  return [...text.replace(/^```.*?^```$/gms, "").matchAll(/`([^`]+)`/g)].map(([, code = ""]) => code.replace(/, \.\.\.\)$/, "")).filter(code => /[([]|let \S+ |let \(/.test(code) && !wrong.includes(code));
}

async function show(...args: string[]): Promise<string> {
  return (await promisify(execFile)("blood", ["show", ...args])).stdout;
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
  const { definitions, options, fits } = mentioned(page);
  if (definitions.length < 9 || options.length < 2 || fits.length < 4) throw new Error(`${PAGE} no longer mentions its names the way this check reads them`);
  // each of these ends with an error for a name that does not exist
  const [signatures, sources] = await Promise.all([
    show("--sig", ...calls.map(nameOf), ...definitions),
    show(...lines.filter(isType).map(nameOf), "kit.PartOptions", "kit.Fit"),
  ]);
  const declared = signatures.split("\n").filter(line => line.startsWith("pub fn "));
  if (declared.length !== calls.length + definitions.length || calls.length < 40) throw new Error(`blood shows ${declared.length} of the ${calls.length + definitions.length} calls in ${PAGE}`);
  // the source of each type starts with a comment that names it
  const types = new Map(sources.split(/^\/\/ (?=(?:cad|kit)\.\w+  )/m).slice(1).map(source => [source.split(" ")[0]!, source.slice(source.indexOf("\n"))]));
  const typeNamed = (name: string) => typeOf(name.split(".")[1]!, types.get(name) ?? "");
  let group = "";
  let at = 0;
  for (const line of lines) {
    if (line.startsWith("fails ")) group = line.slice("fails ".length).replace(", so without `?`", "");
    else if (isType(line)) {
      const truth = typeNamed(nameOf(line));
      if (!says(line, truth)) problems.push(`the page:   ${line}\nthe source: ${truth}`);
    } else {
      const { call, fails } = callOf(nameOf(line), declared[at++] ?? "");
      if (!says(line, call)) problems.push(`the page:   ${line}\nthe source: ${call}`);
      if (fails !== group) problems.push(`${line}\nstands under \`fails ${group}\`, but fails ${fails}`);
    }
  }
  const built = readFileSync(SNIPPETS, "utf8");
  const pieced = inlineCode(page);
  if (pieced.length < 15) throw new Error(`${PAGE} no longer has its code where this check looks for it`);
  for (const code of pieced.filter(code => !built.includes(code))) problems.push(`${SNIPPETS} does not build \`${code}\``);
  const [taken, known] = ["kit.PartOptions", "kit.Fit"].map(typeNamed).map(type => pieces(type).parts.map(part => part.split(/\W/)[0]));
  for (const name of options.filter(name => !taken!.includes(name))) problems.push(`PartOptions has no ${name}`);
  for (const name of fits.filter(name => !known!.includes(name))) problems.push(`Fit has no ${name}`);
  if (problems.length > 0) {
    console.error(problems.join("\n\n"));
    process.exit(1);
  }
  console.log(`ok: ${PAGE} has ${Buffer.byteLength(page)} bytes, and its ${calls.length} calls are those of the source`);
}
