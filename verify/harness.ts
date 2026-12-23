// compares the cases that BloodCAD built with the same cases in brepjs
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { AREAS, type Area } from "./areas.ts";
import { difference, type Facts, type Loose, type Measured } from "./measure.ts";
import { CHORD, compareFacts, compareMesh, exact, inspect, readStl, type Exact, type Triangle } from "./mesh.ts";

/** What brepjs made for a case, under the names that the Blood case uses */
export type Built = {
  /** Shapes with at least one solid */
  parts?: Record<string, unknown>;
  values?: Facts;
  /** Other files, each with a check that lists what is wrong with it */
  files?: Record<string, (bytes: Buffer) => string[] | Promise<string[]>>;
};
export type Allowance = {
  /** The largest gap in mm between the facets of the parts and the curves that they follow */
  chord?: number;
  /** Wider tolerances for the values of the case */
  loose?: Loose & { why: string };
};

/** What a case must do. Every case has a brepjs side, or a reason why it has none */
export type Case =
  | ({ kind: "builds"; make: () => Built | Promise<Built> } & Allowance)
  | { kind: "refuses"; reason: RegExp; make: () => unknown; brepjs: { refuses: RegExp } | { accepts: string } };
export type Cases = Record<string, Case>;

/** Both libraries build it and agree */
export const builds = (make: () => Built | Promise<Built>, allowance: Allowance = {}): Case => ({ kind: "builds", make, ...allowance });
/** Both libraries build one shape, which the Blood case saves with `one` */
export const single = (make: () => unknown, allowance: Allowance = {}): Case => builds(async () => ({ parts: { part: await make() } }), allowance);
/** Both libraries refuse it, each with a reason that matches, so an unrelated error does not count */
export const refuses = (reason: RegExp, theirs: RegExp, make: () => unknown): Case =>
  ({ kind: "refuses", reason, make, brepjs: { refuses: theirs } });
/** Only BloodCAD refuses it. `why` says why accepting it would be wrong, or that this is a gap */
export const refusesAlone = (reason: RegExp, why: string, make: () => unknown): Case =>
  ({ kind: "refuses", reason, make, brepjs: { accepts: why } });

/** Checks a mesh file that holds the same shape as brepjs, such as `{ "part.obj": meshOf(readObj, shape) }` */
export const meshOf = (read: (bytes: Buffer) => Triangle[], shape: unknown, chord = CHORD) =>
  async (bytes: Buffer): Promise<string[]> => compareMesh(read(bytes), await exact(shape, chord));

type Part = { name: string; stl: string; facts: Facts };
export type Outcome =
  | { kind: "built"; values: Facts; parts: Part[]; files: string[] }
  | { kind: "refused"; reason: string };

/** Reads what the Blood program saved, once, into types that later code can rely on */
export function readOutcomes(file: string): Map<string, Outcome> {
  const bad = (what: string): never => { throw new Error(`${file}: ${what}`); };
  const record = (x: unknown): Record<string, unknown> => x !== null && typeof x === "object" && !Array.isArray(x) ? x as any : bad("expected an object");
  const list = (x: unknown): unknown[] => Array.isArray(x) ? x : bad("expected a list");
  const words = (x: unknown): string => typeof x === "string" ? x : bad("expected text");
  const number = (x: unknown): number => typeof x === "number" && Number.isFinite(x) ? x : bad("expected a finite number");
  const truth = (x: unknown): boolean => typeof x === "boolean" ? x : bad("expected true or false");
  const numbers = (x: unknown, size: number): number[] => {
    const all = list(x).map(number);
    return all.length === size ? all : bad(`expected ${size} numbers`);
  };
  /** Blood writes an enum as its variant name around numbered fields */
  const variant = (x: unknown): [string, unknown] => {
    const entries = Object.entries(record(x));
    return entries.length === 1 ? entries[0]! : bad("expected one variant");
  };
  const measured = (x: unknown): Measured => {
    const [kind, fields] = variant(x);
    const value = record(fields)["0"];
    switch (kind) {
      case "Volume": case "Area": case "Length": case "Distance": case "Angle": case "Count": return { kind, value: number(value) };
      case "Bounds": return { kind, value: numbers(value, 6) };
      case "Point": return { kind, value: numbers(value, 3) };
      case "Flag": return { kind, value: truth(value) };
      case "Text": return { kind, value: words(value) };
      default: return bad(`unknown measurement ${kind}`);
    }
  };
  const unique = <T>(what: string, entries: [string, T][]): [string, T][] => {
    const seen = new Set<string>();
    for (const [name] of entries) {
      if (seen.has(name)) bad(`two ${what} are called ${name}`);
      seen.add(name);
    }
    return entries;
  };
  const outcome = (x: unknown): Outcome => {
    const [kind, fields] = variant(x);
    if (kind === "Refused") return { kind: "refused", reason: words(record(fields)["0"]) };
    if (kind !== "Built") return bad(`unknown outcome ${kind}`);
    const built = record(fields);
    return {
      kind: "built",
      values: Object.fromEntries(unique("values", list(built.values).map(record).map((v) => [words(v.name), measured(v.is)]))),
      parts: unique("parts", list(built.parts).map(record).map((p) => [words(p.name), {
        name: words(p.name),
        stl: words(p.stl),
        facts: {
          volume: { kind: "Volume", value: number(p.volume) },
          area: { kind: "Area", value: number(p.area) },
          bounds: { kind: "Bounds", value: numbers(p.bounds, 6) },
          center: { kind: "Point", value: numbers(p.center, 3) },
          surfaces: { kind: "Count", value: number(p.surfaces) },
          euler: { kind: "Count", value: number(p.euler) },
        } satisfies Facts as Facts,
      }])).map(([, part]) => part),
      files: unique("files", list(built.files).map((f) => [words(f), f])).map(([name]) => name),
    };
  };
  const cases = list(JSON.parse(readFileSync(file, "utf8"))).map(record);
  return new Map(unique("cases", cases.map((c) => {
    const name = words(c.name);
    return [/^[a-z0-9]+(-[a-z0-9]+)*$/.test(name) ? name : bad(`"${name}" is not in lower case with hyphens`), outcome(c.outcome)];
  })));
}

/** Runs the brepjs side, where an error result counts as a refusal just like a thrown error */
async function attempt(make: () => unknown): Promise<{ made: unknown } | { error: string }> {
  try {
    const made: any = await make();
    return made?.ok === false ? { error: String(made.error?.message ?? made.error) } : { made };
  } catch (error) {
    // a mistake in the case itself must not pass as a refusal by brepjs
    if (error instanceof ReferenceError || error instanceof SyntaxError || error instanceof TypeError) throw error;
    return { error: error instanceof Error ? error.message : String(error) };
  }
}

async function compareBuilt(folder: string, mine: Outcome & { kind: "built" }, theirs: Built, allow: Allowance): Promise<string[]> {
  const problems: string[] = [];
  const same = (what: string, got: string[], want: string[]) => {
    for (const name of want) if (!got.includes(name)) problems.push(`${what} ${name} is missing from BloodCAD`);
    for (const name of got) if (!want.includes(name)) problems.push(`${what} ${name} is missing from brepjs`);
    return want.filter((name) => got.includes(name));
  };
  const agree = (what: string, got: Measured, want: Measured) => {
    const wrong = difference(got, want, allow.loose);
    if (wrong) problems.push(`${what} ${wrong}`);
  };

  const values = theirs.values ?? {}, parts = theirs.parts ?? {}, files = theirs.files ?? {};
  if (Object.keys(values).length + Object.keys(parts).length + Object.keys(files).length === 0) problems.push("the case compares nothing");
  for (const name of same("value", Object.keys(mine.values), Object.keys(values))) agree(name, mine.values[name]!, values[name]!);

  for (const name of same("part", mine.parts.map((p) => p.name), Object.keys(parts))) {
    const part = mine.parts.find((p) => p.name === name)!;
    let want: Exact;
    try { want = await exact(parts[name], allow.chord ?? CHORD); }
    catch (error) { problems.push(`${name} has nothing to compare with: ${error instanceof Error ? error.message : error}`); continue; }
    problems.push(...compareFacts(part.facts, want).map((p) => `${name} ${p}`));
    const triangles = readStl(readFileSync(`${folder}/${part.stl}`));
    problems.push(...compareMesh(triangles, want).map((p) => `${part.stl} ${p}`));
    // the kernel and its file describe one mesh, so only the rounding of the file may differ
    const { volume, area } = part.facts, mesh = inspect(triangles), skin = area!.value as number;
    if (Math.abs(mesh.volume - (volume!.value as number)) > want.rounding * skin) problems.push(`${part.stl} has another volume than the part`);
  }

  const saved = mine.parts.map((p) => p.stl);
  for (const name of same("file", mine.files.filter((f) => !saved.includes(f)), Object.keys(files))) {
    problems.push(...(await files[name]!(readFileSync(`${folder}/${name}`))).map((p) => `${name} ${p}`));
  }
  return problems;
}

/** Lists what is wrong with one case, and nothing when it is right */
export async function compareCase(folder: string, mine: Outcome | undefined, theirs: Case | undefined): Promise<string[]> {
  if (!theirs) return ["the case is missing from brepjs"];
  if (!mine) return ["the case is missing from BloodCAD"];
  const reference = await attempt(theirs.make);
  if (theirs.kind === "builds") {
    if ("error" in reference) return [`brepjs refused it: ${reference.error}`];
    if (mine.kind === "refused") return [`BloodCAD refused it: ${mine.reason}`];
    return compareBuilt(folder, mine, reference.made as Built, theirs);
  }
  const problems: string[] = [];
  if (mine.kind === "built") problems.push("BloodCAD built it, but must refuse it");
  else if (!theirs.reason.test(mine.reason)) problems.push(`the reason "${mine.reason}" does not match ${theirs.reason}`);
  if ("accepts" in theirs.brepjs) {
    if ("error" in reference) problems.push(`brepjs refused it too: ${reference.error}`);
  } else if ("made" in reference) problems.push("brepjs built it, but the case says that both refuse it");
  else if (!theirs.brepjs.refuses.test(reference.error)) problems.push(`the reason "${reference.error}" of brepjs does not match ${theirs.brepjs.refuses}`);
  return problems;
}

/** The brepjs side of every area, from cases/AREA.ts */
export async function loadCases(): Promise<Map<Area, Cases>> {
  return new Map(await Promise.all(AREAS.map(async (area) => [area, (await import(`./cases/${area}.ts`)).default as Cases] as const)));
}

export type Verdict = { name: string; problems: string[] };

/** Compares every case under a folder that the Blood program wrote, or only those of the wanted areas */
export async function compareAll(folder: string, cases: Map<Area, Cases>, wanted: (area: string) => boolean = () => true): Promise<Verdict[]> {
  const verdicts: Verdict[] = [];
  for (const extra of existsSync(folder) ? readdirSync(folder).filter((name) => wanted(name) && !cases.has(name as Area)) : []) {
    verdicts.push({ name: extra, problems: ["the area is missing from brepjs"] });
  }
  for (const [area, theirs] of cases) {
    if (!wanted(area)) continue;
    const file = `${folder}/${area}/cases.json`;
    if (!existsSync(file)) { verdicts.push({ name: area, problems: ["the area is missing from BloodCAD"] }); continue; }
    const mine = readOutcomes(file);
    for (const name of new Set([...Object.keys(theirs), ...mine.keys()])) {
      verdicts.push({ name: `${area}/${name}`, problems: await compareCase(`${folder}/${area}/${name}`, mine.get(name), theirs[name]) });
    }
  }
  return verdicts;
}
