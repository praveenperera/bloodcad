// checks docs/parity.tsv against brepjs, the BloodCAD symbols, the tests and the cases
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { AREAS, isArea, type Area } from "./areas.ts";
import { printInventory, readInventory, type Item, type Kind } from "./inventory.ts";

const STATUSES = ["done", "partial", "missing", "exact-only", "n/a"] as const;
export type Status = (typeof STATUSES)[number];
const TARGETS = ["printing", "later"] as const;
type Target = (typeof TARGETS)[number];
const HEADER = ["area", "target", "brepjs", "module", "status", "blood", "tests", "note"];

type Row = { line: number; area: Area; target: Target; name: string; module: string; blood: string[]; tests: string[]; note: string; status: Status };
/** What the ledger is checked against */
export type World = {
  items: Item[];
  /** Blood names, and whether users can call them */
  symbols: Map<string, { isPublic: boolean }>;
  tests: Set<string>;
  /** Cases as AREA/NAME */
  cases: Set<string>;
};

/** Checks one ledger, and returns every problem instead of stopping at the first */
export function checkLedger(ledger: string, world: World): { rows: Row[]; problems: string[] } {
  const problems: string[] = [];
  const rows: Row[] = [];
  const lines = ledger.split("\n");
  if (lines.pop() !== "") problems.push("the last line has no line break");
  if (lines[0] !== HEADER.join("\t")) problems.push(`line 1 must be the header: ${HEADER.join(", ")}`);
  const split = (cell: string) => cell === "" ? [] : cell.split("; ");
  lines.slice(1).forEach((text, index) => {
    const line = index + 2;
    const cells = text.split("\t");
    if (cells.length !== HEADER.length) { problems.push(`line ${line} has ${cells.length} columns, not ${HEADER.length}`); return; }
    const [area, target, name, module, status, blood, tests, note] = cells as [string, string, string, string, string, string, string, string];
    if (!isArea(area)) { problems.push(`line ${line}: unknown area "${area}"`); return; }
    if (!(TARGETS as readonly string[]).includes(target)) { problems.push(`line ${line}: unknown target "${target}"`); return; }
    if (!(STATUSES as readonly string[]).includes(status)) { problems.push(`line ${line}: unknown status "${status}"`); return; }
    if (cells.some((cell) => cell !== cell.trim())) problems.push(`line ${line}: a cell starts or ends with a space`);
    rows.push({ line, area, target: target as Target, name, module, status: status as Status, blood: split(blood), tests: split(tests), note });
  });

  // areas stay together, so that people who work on different areas edit different lines
  const order = rows.map((row) => AREAS.indexOf(row.area));
  rows.forEach((row, i) => { if (i > 0 && order[i]! < order[i - 1]!) problems.push(`line ${row.line}: ${row.area} rows belong above ${rows[i - 1]!.area}`); });

  const wanted = new Map(world.items.filter((item) => item.kind !== "type").map((item) => [item.name, item]));
  const seen = new Map<string, number>();
  for (const row of rows) {
    const at = `line ${row.line}: ${row.name}`;
    const first = seen.get(row.name);
    if (first !== undefined) problems.push(`${at} already has a row on line ${first}`);
    else seen.set(row.name, row.line);
    const item = wanted.get(row.name);
    if (!item) { problems.push(`${at} is not public in brepjs`); continue; }
    if (item.module !== row.module) problems.push(`${at} comes from ${item.module}, not ${row.module}`);

    const claims = row.status === "done" || row.status === "partial";
    if (row.status !== "done" && row.note === "") problems.push(`${at} is ${row.status} without a note`);
    if (row.status === "n/a" && row.target === "printing") problems.push(`${at} is n/a, so printing cannot need it`);
    if (claims && row.blood.length === 0) problems.push(`${at} is ${row.status} without a Blood name`);
    if (claims && row.tests.length === 0) problems.push(`${at} is ${row.status} without a test or case`);
    if (!claims && (row.blood.length > 0 || row.tests.length > 0)) problems.push(`${at} is ${row.status}, but names Blood code or tests`);
    for (const name of row.blood) {
      const symbol = world.symbols.get(name);
      if (!symbol) problems.push(`${at} names ${name}, which blood map does not know`);
      else if (!symbol.isPublic) problems.push(`${at} names ${name}, which is not public`);
    }
    for (const test of row.tests) {
      const known = test.startsWith("case:") ? world.cases.has(test.slice(5)) : world.tests.has(test);
      if (!known) problems.push(`${at} names a test that does not exist: ${test}`);
    }
    if (row.status === "partial" && item.kind === "options") {
      const options = /\{(.*)\}$/.exec(item.name)![1]!.split(" ");
      if (!options.some((option) => new RegExp(`\\b${option}\\b`).test(row.note))) problems.push(`${at} is partial, but its note names none of the options`);
    }
  }
  for (const [name, item] of wanted) if (!seen.has(name)) problems.push(`${name} from ${item.module} has no row`);
  return { rows, problems };
}

const KINDS: [Exclude<Kind, "type">, string][] = [["value", "Exports"], ["member", "Methods"], ["options", "Option objects"]];

/** The counts of what printing needs, and then of the rest, as Markdown */
export function countTable(rows: Row[], items: Item[]): string {
  const kinds = new Map(items.map((item) => [item.name, item.kind]));
  const table = (label: string, some: Row[], groups: [string, (row: Row) => boolean][]) => {
    const line = (name: string, part: Row[]) =>
      `| ${[name, ...STATUSES.map((status) => part.filter((row) => row.status === status).length), part.length].join(" | ")} |`;
    return [`| ${[label, ...STATUSES, "total"].join(" | ")} |`, `| --- |${" ---: |".repeat(STATUSES.length + 1)}`,
      ...groups.map(([name, belongs]) => line(name, some.filter(belongs))), line("All", some)].join("\n");
  };
  const byArea = AREAS.map((area): [string, (row: Row) => boolean] => [area, (row) => row.area === area]);
  const byKind = KINDS.map(([kind, label]): [string, (row: Row) => boolean] => [label, (row) => kinds.get(row.name) === kind]);
  const printing = rows.filter((row) => row.target === "printing"), later = rows.filter((row) => row.target === "later");
  return ["### For 3D printing", table("Area", printing, byArea), table("Kind", printing, byKind), "### Everything else", table("Area", later, byArea)].join("\n\n");
}

const [OPEN, CLOSE] = ["<!-- counts -->", "<!-- end of counts -->"];
/** Puts the table between its two markers */
export function withTable(page: string, table: string): string {
  const [from, to] = [page.indexOf(OPEN), page.indexOf(CLOSE)];
  if (from < 0 || to < from) throw new Error(`docs/parity.md needs ${OPEN} and then ${CLOSE}`);
  return `${page.slice(0, from + OPEN.length)}\n${table}\n${page.slice(to)}`;
}

/** Reads `blood map --json --all`, which lists symbols and tests together */
export function readMap(json: string): Pick<World, "symbols" | "tests"> {
  const symbols: World["symbols"] = new Map(), tests: World["tests"] = new Set();
  const entries: unknown = JSON.parse(json);
  if (!Array.isArray(entries)) throw new Error("blood map did not write a list");
  for (const { name, kind, sig } of entries) {
    if (typeof name !== "string" || typeof kind !== "string" || typeof sig !== "string") throw new Error("blood map wrote an entry without a name, kind or signature");
    if (kind === "test") tests.add(name);
    // a type and its constructor function can share a name, so one public entry is enough
    else symbols.set(name, { isPublic: /^(@\S+ )*pub /.test(sig) || symbols.get(name)?.isPublic === true });
  }
  return { symbols, tests };
}

export const docs = (name: string) => new URL(`../docs/${name}`, import.meta.url);

/** The real world: installed brepjs, a saved `blood map`, and the case files */
export async function readWorld(map: string): Promise<World & { inventory: string; version: string }> {
  const { loadCases } = await import("./harness.ts");
  const inventory = readInventory();
  const cases = new Set([...await loadCases()].flatMap(([area, all]) => Object.keys(all).map((name) => `${area}/${name}`)));
  return { ...readMap(readFileSync(map, "utf8")), cases, items: inventory.items, version: inventory.version, inventory: printInventory(inventory) };
}

// node ledger.ts BLOOD_MAP_JSON [--write]
if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [map, write] = process.argv.slice(2);
  if (!map || (write !== undefined && write !== "--write")) throw new Error("usage: node ledger.ts BLOOD_MAP_JSON [--write]");
  const world = await readWorld(map);
  const { rows, problems } = checkLedger(readFileSync(docs("parity.tsv"), "utf8"), world);
  const table = countTable(rows, world.items);
  for (const [name, fresh] of [
    ["parity.md", withTable(readFileSync(docs("parity.md"), "utf8"), table)],
    ["brepjs-api.tsv", world.inventory],
  ] as const) {
    if (write) writeFileSync(docs(name), fresh);
    else if (readFileSync(docs(name), "utf8") !== fresh) problems.push(`docs/${name} is out of date, so run: blood run tests.main -- parity --write`);
  }
  console.log(`${table}\n`);
  for (const problem of problems) console.log(`FAIL ${problem}`);
  console.log(problems.length ? `${problems.length} problems in the ledger` : `ok   ${rows.length} rows cover brepjs ${world.version}`);
  process.exitCode = problems.length ? 1 : 0;
}
