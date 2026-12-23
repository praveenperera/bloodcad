// proves that the harness and the ledger checker catch deliberate faults
// it changes copies of the real results and runs build/check, so run scripts/parity.sh and build check first
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, describe, test } from "node:test";
import { box, exportSTEPConfigured, exportSTL, unwrap } from "brepjs/quick";
import type { Area } from "./areas.ts";
import { compareAll, loadCases, refuses, type Cases } from "./harness.ts";
import { checkLedger, countTable, docs, readWorld, withTable } from "./ledger.ts";
import { linesOf, missing } from "./docs.ts";
import { compareStep } from "./step.ts";
import { callOf, inlineCode, mentioned, says, typeOf } from "./quick.ts";
import { difference, distance, count } from "./measure.ts";
import { readStl, type Triangle, type Vec } from "./mesh.ts";
import { parse3mf, parseZip, tags } from "./threemf.ts";
import { draw, leftOut as findings, readObjects, rowsThrough, type Layer, type Placed } from "./orca/gcode.ts";

const out = fileURLToPath(new URL("../out/", import.meta.url));
const temporary = mkdtempSync(join(tmpdir(), "bloodcad-faults-"));
after(() => rmSync(temporary, { recursive: true }));

/** A few cases of each kind, so that the faults stay quick as cases are added */
const SAMPLE: Partial<Record<Area, string[]>> = {
  foundation: ["gap-between-boxes", "sheared", "box-without-width"],
  "curves-2d": ["polygon", "corner-too-large"],
  solids: ["fuse", "cut", "cylinder"],
  io: ["stl-box"],
};

describe("check", () => {
  /** The triangles of a block, inside out for a cavity */
  const block = (low: Vec, high: Vec, cavity = false): Triangle[] => {
    const p = Array.from({ length: 8 }, (_, i): Vec => [i & 1 ? high[0] : low[0], i & 2 ? high[1] : low[1], i & 4 ? high[2] : low[2]]);
    return [[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]]
      .map(([a, b, c]): Triangle => cavity ? [p[a!]!, p[c!]!, p[b!]!] : [p[a!]!, p[b!]!, p[c!]!]);
  };
  const cube = block([0, 0, 0], [10, 10, 10]);
  /** Runs the program on a file with these triangles */
  const run = (name: string, triangles: Triangle[]) => {
    const file = join(temporary, `${name}.stl`), data = Buffer.alloc(84 + 50 * triangles.length);
    data.writeUInt32LE(triangles.length, 80);
    triangles.forEach((t, i) => t.flat().forEach((x, k) => data.writeFloatLE(x, 84 + 50 * i + 12 + 4 * k)));
    writeFileSync(file, data);
    return spawnSync(fileURLToPath(new URL("../build/check", import.meta.url)), [file], { encoding: "utf8" });
  };

  test("a cavity below the top face and a body on top are sound", () => {
    for (const other of [block([2, 2, 2], [8, 8, 9], true), block([2, 2, 10], [8, 8, 12])]) {
      const { status, stdout } = run("sound", [...cube, ...other]);
      assert.equal(status, 0, stdout);
      assert.match(stdout, /^24 triangles, 2 parts, /);
    }
  });
  test("a ceiling without thickness, with its place", () => {
    const { status, stdout } = run("ceiling", [...cube, ...block([2, 2, 2], [8, 8, 10], true)]);
    assert.equal(status, 1, stdout);
    assert.match(stdout, /, 0 bad edges, 0 flat, 0 crossing, 0 folded, [1-9]\d* without thickness\n/);
    const at = /^a wall without thickness at ([\d.]+), ([\d.]+), 10\.000$/m.exec(stdout);
    assert.ok(at && [at[1], at[2]].every((x) => Number(x) > 2 && Number(x) < 8), stdout);
  });
});

describe("cases", async () => {
  const all = await loadCases();
  const cases = new Map(Object.entries(SAMPLE).map(([area, names]) =>
    [area as Area, Object.fromEntries(names.map((name) => [name, all.get(area as Area)![name]!]))]));
  const sample = join(temporary, "sample");
  for (const [area, names] of Object.entries(SAMPLE)) {
    const saved = JSON.parse(readFileSync(`${out}cases/${area}/cases.json`, "utf8")).filter((c: any) => names.includes(c.name));
    assert.equal(saved.length, names.length, `every sample case of ${area} exists`);
    mkdirSync(`${sample}/${area}`, { recursive: true });
    writeFileSync(`${sample}/${area}/cases.json`, JSON.stringify(saved));
    for (const { name, outcome } of saved) if (outcome.Built) cpSync(`${out}cases/${area}/${name}`, `${sample}/${area}/${name}`, { recursive: true });
  }
  let copies = 0;
  /** Compares a changed copy of the sample, and returns only what failed */
  const failures = async (change: (folder: string) => void, theirs: Map<Area, Cases> = cases) => {
    const folder = join(temporary, String(copies++));
    cpSync(sample, folder, { recursive: true });
    change(folder);
    return (await compareAll(folder, theirs)).filter((v) => v.problems.length > 0);
  };
  const edit = (area: string, change: (cases: any[]) => unknown) => (folder: string) => {
    const file = `${folder}/${area}/cases.json`;
    const all = JSON.parse(readFileSync(file, "utf8"));
    const next = change(all);
    writeFileSync(file, JSON.stringify(Array.isArray(next) ? next : all));
  };
  const named = (all: any[], name: string) => all.find((c) => c.name === name)!;

  test("the unchanged sample passes", async () => assert.deepEqual(await failures(() => {}), []));

  test("a wrong volume", async () => {
    const found = await failures(edit("solids", (all) => { named(all, "fuse").outcome.Built.parts[0].volume *= 1.00001; }));
    assert.deepEqual(found.map((v) => v.name), ["solids/fuse"]);
    assert.match(found[0]!.problems.join(), /^part volume is [^\n]* outside the tolerance,part.stl has another volume than the part$/);
  });

  test("a wrong distance", async () => {
    const found = await failures(edit("foundation", (all) => { named(all, "gap-between-boxes").outcome.Built.values[0].is.Distance["0"] = 5.0001; }));
    assert.deepEqual(found, [{ name: "foundation/gap-between-boxes", problems: ["gap is 5.0001, expected 5, which is outside the tolerance"] }]);
  });

  test("the mesh of another shape", async () => {
    const found = await failures((folder) => copyFileSync(`${folder}/solids/cut/part.stl`, `${folder}/solids/fuse/part.stl`));
    assert.deepEqual(found.map((v) => v.name), ["solids/fuse"]);
    for (const what of ["volume", "area", "bounds", "center", "has a place", "leaves out"]) assert.match(found[0]!.problems.join("\n"), new RegExp(`^part.stl ${what} `, "m"));
  });

  test("a wrong count of tunnels or surfaces", async () => {
    const found = await failures(edit("solids", (all) => { Object.assign(named(all, "cut").outcome.Built.parts[0], { euler: 0, surfaces: 2 }); }));
    assert.deepEqual(found, [{ name: "solids/cut", problems: ["part surfaces is 2, expected 1", "part euler is 0, expected 2"] }]);
  });

  /** Rewrites the triangles of a real mesh, three corners each, and returns what is wrong with it then */
  const remesh = async (change: (triangles: Triangle[]) => Triangle[], name = "io/stl-box/box.stl") => {
    const found = await failures((folder) => {
      const next = change(readStl(readFileSync(`${folder}/${name}`)));
      const written = Buffer.alloc(84 + next.length * 50);
      written.writeUInt32LE(next.length, 80);
      next.forEach((triangle, i) => triangle.flat().forEach((x, j) => written.writeFloatLE(x, 96 + i * 50 + j * 4)));
      writeFileSync(`${folder}/${name}`, written);
    });
    assert.deepEqual(found.map((v) => v.name), [name.slice(0, name.lastIndexOf("/"))]);
    return found[0]!.problems.join("\n");
  };
  const flipped = ([a, b, c]: Triangle): Triangle => [b, a, c];

  test("a mesh with a hole", async () => assert.match(await remesh((all) => all.slice(1)), /^box.stl has 3 open edges$/m));
  test("a mesh with one triangle turned over", async () =>
    assert.match(await remesh((all) => [flipped(all[0]!), ...all.slice(1)]), /^box.stl has 3 turned edges$/m));
  test("a mesh that faces in", async () => assert.match(await remesh((all) => all.map(flipped)), /^box.stl volume is -48, expected 48/m));
  test("a mesh with a flat triangle", async () =>
    assert.match(await remesh((all) => [...all, [[0, 0, 0], [1, 1, 1], [2, 2, 2]]]), /^box.stl has 1 flat triangles$/m));
  test("a mesh with a triangle twice", async () =>
    assert.match(await remesh((all) => [...all, all[0]!]), /^box.stl has 3 crowded edges$/m));
  test("a mesh in inches", async () =>
    assert.match(await remesh((all) => all.map((t) => t.map((q) => q.map((x) => x / 25.4)) as Triangle)), /^box.stl bounds is .* outside the tolerance$/m));

  test("a dent that the volume and the size do not show", async () => {
    // one point of the side wall moves in by five times the allowed gap
    const found = await remesh((all) => {
      const dent = all.flat().find((q) => q[2] === 5 && q[0] > 1 && q[1] > 1)!;
      const inner = (q: Vec): Vec => String(q) === String(dent) ? [q[0] * 0.975, q[1] * 0.975, q[2]] : q;
      return all.map((t) => t.map(inner) as Triangle);
    }, "solids/cylinder/part.stl");
    assert.deepEqual(found.replace(/0\.0\d+/g, "N").split("\n"), [
      "part.stl has a place N mm away from the brepjs shape", "part.stl leaves out a place of the brepjs shape by N mm",
      "part.stl has another volume than the part",
    ]);
  });

  test("a flat part that is slightly too large, which brepjs keeps as free-form surfaces", async () => {
    const found = await remesh((all) => all.map((t) => t.map((q) => q.map((x) => x * 1.001)) as Triangle), "foundation/sheared/part.stl");
    for (const what of ["volume", "area", "bounds", "center"]) assert.match(found, new RegExp(`^part.stl ${what} `, "m"));
  });

  test("a case that only brepjs has", async () => {
    const found = await failures(edit("solids", (all) => all.filter((c) => c.name !== "cut")));
    assert.deepEqual(found, [{ name: "solids/cut", problems: ["the case is missing from BloodCAD"] }]);
  });

  test("a case that only BloodCAD has", async () => {
    const { cut: _, ...rest } = cases.get("solids")!;
    const found = await failures(() => {}, new Map(cases).set("solids", rest));
    assert.deepEqual(found, [{ name: "solids/cut", problems: ["the case is missing from brepjs"] }]);
  });

  test("an area that BloodCAD did not write", async () => {
    const found = await failures((folder) => rmSync(`${folder}/io`, { recursive: true }));
    assert.deepEqual(found, [{ name: "io", problems: ["the area is missing from BloodCAD"] }]);
  });

  test("a value that one side left out", async () => {
    const found = await failures(edit("foundation", (all) => { named(all, "gap-between-boxes").outcome.Built.values = []; }));
    assert.deepEqual(found, [{ name: "foundation/gap-between-boxes", problems: ["value gap is missing from BloodCAD"] }]);
  });

  test("an unexpected success", async () => {
    const found = await failures(edit("foundation", (all) => {
      named(all, "box-without-width").outcome = { Built: { values: [], parts: [], files: [] } };
    }));
    assert.deepEqual(found, [{ name: "foundation/box-without-width", problems: ["BloodCAD built it, but must refuse it"] }]);
  });

  test("an unexpected refusal, and a refusal for another reason", async () => {
    const found = await failures(edit("curves-2d", (all) => {
      named(all, "polygon").outcome = { Refused: { "0": "wire: broken" } };
      named(all, "corner-too-large").outcome = { Refused: { "0": "wire: broken" } };
    }));
    assert.deepEqual(found.map((v) => v.name), ["curves-2d/polygon", "curves-2d/corner-too-large"]);
    assert.deepEqual(found[0]!.problems, ["BloodCAD refused it: wire: broken"]);
    assert.match(found[1]!.problems[0]!, /does not match/);
  });

  test("an error in brepjs that has nothing to do with the refusal", async () => {
    const other: Cases = { ...cases.get("foundation"), "box-without-width": refuses(/Degenerate/, /^makeBox: /, () => { throw new Error("out of memory"); }) };
    const found = await failures(() => {}, new Map(cases).set("foundation", other));
    assert.deepEqual(found, [{ name: "foundation/box-without-width", problems: ['the reason "out of memory" of brepjs does not match /^makeBox: /'] }]);
  });

  test("a mistake in the brepjs side of a case, which is not a refusal", async () => {
    const broken: Cases = { ...cases.get("foundation"), "box-without-width": refuses(/^box: /, /box/, () => (undefined as any).box()) };
    await assert.rejects(failures(() => {}, new Map(cases).set("foundation", broken)), TypeError);
  });

  test("results that are not finite or repeat a name", async () => {
    await assert.rejects(failures(edit("solids", (all) => { named(all, "fuse").outcome.Built.parts[0].volume = null; })), /expected a finite number/);
    await assert.rejects(failures(edit("solids", (all) => [...all, all[0]])), /two cases are called/);
    assert.ok(difference(distance(NaN), distance(1)));
    assert.ok(difference(count(1), distance(1)));
  });
});

describe("ledger", async () => {
  const world = await readWorld(`${out}blood-map.json`);
  const ledger = readFileSync(docs("parity.tsv"), "utf8");
  const lines = ledger.split("\n");
  const at = (name: string) => lines.findIndex((line) => line.split("\t")[2] === name);
  /** Checks a copy of the ledger where one row has other cells, or is gone */
  const problems = (name: string, change: (cells: string[]) => string[][]) => {
    const index = at(name);
    assert.ok(index > 0, `${name} has a row`);
    const next = lines.toSpliced(index, 1, ...change(lines[index]!.split("\t")).map((cells) => cells.join("\t")));
    return checkLedger(next.join("\n"), world).problems;
  };
  const only = (found: string[], expected: RegExp) => {
    assert.equal(found.length, 1, found.join("\n"));
    assert.match(found[0]!, expected);
  };
  const cell = (column: number, text: string) => (cells: string[]) => [cells.with(column, text)];
  // a row of the test's own, so that progress on the real rows cannot break the test
  const claim = (status: string, blood: string, tests: string, note: string) => (cells: string[]) => [[cells[0]!, status === "n/a" ? "later" : cells[1]!, ...cells.slice(2, 4), status, blood, tests, note]];
  const test1 = [...world.tests][0]!;

  test("the real ledger passes", () => assert.deepEqual(checkLedger(ledger, world).problems, []));
  test("options in lists, in constructors and in other options have rows", () => {
    const names = new Set(world.items.filter((item) => item.kind === "options").map((item) => item.name));
    for (const name of [
      "ShapeOptions{alpha color name shape}", "SweepSectionConfig{location wire}", "StepExportPart{color name shape}",
      "Sketch(options){defaultDirection defaultOrigin}", "LoftOptions.start{face kind weight}",
    ]) assert.ok(names.has(name), name);
  });
  test("the API list has the types of a namespace", () =>
    assert.equal(world.items.find((item) => item.name === "csg.EvaluatorOptions")?.kind, "type"));
  test("an export without a row", () => only(problems("loft", () => []), /^loft from operations\/api has no row$/));
  test("an export with two rows", () => only(problems("loft", (cells) => [cells, cells]), /loft already has a row/));
  test("a name that brepjs does not have", () => {
    const found = problems("loft", cell(2, "lofty"));
    assert.deepEqual(found.map((p) => p.replace(/^line \d+: /, "")), ["lofty is not public in brepjs", "loft from operations/api has no row"]);
  });
  test("a Blood name that does not exist", () => only(problems("loft", claim("done", "cad.lofty", test1, "")), /names cad.lofty, which blood map does not know/));
  test("a Blood name that is private", () => {
    const hidden = [...world.symbols].find(([name, { isPublic }]) => name.startsWith("cad.") && !isPublic)![0];
    only(problems("loft", claim("done", hidden, test1, "")), /which is not public/);
  });
  test("a test and a case that do not exist", () => {
    only(problems("loft", claim("partial", "cad.loft", "cad.no such test", "x")), /names a test that does not exist: cad.no such test/);
    only(problems("loft", claim("done", "cad.loft", "case:solids/no-such-case", "")), /names a test that does not exist: case:solids/);
  });
  test("a claim without evidence", () => {
    only(problems("loft", claim("done", "cad.loft", "", "")), /is done without a test or case/);
    only(problems("loft", claim("partial", "", test1, "x")), /is partial without a Blood name/);
  });
  test("a claim about something that needs exact surfaces", () =>
    only(problems("exportSTEP", claim("exact-only", "cad.loft", test1, "x")), /is exact-only, but names Blood code or tests/));
  test("a status without a note", () => {
    only(problems("loft", claim("partial", "cad.loft", test1, "")), /is partial without a note/);
    only(problems("loft", claim("missing", "", "", "")), /is missing without a note/);
    only(problems("loft", claim("n/a", "", "", "")), /is n\/a without a note/);
    only(problems("loft", claim("exact-only", "", "", "")), /is exact-only without a note/);
  });
  test("a partial option object that does not say which option", () => {
    const name = world.items.find((item) => item.name.startsWith("LoftOptions{"))!.name;
    only(problems(name, claim("partial", "cad.loft", test1, "some are left")), /names none of the options/);
  });
  test("an unknown status, an unknown area and a row in the wrong place", () => {
    assert.match(problems("loft", cell(4, "finished")).join("\n"), /unknown status "finished"/);
    assert.match(problems("loft", cell(0, "shapes")).join("\n"), /unknown area "shapes"/);
    assert.match(problems("loft", cell(0, "foundation")).join("\n"), /foundation rows belong above solids/);
  });
  test("a target that is unknown, or that counts something with no meaning in Blood", () => {
    assert.match(problems("loft", cell(1, "someday")).join("\n"), /unknown target "someday"/);
    only(problems("loft", (cells) => [[cells[0]!, "printing", ...cells.slice(2, 4), "n/a", "", "", "x"]]), /is n\/a, so printing cannot need it/);
  });
  test("a table that is out of date", () => {
    const page = readFileSync(docs("parity.md"), "utf8");
    assert.notEqual(withTable(page, "| old |"), page);
    assert.throws(() => withTable("no markers", "| |"), /needs/);
  });
  test("counts that show what needs exact surfaces apart from what is done", () => {
    const { rows } = checkLedger(ledger, world);
    const exact = rows.filter((row) => row.status === "exact-only" && row.target === "printing" && row.area === "io");
    assert.ok(exact.length > 0);
    const io = countTable(rows, world.items).split("\n").find((line) => line.startsWith("| io |"))!.split(" | ");
    assert.equal(Number(io[4]), exact.length);
  });
});

describe("the check of the examples in the guides", () => {
  const page = ["Text", "", "  ```blood", "  let a = 1", "", "  let b = f(a)", "  ```", "```sh", "ls", "```"].join("\n");
  const built = 'test "t" {\n        let a = 1\n        let b = f(a)\n}\n';
  test("takes an example that a file has, whatever its indent", () => assert.deepEqual(missing(page, [linesOf(built)]), []));
  test("names the line of an example whose call changed", () => assert.deepEqual(missing(page, [linesOf(built.replace("f(a)", "g(a)"))]), [3]));
  test("refuses an example with a line in between", () => assert.deepEqual(missing(page, [linesOf(built.replace("let b", "a += 1\nlet b"))]), [3]));
  test("refuses a block without an end", () => assert.throws(() => missing("```blood\nlet a = 1", [])));
});

describe("the reader of archives", () => {
  /** An archive of files that are not packed, in the form ZIP64 with all its numbers in the wide fields */
  const wide = (files: Record<string, string>, spoil?: (tail: Buffer) => void) => {
    const bodies: Buffer[] = [], list: Buffer[] = [];
    let at = 0;
    for (const [name, text] of Object.entries(files)) {
      const [label, content, head, entry, extra] = [Buffer.from(name), Buffer.from(text), Buffer.alloc(30), Buffer.alloc(46), Buffer.alloc(33)];
      head.writeUInt32LE(0x04034b50, 0);
      head.writeUInt16LE(label.length, 26);
      entry.writeUInt32LE(0x02014b50, 0);
      for (const field of [20, 24, 42]) entry.writeUInt32LE(0xffffffff, field);
      entry.writeUInt16LE(label.length, 28);
      entry.writeUInt16LE(extra.length, 30);
      // another extra field comes first
      extra.writeUInt16LE(0x5455, 0);
      extra.writeUInt16LE(1, 2);
      extra.writeUInt16LE(1, 5);
      extra.writeUInt16LE(24, 7);
      [content.length, content.length, at].forEach((x, i) => extra.writeBigUInt64LE(BigInt(x), 9 + 8 * i));
      bodies.push(head, label, content);
      list.push(entry, label, extra);
      at += 30 + label.length + content.length;
    }
    const directory = Buffer.concat(list), tail = Buffer.alloc(56 + 20 + 22);
    tail.writeUInt32LE(0x06064b50, 0);
    tail.writeBigUInt64LE(BigInt(Object.keys(files).length), 32);
    tail.writeBigUInt64LE(BigInt(at), 48);
    tail.writeUInt32LE(0x07064b50, 56);
    tail.writeBigUInt64LE(BigInt(at + directory.length), 64);
    tail.writeUInt32LE(0x06054b50, 76);
    tail.writeUInt16LE(0xffff, 86);
    tail.writeUInt32LE(0xffffffff, 92);
    spoil?.(tail);
    return Buffer.concat([...bodies, directory, tail]);
  };
  /** A file with one triangle, whose parts can be replaced */
  const model = (change: Record<string, string> = {}) => wide({
    "[Content_Types].xml": `<Types><Default Extension="rels" ContentType="r"/><Override PartName="/3D/3dmodel.model" ContentType="m"/></Types>`,
    "_rels/.rels": `<Relationships><Relationship Target="3D/3dmodel.model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>`,
    "3D/3dmodel.model": `<model><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources><build><item objectid="1"/></build></model>`,
    ...change,
  });
  test("reads the forms of XML that are legal, and refuses broken ones", () => {
    const names = (xml: string) => tags(xml).filter(({ open }) => open).map(({ name, attributes }) => [name, attributes.n]);
    for (const head of ["", '<?xml version="1.0"?>\n', "\uFEFF<?xml version='1.0' encoding='utf-8' standalone='yes'?>", "<!-- a > b -->"]) {
      assert.deepEqual(names(`${head}<a n='1 "x"'><b n="&lt;&amp;lt;&#65;&#x42;&apos;"/></a>`), [["a", '1 "x"'], ["b", "<&lt;AB'"]]);
    }
    for (const broken of ['<?xml version="1.0" encoding="utf-16"?><a/>', "<a><b></a></b>", "<a", '<a n="1/>']) assert.throws(() => tags(broken), broken);
  });
  test("reads a model at a path without a slash, with its type for itself, and without a name or a unit", () => {
    const { objects, unit, untyped } = parse3mf(model(), "x");
    assert.deepEqual([objects.get("1")!.name, objects.get("1")!.mesh!.triangles, unit, untyped], [undefined, [[0, 1, 2]], undefined, []]);
  });
  test("refuses an entry without a type unless asked not to", () => {
    const file = model({ "Metadata/a.config": "" });
    assert.throws(() => parse3mf(file, "x"), /^Error: Metadata\/a\.config has no content type$/);
    assert.deepEqual(parse3mf(file, "x", true).untyped, ["Metadata/a.config"]);
  });
  test("reads the ZIP64 form that OpenSCAD writes", () => {
    const read = parseZip(wide({ "a.txt": "first", "b/c.txt": "the second" }), "x");
    assert.deepEqual([...read].map(([name, data]) => [name, data.toString()]), [["a.txt", "first"], ["b/c.txt", "the second"]]);
  });
  test("refuses broken ones", () => {
    assert.throws(() => parseZip(wide({ a: "b" }, (tail) => tail.writeUInt32LE(0, 56)), "x"), /x has a broken end/);
    assert.throws(() => parseZip(wide({ a: "b" }, (tail) => tail.writeBigUInt64LE(1n << 60n, 64)), "x"), /x has a broken end/);
    assert.throws(() => parseZip(wide({ a: "b" }, (tail) => tail.writeBigUInt64LE(9n, 32)), "x"), /x has a broken list of entries/);
    assert.throws(() => parseZip(wide({ a: "b" }, (tail) => tail.writeBigUInt64LE(1n << 60n, 48)), "x"), /x has a broken list of entries/);
  });
});

describe("the page of calls", () => {
  const tolerance = ", tolerance: Tolerance = Tolerance.standard()";
  test("shortens a function, a method and a pair", () => {
    assert.deepEqual(callOf("cad.cone", `pub fn cone(r: f64, sides: u64, o: Options = Options {}${tolerance}) -> Solid fails { ShapeError }`), { call: "cad.cone(r, sides: u64, o: Options = .{})", fails: "cad.ShapeError" });
    assert.deepEqual(callOf("cad.Path.line_to", "pub fn Path.line_to(mut p: Path, to: V2) fails { ShapeError, DrawingError }"), { call: "path.line_to(to: V2) -> ()", fails: "cad.ShapeError, cad.DrawingError" });
    assert.deepEqual(callOf("cad.ends", "pub fn ends(at: (f64, f64)) -> (f64, f64)"), { call: "cad.ends(at: (f64, f64)) -> (f64, f64)", fails: "nothing" });
  });
  test("reads a struct and an enum", () => {
    assert.equal(typeOf("Ring", "// cad.Ring  cad/a.blood\n1 | namespace cad;\n2 | /// A ring\n3 | @derive(Copy) pub struct Ring {\n4 |     /// Its middle\n5 |     pub at: V3 = ORIGIN\n6 |     pub radius: f64\n7 |     pub tolerance: Tolerance = Tolerance.standard()\n8 | }"), "Ring { at: V3 = ORIGIN, radius }");
    assert.equal(typeOf("Size", "1 | pub enum Size { Even(f64), Uneven { on: f64, across: f64 } }"), "Size { Even(f64), Uneven { on, across } }");
  });
  test("notices another default, and takes only a true start before two dots", () => {
    assert.ok(says("cad.revolve(p: Profile, degrees = 360.0)", "cad.revolve(p: Profile, degrees = 360.0)"));
    assert.ok(!says("cad.revolve(p: Profile, degrees = 180.0)", "cad.revolve(p: Profile, degrees = 360.0)"));
    assert.ok(says("cad.chamfer(s: Solid, ..)", "cad.chamfer(s: Solid, size = 1.0, other = 2.0)"));
    assert.ok(!says("cad.chamfer(s: Mesh, ..)", "cad.chamfer(s: Solid, size = 1.0, other = 2.0)"));
    assert.ok(says("Size { Even(f64), .. }", "Size { Even(f64), Uneven { on, across } }"));
  });
  test("refuses to cut a type or a default, and to leave out what has no default", () => {
    const pick = "solid.pick(places: [V3], smooth: bool = true) -> Chosen", punch = "Options { depth: Option<f64> = .None, side: Side = .Up }";
    assert.ok(says("solid.pick(places: [V3], ..) -> Chosen", pick) && !says("solid.pick(places, ..) -> Chosen", pick) && !says("solid.pick(..) -> Chosen", pick));
    assert.ok(!says("solid.pick(places: [V3], ..)", pick) && !says("solid.pick(places: [V3], smooth: bool = true, ..) -> Chosen", pick));
    assert.ok(says("Options { depth: Option<f64> = .None, .. }", punch) && !says("Options { depth: Option<f64>, .. }", punch));
  });
  test("collects the code between the lines, but not names, nor what is wrong on purpose", () => {
    const page = "`before(it)`\n\n`namespace` and `kit.make([])?`\n- `let w: f64 = 2.0`, `d.length(\"a\", ...)`, `cut_all`, not `for x in [-1.0, 1.0]`\n\n```sh\nnot (this)\n```\n\n`first.clone()`\n\n## Calls\n\n`after(it)`";
    assert.deepEqual(inlineCode(page), ["kit.make([])?", "let w: f64 = 2.0", 'd.length("a"', "first.clone()"]);
  });
  test("collects the names outside of the signatures", () => {
    const page = "`a.plus(b)`\ncad.Turn.by(x) -> Turn  // also `turn_x`, `turn_y`\nprinter.gap(fit: Fit) -> f64  // `.Press` or `.Loose`\n\n`design.part(id, solid)?` takes `print: up` and `bodies: 2`. Also\n`d.angle` and `d.fit`.\n\n`d.later`";
    assert.deepEqual(mentioned(page), { definitions: ["cad.Turn.turn_x", "cad.Turn.turn_y", "kit.Dimensions.angle", "kit.Dimensions.fit", "cad.V3.plus"], options: ["print", "bodies"], fits: ["Press", "Loose"] });
  });
});

describe("the scripts that start a container", () => {
  test("let an interrupt reach the program in it", () => {
    const starts = ["../verify/orca/", "../verify/ladder/", "../scripts/"].flatMap((folder) => {
      const path = fileURLToPath(new URL(folder, import.meta.url));
      return readdirSync(path).filter((name) => name.endsWith(".sh")).flatMap((name) => readFileSync(join(path, name), "utf8").split("\n").filter((line) => /^[^#]*\bdocker run\b/.test(line)).map((line) => `${name}: ${line.trim()}`));
    });
    assert.deepEqual(starts.map((line) => line.split(":")[0]), ["check.sh", "slice.sh"]);
    // the first process of a container ignores signals that it does not handle, so it needs one above it that passes them on
    assert.deepEqual(starts.filter((line) => !line.includes(" --init ")), []);
  });
});

describe("the check of G-code", () => {
  type Square = { feature: string; half: number; height?: number; object?: number };
  /** The layers of an object that a print has in the middle of the bed. Each layer has the height over the last one, and squares full of lines */
  const print = (layers: { top: number; squares: Square[] }[], object = 0, settings = ""): Layer[] => {
    let e = 0, last = 0;
    const all = layers.flatMap(({ top, squares }) => {
      const lines = [";LAYER_CHANGE", `;Z:${top}`, `;HEIGHT:${+(top - last).toFixed(5)}`];
      last = top;
      for (const { feature, half, height = 0.2, object = 0 } of squares) {
        lines.push(`; printing object part, id:9 copy 9 id:${object} copy 0`, `;TYPE:${feature}`, ";WIDTH:0.42", `;HEIGHT:${height}`);
        for (let y = -half + 0.2; y < half; y += 0.4) lines.push(`G1 X${-half + 0.2} Y${y.toFixed(3)} F9000`, `G1 X${half - 0.2} E${++e}`);
        lines.push(`; stop printing object part, id:9 copy 9 id:${object} copy 0`);
      }
      return lines;
    });
    return readObjects([...all, settings].join("\n")).get(object) ?? [];
  };
  /** A square block between two heights */
  const block = (half: number, low: number, high: number) => {
    const p = Array.from({ length: 8 }, (_, i): [number, number, number] => [i & 1 ? half : -half, i & 2 ? half : -half, i & 4 ? high : low]);
    return [[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]].map((t) => t.map((i) => p[i]!));
  };
  const body = (...triangles: ReturnType<typeof block>[]): Placed => ({ name: "part", slot: 1, paint: [], triangles: triangles.flat() });
  const wall = (half: number): Square => ({ feature: "Outer wall", half }), support: Square = { feature: "Support", half: 5, height: 0.3 };
  const tops = [0.2, 0.4, 0.6, 0.8, 1];

  /** What is wrong, where nothing should be worth a note */
  const leftOut = (...given: Parameters<typeof findings>) => { const { problems, notes } = findings(...given); assert.deepEqual(notes, []); return problems; };

  test("draws a line over exactly the places that are half its width from it", () => {
    const [columns, rows, x0, y0] = [240, 200, -1, 2];
    const ends: [number, number][] = [[0.013, 3.021], [9.512, 3.021], [0.013, 10.507], [9.512, 10.507], [0.024, 3.03], [5.021, 11.92], [13, 1]];
    for (const from of ends) for (const to of ends) for (const width of [0.42, 1.3]) {
      if (from === to) continue;
      const cells = new Uint8Array(columns * rows), long = Math.hypot(to[0] - from[0], to[1] - from[1]);
      draw({ cells, columns, rows, x0, y0 }, { from, to, width });
      for (let at = 0; at < cells.length; at++) {
        // cells of 0.05 mm
        const x = x0 + ((at % columns) + 0.5) * 0.05 - from[0], y = y0 + (Math.floor(at / columns) + 0.5) * 0.05 - from[1];
        const part = Math.max(0, Math.min(1, (x * (to[0] - from[0]) + y * (to[1] - from[1])) / long ** 2));
        const beyond = Math.hypot(x - part * (to[0] - from[0]), y - part * (to[1] - from[1])) - width / 2;
        if (Math.abs(beyond) > 1e-9 && (cells[at] === 1) !== beyond < 0) assert.fail(`${from} to ${to}, ${width} wide: wrong ${beyond} from its edge`);
      }
    }
  });
  test("cuts a body at any height, also at a lower one after a higher one", () => {
    // a pyramid 2 mm high and 4 mm wide, on a block 1 mm high
    const foot = block(2, 0, 1), top = [[-2, -2], [2, -2], [2, 2], [-2, 2]].map(([x, y]): [number, number, number] => [x!, y!, 1]);
    const cut = rowsThrough([...foot, ...top.map((p, i): [number, number, number][] => [p, top[(i + 1) % 4]!, [0, 0, 3]])], -2, 80);
    for (const [z, half] of [[0.5, 2], [1.5, 1.5], [2.9, 0.1], [2, 1], [0.1, 2], [2.5, 0.5]] as const) {
      const rows = cut(z, false);
      assert.equal(rows.filter((row) => row.length).length, Math.round(half * 40));
      for (const row of rows) if (row.length) assert.ok(row.length === 2 && Math.abs(row[0]! + half) < 1e-9 && Math.abs(row[1]! - half) < 1e-9, `${row} at ${z}`);
    }
    assert.deepEqual(cut(3.5, false).filter((row) => row.length), []);
  });
  test("leaves out the layers that only supports have", () => {
    const layers = [{ top: 0.2, squares: [support, wall(3)] }, { top: 0.35, squares: [support] }, { top: 0.4, squares: [wall(3)] }, { top: 0.55, squares: [support] }, { top: 0.6, squares: [support, wall(3)] }];
    const read = print(layers);
    assert.deepEqual(read.map(({ top }) => top), [0.2, 0.4, 0.6]);
    assert.deepEqual(leftOut([body(block(3, 0, 0.6))], read), []);
  });
  test("does not take supports for the part that is missing in their place", () => {
    const layers = tops.map((top) => ({ top, squares: [top === 0.6 ? support : wall(3)] }));
    assert.deepEqual(leftOut([body(block(3, 0, 1))], print(layers)), ["part is left out by filament 1 in 1 of 5 layers, first at z = 0.6"]);
  });
  test("finds a lost line in a layer that only has lines over air", () => {
    const sheet = body(block(3, 0.4, 1)), bridge: Square = { feature: "Bridge", half: 3, height: 0.4 }, settings = "; layer_height = 0.2";
    const sheets = (first: Square) => leftOut([sheet], print([0.6, 0.8, 1].map((top) => ({ top, squares: [support, top === 0.6 ? first : wall(3)] })), 0, settings));
    assert.deepEqual(sheets(bridge), []);
    assert.deepEqual(sheets({ ...bridge, half: 1 }), ["part is left out by filament 1 in 1 of 3 layers, first at z = 0.6"]);
    // with nothing but a bridge, the settings tell the height
    assert.deepEqual(print([{ top: 0.6, squares: [bridge] }], 0, settings).map(({ height }) => height), [0.2]);
    assert.deepEqual(print([{ top: 0.6, squares: [bridge] }], 0, "; layer_height = 0.12").map(({ height }) => height), [0.12]);
  });
  test("expects a sheet that ends in the middle of its layer once, and a lower one never", () => {
    const read = print([{ top: 0.2, squares: [wall(3)] }]);
    for (const high of [0.1, 0.1005]) {
      assert.deepEqual(leftOut([body(block(3, 0, high))], read), []);
      assert.deepEqual(leftOut([body(block(5, 0, high))], read), ["part is left out by filament 1 in 1 of 1 layers, first at z = 0.2"]);
    }
    assert.deepEqual(leftOut([body(block(3, 0, 0.09))], read), ["part is too low for a layer"]);
  });
  test("lifts a part onto its raft, and still finds what is missing there", () => {
    const raft = [0.3, 0.6, 0.9].map((top) => ({ top, squares: [support] })), part = body(block(3, 0, 1));
    const read = (lost: number) => print([...raft, ...[1.1, 1.3, 1.5, 1.7, 1.9].map((top) => ({ top, squares: [wall(top === lost ? 1 : 3)] }))]);
    assert.deepEqual(leftOut([part], read(0), true), []);
    assert.deepEqual(leftOut([part], read(1.5), true), ["part is left out by filament 1 in 1 of 5 layers, first at z = 1.5"]);
  });
  test("does not mind that another part has its layers at other heights", () => {
    const plate = (lost: boolean) => print([0.2, 0.3, 0.4, 0.5, 0.6].map((top, i) => ({ top, squares: i % 2 ? [{ ...wall(3), object: 1 }] : lost && i === 2 ? [] : [wall(3)] })));
    assert.deepEqual(leftOut([body(block(3, 0, 0.6))], plate(false)), []);
    assert.deepEqual(leftOut([body(block(3, 0, 0.6))], plate(true)), ["part is left out by filament 1 in 1 of 3 layers, first at z = 0.4"]);
  });
  test("does not mind that another part has thinner layers", () => {
    const plate = print([0.1, 0.2, 0.3, 0.4, 0.5, 0.6].map((top, i) => ({ top, squares: [{ ...wall(3), object: 1, height: 0.1 }, ...(i % 2 ? [wall(3)] : [])] })));
    assert.deepEqual(leftOut([body(block(3, 0, 0.6))], plate), []);
  });
  test("does not take the lines of another part in the same place for its own", () => {
    const plate = tops.map((top) => ({ top, squares: [{ ...wall(3), object: 1 }, ...(top === 0.6 ? [] : [wall(3)])] }));
    assert.deepEqual(leftOut([body(block(3, 0, 1))], print(plate, 1)), []);
    assert.deepEqual(leftOut([body(block(3, 0, 1))], print(plate)), ["part is left out by filament 1 in 1 of 5 layers, first at z = 0.6"]);
  });
  /** A block with a strip along one side, `wide` across, that is not printed in some layers, one along the other side in others, and less than half of the first one in `short` */
  const edge = (wide: number, lost: number[], aslant = false, across: number[] = [], short: number[] = []) => {
    const turn = aslant ? 0.5 : 0, [c, s] = [Math.cos(turn), Math.sin(turn)], spin = ([x, y]: [number, number]): [number, number] => [x * c - y * s, x * s + y * c];
    const part = body(block(3, 0, 1).map((t) => t.map(([x, y, z]): [number, number, number] => [...spin([x, y]), z])));
    const read: Layer[] = tops.map((top) => ({ top, height: 0.2, lines: Array.from({ length: 40 }, (_, i) => -2.95 + i * 0.15).flatMap((y) => {
      const end = lost.includes(top) || (short.includes(top) && y < -0.3) ? 3 - wide : 3, start = across.includes(top) ? wide - 2.9 : -3;
      // a line of 0.2 mm with round ends stops half its width earlier
      return [{ from: spin([start, y]), to: spin([end - 0.1, y]), width: 0.2, height: 0.2, overAir: false, slot: 1 }];
    }) }));
    return findings([part], read);
  };
  const sliver = (heights: string) => [`part has a sliver narrower than a line, which is not printed, in a single layer at z = ${heights}. That is harmless where a rounding or a slope ends, and a loss where a stroke or a rib should be`];
  test("only notes a place that is narrower than a line and missing in a single layer", () => {
    for (const aslant of [false, true]) {
      assert.deepEqual(edge(0.33, [0.6], aslant), { problems: [], notes: sliver("0.6") });
      assert.deepEqual(edge(0.33, [0.2, 0.6, 1], aslant), { problems: [], notes: sliver("0.2, 0.6, 1") });
      // as wide as a line, or in two layers in a row
      assert.deepEqual(edge(0.45, [0.6], aslant), { problems: ["part is left out by filament 1 in 1 of 5 layers, first at z = 0.6"], notes: [] });
      assert.deepEqual(edge(0.33, [0.6, 0.8], aslant), { problems: ["part is left out by filament 1 in 2 of 5 layers, first at z = 0.6"], notes: [] });
      assert.deepEqual(edge(0.33, [0.2, 0.6, 0.8], aslant), { problems: ["part is left out by filament 1 in 2 of 5 layers, first at z = 0.6"], notes: sliver("0.2") });
    }
  });
  test("refuses a narrow place that goes on in the next layer, even if it gets short there", () => {
    for (const aslant of [false, true]) {
      assert.deepEqual(edge(0.33, [0.6], aslant, [], [0.8]), { problems: ["part is left out by filament 1 in 1 of 5 layers, first at z = 0.6"], notes: [] });
      // less than 1 mm² alone does not count, nor does it beside a layer without a place
      assert.deepEqual(edge(0.33, [0.2], aslant, [], [0.8]), { problems: [], notes: sliver("0.2") });
    }
  });
  test("keeps two slanted places in layers above each other apart, unless they touch", () => {
    // lines along x, with a gap 0.25 mm wide that runs up at 45 degrees and crosses the x axis at `offset`
    const half = (0.25 / 2 + 0.21) * Math.SQRT2;
    const slanted = (offsets: Record<string, number>) => findings([body(block(3, 0, 1))], tops.map((top): Layer => ({ top, height: 0.2, lines: Array.from({ length: 60 }, (_, i) => -2.95 + i * 0.1).flatMap((y) => {
      const offset = offsets[top], spans = offset === undefined ? [[-3, 3]] : [[-3, Math.min(3, y - offset - half)], [Math.max(-3, y - offset + half), 3]];
      return spans.filter(([from, to]) => to! - from! >= 0.05).map(([from, to]) => ({ from: [from!, y] as [number, number], to: [to!, y] as [number, number], width: 0.42, height: 0.2, overAir: false, slot: 1 }));
    }) })));
    assert.deepEqual(slanted({ 0.4: 1, 0.6: -1 }), { problems: [], notes: sliver("0.4, 0.6") });
    assert.deepEqual(slanted({ 0.4: 1, 0.6: 0.9 }), { problems: ["part is left out by filament 1 in 2 of 5 layers, first at z = 0.4"], notes: [] });
  });
  test("only notes narrow places that every layer has somewhere else", () => {
    for (const aslant of [false, true]) {
      const { problems, notes } = edge(0.33, [0.2, 0.6, 1], aslant, [0.4, 0.8]);
      assert.deepEqual([problems, notes.length], [[], 1]);
      assert.match(notes[0]!, /in a single layer at z = 0\.2, 0\.4, 0\.6 and 2 more/);
    }
  });
  test("refuses a rib narrower than a line that no layer prints, even if it is one layer high", () => {
    const rib = (high: number) => body(block(3, 0, high).map((t) => t.map(([x, y, z]): [number, number, number] => [x * 0.055, y, z])));
    const beside = (top: number): Layer => ({ top, height: 0.2, lines: [{ from: [5, 0], to: [9, 0], width: 0.42, height: 0.2, overAir: false, slot: 1 }] });
    assert.deepEqual(findings([rib(0.2)], [beside(0.2)]), { problems: ["part is left out by filament 1 in 1 of 1 layers, first at z = 0.2"], notes: [] });
  });
  test("does not take ironing for a layer, nor for the lines below it", () => {
    const ironed = (half: number) => print(tops.map((top) => ({ top, squares: [wall(top === 1 ? half : 3), ...(top === 1 ? [{ feature: "Ironing", half: 3, height: 0.05 }] : [])] })));
    assert.deepEqual(leftOut([body(block(3, 0, 1))], ironed(3)), []);
    assert.deepEqual(leftOut([body(block(3, 0, 1))], ironed(1)), ["part is left out by filament 1 in 1 of 5 layers, first at z = 1"]);
  });
  test("takes the thinnest lines for the height of a layer, as infill can fill two at once", () => {
    const infill: Square = { feature: "Sparse infill", half: 2, height: 0.4 };
    assert.deepEqual(print(tops.map((top) => ({ top, squares: [infill, wall(3)] }))).map(({ height }) => height), tops.map(() => 0.2));
  });
  test("refuses G-code that does not tell what belongs to an object", () => {
    const lines = [";LAYER_CHANGE", ";Z:0.2", ";TYPE:Outer wall", ";WIDTH:0.42", ";HEIGHT:0.2", "G1 X0 Y0", "G1 X5 E1"];
    assert.throws(() => readObjects(lines.join("\n")), /does not tell which object/);
    assert.equal(readObjects(["; printing object a id:3 copy 0", ...lines].join("\n")).get(3)?.[0]?.lines.length, 1);
  });
  test("wants a sheet between the middles of two layers once, in either of them", () => {
    // the foot ends and the sheet starts at 0.5, the middle of the third layer. The sheet ends at 0.7, that of the fourth
    const sheet = (third: number, fourth: number) => leftOut([body(block(2, 0, 0.5), block(5, 0.5, 0.7))], print([0.2, 0.4, 0.6, 0.8].flatMap((top, i) => { const half = [2, 2, third, fourth][i]!; return half ? [{ top, squares: [wall(half)] }] : []; })));
    assert.deepEqual([sheet(5, 0), sheet(2, 5), sheet(5, 5)], [[], [], []]);
    assert.deepEqual(sheet(2, 0), ["part is left out by filament 1 in 1 of 3 layers, first at z = 0.6"]);
  });
  // the middle of the third layer is at 0.5
  const table = body(block(2, 0, 0.5), block(5, 0.5, 1));
  test("lets a face in the middle of a layer count for the slicer or not", () => {
    for (const first of [0.6, 0.8]) assert.deepEqual(leftOut([table], print(tops.map((top) => ({ top, squares: [wall(top >= first ? 5 : 2)] })))), []);
  });
  /** Rows of lines over a part of a sheet that is 20 mm deep */
  const strip = (top: number, from: number, to: number): Layer =>
    ({ top, height: 0.2, lines: Array.from({ length: 50 }, (_, i) => ({ from: [from + 0.2, 0.2 + 0.4 * i], to: [to - 0.2, 0.2 + 0.4 * i], width: 0.42, height: 0.2, overAir: false, slot: 1 })) });
  /** A sheet 20 mm deep whose underside and top each run straight from one height to another */
  const wedge = (long: number, [low, lowEnd]: [number, number], [high, highEnd]: [number, number]) => {
    const p = [low, lowEnd, low, lowEnd, high, highEnd, high, highEnd].map((z, i): [number, number, number] => [i & 1 ? long : 0, i & 2 ? 20 : 0, z]);
    return body([[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]].map((t) => t.map((i) => p[i]!)));
  };
  test("cuts a nearly flat slope where the slicer does", () => {
    // half of the sheet lies above the middle of the first layer, the other half above that of the second
    const ramp = wedge(40, [0, 0.2], [0.2, 0.4]);
    assert.deepEqual(leftOut([ramp], [strip(0.2, 0, 20), strip(0.4, 20, 40)]), []);
    assert.deepEqual(leftOut([ramp], [strip(0.2, 0, 20), strip(0.4, 22, 40)]), ["part is left out by filament 1 in 1 of 2 layers, first at z = 0.4"]);
    // a lip with a level top, which no later layer goes on with, and a shim on the bed
    const lip = wedge(54, [0.7, 0.97], [1, 1]), shim = wedge(60, [0, 0], [0.05, 0.35]);
    assert.deepEqual(leftOut([lip], [strip(0.8, 0, 0.1), strip(1, 0, 40)]), []);
    assert.deepEqual(leftOut([lip], [strip(0.8, 0, 0.1), strip(1, 0, 39)]), ["part is left out by filament 1 in 1 of 1 layers, first at z = 1"]);
    assert.deepEqual(leftOut([shim], [strip(0.2, 10, 60), strip(0.4, 50, 60)]), []);
    assert.deepEqual(leftOut([shim], [strip(0.2, 10, 60), strip(0.4, 51, 60)]), ["part is left out by filament 1 in 1 of 2 layers, first at z = 0.4"]);
  });
  test("tells a level face at the height of the cut from both sides", () => {
    const table = [...block(1, 0, 1), ...block(2, 1, 2)], cut = rowsThrough(table, -2, 80), filled = (over: boolean) => cut(1, over).filter((row) => row.length).length;
    assert.deepEqual([filled(false), filled(true), filled(false)], [40, 80, 40]);
  });
  test("still finds a plate that starts one layer too late", () => {
    const read = print(tops.map((top) => ({ top, squares: [wall(top >= 1 ? 5 : 2)] })));
    assert.deepEqual(leftOut([table], read), ["part is left out by filament 1 in 1 of 5 layers, first at z = 0.8"]);
  });
});

describe("the check of STEP files", () => {
  test("finds a tiny solid that should not be there", async () => {
    const plate = box(10, 10, 10), stl = Buffer.from(await unwrap(exportSTL(plate, { binary: true })).arrayBuffer());
    const problems = async (...shapes: ReturnType<typeof box>[]) =>
      (await compareStep(Buffer.from(unwrap(exportSTEPConfigured(shapes.map((shape) => ({ shape }))))), [stl])).problems;
    assert.deepEqual(await problems(plate), []);
    // it changes volume and area by less than an STL file rounds
    assert.deepEqual(await problems(plate, box(0.001, 0.001, 0.001, { at: [5, 5, 5] })), ["it has 2 solids, expected 1"]);
  });

  test("counts solids that touch one by one", async () => {
    const shapes = [box(10, 10, 10), box(10, 10, 10, { at: [10, 0, 0] })];
    const stls = await Promise.all(shapes.map(async (shape) => Buffer.from(await unwrap(exportSTL(shape, { binary: true })).arrayBuffer())));
    assert.deepEqual((await compareStep(Buffer.from(unwrap(exportSTEPConfigured(shapes.map((shape) => ({ shape }))))), stls)).problems, []);
  });
});
