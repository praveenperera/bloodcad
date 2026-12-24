// asks scripts/guide.sh for every topic that a page, a message or the source names, and checks that each answer is found and
// short, also in a copy that has not built its program yet. Compares the tables of facts with their source. Checks the links of all
// pages, and how much a page tells its reader to read before the first model
import { execFile } from "node:child_process";
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, normalize } from "node:path";
import { promisify } from "node:util";

/** The same limit as MOST in guide/answer.blood */
const MOST = 6_000;
/** The same limit as ALL there, for the answers of one command */
const ALL = 12_000;
/** What an agent reads before it writes its first model. More text here costs every part, so it has to push something else out */
const ENTRY = { "AGENTS.md": 600, "docs/agents.md": 3_000, "docs/quick.md": 12_000 };
/** These describe parts to make and how they are judged, and are no guide. The same as in guide/main.blood */
const TESTS = ["ladder.md", "everyday.md", "open-test.md"];
const PAGES = ["AGENTS.md", "README.md", "skills/bloodcad/SKILL.md", ...readdirSync("docs").filter(name => name.endsWith(".md") && !TESTS.includes(name)).map(name => `docs/${name}`)];

/** The headings of a page as GitHub names them */
export function anchorsOf(page: string): Set<string> {
  const found = new Set<string>();
  for (const [, title = ""] of withoutCode(page).matchAll(/^#+ (.*)$/gm)) {
    const name = title.toLowerCase().replace(/[^a-z0-9 _-]/g, "").replace(/ /g, "-");
    // GitHub adds a number to the second one, and the command could not tell them apart
    if (found.has(name)) throw new Error(`two headings give the anchor ${name}`);
    found.add(name);
  }
  return found;
}

/** A page with empty lines in place of its blocks of code */
export function withoutCode(page: string): string {
  let open = false;
  return page.split("\n").map(line => {
    const fence = line.trimStart().startsWith("```");
    if (fence) open = !open;
    return open || fence ? "" : line;
  }).join("\n");
}

/** The links of a page to files of the repository, without those to the web */
export function linksOf(page: string): string[] {
  return [...withoutCode(page).matchAll(/\]\(([^)\s]+)\)/g)].map(([, to = ""]) => to).filter(to => !/^[a-z]+:/.test(to));
}

/** The words after each call of the command in a text, as a shell reads them */
export function askedIn(text: string): string[][] {
  const calls = [...text.matchAll(/(?:scripts\/guide\.sh|bloodcad\.sh guide) +((?:'[^'\n]+'|[A-Za-z][\w.#-]*)(?: (?:'[^'\n]+'|[A-Za-z][\w.#-]*))*)/g)];
  return calls.map(([, words = ""]) => [...words.matchAll(/'([^']+)'|(\S+)/g)].map(([, quoted, bare]) => quoted ?? bare ?? ""));
}

/** The public fields of the structs in a source and the cases of its enums, such as `PartOptions.brim` */
export function fieldsOf(source: string): string[] {
  return [...source.matchAll(/^(?:@derive\([^)]*\)\s*)?pub (?:struct|enum) (\w+)[^{\n]*\{(?:([^\n]*)\}$|\n(.*?)^\})/gms)].flatMap(([, type, line, lines]) => {
    const names: string[] = [];
    let depth = 0;
    let item = "";
    const end = () => {
      const name = /^\s*(?:pub )?(\w+)/.exec(item)?.[1];
      if (name !== undefined && name !== "priv") names.push(`${type}.${name}`);
      item = "";
    };
    for (const c of (line ?? lines ?? "").replace(/\/\/.*$/gm, "")) {
      if ("({[<".includes(c)) depth++;
      if (")}]>".includes(c)) depth--;
      if ((c === "," || c === "\n") && depth === 0) end();
      else item += c;
    }
    end();
    return names;
  });
}

/** Where the tables of docs/facts.md differ from what `check facts --kinds` prints out of its source */
export function differingFacts(page: string, source: string): string[] {
  const rows = (text: string) => [...text.matchAll(/^\| `.*\|$/gm)].map(([row]) => row);
  const lines = [...source.matchAll(/^ +kind\("[^"]*", "([^"]*)", "([^"]*)", "[^"]*", "([^"]*)"\),$/gm)].map(([, form, about, example]) => `| \`${form}\` | ${about} | \`${example}\` |`);
  const printed = [...lines, ...rows(source)];
  const shown = rows(page.slice(page.indexOf("| Line |"), page.indexOf("## Tolerances")));
  if (lines.length < 20 || printed.length < 30 || shown.length < 30) throw new Error(`this check finds only ${lines.length} kinds of facts, ${printed.length} rows in the source and ${shown.length} in the guide`);
  return [
    ...printed.filter(row => !shown.includes(row)).map(row => `docs/facts.md lacks this row of check/facts_kinds.blood: ${row}`),
    ...shown.filter(row => !printed.includes(row)).map(row => `check/facts_kinds.blood lacks this row of docs/facts.md: ${row}`),
  ];
}

interface Answer { size: number; topic: string; first: string }
/** The size and the first line of the answer to each topic */
async function ask(topics: string[]): Promise<Answer[]> {
  const { stdout } = await promisify(execFile)("scripts/guide.sh", ["--sizes", ...topics], { maxBuffer: 1 << 26 });
  return stdout.trimEnd().split("\n").map(line => {
    const [size = "", topic = "", first = ""] = line.split("\t");
    return { size: Number(size), topic, first };
  });
}
/** What a command prints, with its exit status */
async function told(command: string, words: string[], folder = "."): Promise<{ status: number; text: string; trouble: string }> {
  try {
    const { stdout, stderr } = await promisify(execFile)(command, words, { cwd: folder });
    return { status: 0, text: stdout, trouble: stderr };
  } catch (error) {
    const { code, stdout, stderr } = error as { code: number; stdout: string; stderr: string };
    return { status: code, text: stdout, trouble: stderr };
  }
}
const run = (words: string[]) => told("scripts/guide.sh", words);

/** What is wrong when the command has to build its program by itself, in a copy of the repository with a design that has an error */
async function firstUse(): Promise<string[]> {
  const copy = mkdtempSync(join(tmpdir(), "guide-"));
  try {
    const files = (await promisify(execFile)("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { maxBuffer: 1 << 26 })).stdout;
    for (const file of files.split("\0")) if (file !== "" && existsSync(file)) cpSync(file, join(copy, file));
    mkdirSync(join(copy, "models/broken"));
    writeFileSync(join(copy, "models/broken/package.blood"), "nonsense {\n");
    const problems: string[] = [];
    const ask = (words: string[]) => told("scripts/guide.sh", words, copy);
    const expect = (holds: boolean, what: string, found: unknown) => { if (!holds) problems.push(`in a new copy, ${what}: ${JSON.stringify(found)}`); };

    const broken = await told("sh", ["-c", ". scripts/env.sh; blood check models/broken"], copy);
    expect(broken.status !== 0, "the broken design is no error", broken);
    for (const said of await Promise.all([1, 2, 3].map(() => ask(["cad.fillet"])))) {
      expect(said.status === 0 && said.text.startsWith("cad.fillet(s: Solid") && said.trouble === "", "three calls at once do not all get the answer alone", said);
    }
    // somebody may have put BloodCAD into a folder of a workspace
    const name = `${basename(copy)}/scripts/guide.sh`;
    const outside = await told(name, ["cad.fillet"], dirname(copy));
    expect(outside.text.includes(`\nIn the guides: ${name} features`), "the answer names another command than the one that was called", outside);

    const built = () => { const { ino, mtimeMs } = statSync(join(copy, "build/guide/guide")); return `${ino} ${mtimeMs}`; };
    const before = built();
    await ask(["cad.shell"]);
    expect(built() === before, "the program is built again without a change", before);
    const source = join(copy, "guide/answer.blood");
    writeFileSync(source, readFileSync(source, "utf8").replaceAll("Nothing about", "No word about"));
    const changed = await ask(["qqqq"]);
    expect(changed.status === 1 && changed.text.startsWith('No word about "qqqq"'), "a change of the source does not count", changed);
    appendFileSync(source, "nonsense {\n");
    const failed = await ask(["cad.fillet"]);
    expect(failed.status === 2 && failed.text === "" && failed.trouble.includes("could not build the lookup"), "a source with an error does not stop it", failed);
    return problems;
  } finally {
    rmSync(copy, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const problems = await firstUse();
  const pages = new Map(PAGES.map(path => [path, readFileSync(path, "utf8")]));

  for (const [path, most] of Object.entries(ENTRY)) {
    const size = Buffer.byteLength(pages.get(path)!);
    if (size > most) problems.push(`${path} has ${size} bytes, more than ${most}. Move something to a page that is opened only when needed`);
  }
  // both entries have to lead to the page with the model
  for (const [path, to] of [["AGENTS.md", "docs/agents.md"], ["README.md", "docs/agents.md"], ["docs/agents.md", "quick.md"]] as const) {
    if (!linksOf(pages.get(path)!).includes(to)) problems.push(`${path} does not lead to ${to}`);
  }

  let links = 0;
  const sections: string[] = [];
  for (const [path, text] of pages) {
    const own = anchorsOf(text);
    if (path.startsWith("docs/")) sections.push(...[...own].slice(1).map(name => `${path.slice(5)}#${name}`), path.slice(5));
    for (const link of linksOf(text)) {
      links++;
      const [file = "", anchor] = link.split("#");
      const to = file === "" ? path : normalize(join(dirname(path), file));
      if (!existsSync(to)) problems.push(`${path}: ${link} leads to no file`);
      else if (anchor !== undefined && !(pages.has(to) ? anchorsOf(pages.get(to)!) : own).has(anchor)) problems.push(`${path}: ${link} leads to no heading`);
    }
  }

  const named = (file: string, pattern: RegExp) => [...readFileSync(file, "utf8").matchAll(pattern)].map(([, name = ""]) => name);
  const sources = (folder: string) => readdirSync(folder).filter(name => name.endsWith(".blood") && !name.endsWith("_tests.blood")).map(name => `${folder}/${name}`);
  // every public name, as the command has to find it by its full name
  const calls = ["cad", "kit"].flatMap(folder => sources(folder).flatMap(file => named(file, /^(?:@derive\([^)]*\) )?pub (?:fn|struct|enum) ([A-Za-z0-9_.]+)/gm).map(name => `${folder}.${name}`)));
  // every field and case, with its type and alone
  const fields = ["cad", "kit", "files", "print", "view", "step"].flatMap(folder => sources(folder).flatMap(file => fieldsOf(readFileSync(file, "utf8")).map(name => `${folder}.${name}`))).filter(name => !/(?:Error|Fault|Failure)\./.test(name));
  const options = [...new Set(fields.map(name => name.split(".")[2]!))].filter(name => name.includes("_"));
  // every kind of every error, and every check of a model, as a message names them. The one about a latch never fails
  const errors = ["cad", "kit", "files", "print", "view", "step"].flatMap(folder => sources(folder).flatMap(file => [...readFileSync(file, "utf8").matchAll(/^(?:@derive\([^)]*\) )?pub enum (\w+(?:Error|Fault|Failure)) \{\n(.*?)^\}/gms)].flatMap(([, type, body = ""]) => [...body.matchAll(/^    ([A-Z]\w*)/gm)].map(([, kind]) => `${folder}.${type}.${kind}`))));
  const checks = named("kit/judge.blood", /^        \.\w+ => "([a-z-]+)"$/gm).filter(kind => kind !== "latch").map(kind => `FAIL ${kind} lid: 3 mm (must be 0)`);
  const texts = [...pages.values(), readFileSync("scripts/project.sh", "utf8")];
  const written = texts.flatMap(askedIn);
  if (calls.length < 900 || fields.length < 1200 || options.length < 100 || errors.length < 100 || checks.length < 20 || written.length < 10 || sections.length < 200) {
    throw new Error(`this check no longer finds its topics: ${calls.length} calls, ${fields.length} fields, ${options.length} options, ${errors.length} errors, ${checks.length} checks, ${written.length} commands and ${sections.length} sections`);
  }

  const facts = readFileSync("check/facts_kinds.blood", "utf8");
  problems.push(...differingFacts(pages.get("docs/facts.md")!, facts));
  const kinds = [...facts.matchAll(/^ +kind\("([a-z]+)"/gm)].map(([, kind = ""]) => `facts ${kind}`);
  if (kinds.length < 20) throw new Error(`this check finds only ${kinds.length} kinds of facts`);
  const topics = [...sections, ...calls, ...fields, ...options, ...errors, ...checks, ...kinds];
  const answers = await ask(topics);
  if (answers.length !== topics.length) throw new Error("some topics have no line in the test of the command");
  for (const { size, topic, first } of answers) {
    if (size === 0) problems.push(`no answer for ${topic}`);
    if (size > MOST) problems.push(`${size} bytes for ${topic}, more than ${MOST}`);
    // an answer about something else would be worse than none
    const right = topic.startsWith("facts ") ? first.startsWith(`\`${topic.slice(6)} `) : topic.includes(".md") ? first === `(${topic})` : topic.startsWith("FAIL") ? new RegExp(`(FAIL|WARN) ${topic.split(" ")[1]}[ \`]`).test(first) : first.includes(topic);
    if (size > 0 && !right) problems.push(`the answer for ${topic} starts with ${first}`);
  }
  // the commands that pages and messages show, as they stand there, and what the command does by itself
  for (const words of written.filter(words => !words.includes("WORDS"))) {
    const { status, text } = await run(words);
    if (status !== 0 || text === "") problems.push(`scripts/guide.sh ${words.join(" ")} finds nothing`);
    if (text.length > ALL) problems.push(`${text.length} bytes for ${words.join(" ")}`);
  }
  const all = await run([]);
  if (all.status !== 0 || all.text.length > MOST || !all.text.includes("models.md#fits")) problems.push("without words, the command does not list all tasks within its limit");
  // what does not fit is named in one command, and the short answers behind it still come
  const many = await run(["models.md#fits", "models.md#parts", "models.md#test", "models.md#dimensions", "FeatureError.TooLarge"]);
  if (many.text.length > ALL || !many.text.includes("(models.md#fits)") || !/^There was no room for these, so ask again: .* models\.md#dimensions\b/m.test(many.text)) problems.push(`several long answers at once give: ${many.text.slice(-300)}`);
  // messages as the compiler prints them, with other types, names and numbers than the table has
  for (const [message, advice] of [
    ["rejected dot_call: no method `.push` on `[f64; 2]` (lid.Build)", "An array literal has fixed length"], ["no method `.hollowed` on `cad.Solid`", "scripts/guide.sh cad.Solid"],
    ["`grown` takes argument 2 by `mut`, but this argument is `view`; the callee writes it", "wants `mut`"], ["no method `.min` on `u64`", "std.num.min"],
    ["expected 3 arguments, got 4: match the signature — every parameter with no default is required", "one is too many"], ["expected 1 argument, got 3: match the signature", "one is too many"],
    ["rejected unbound_name: w is not bound; did you mean cad.W?", "no such name"], ["rejected unbound_name: println (lid/main.blood)", "eprintln"],
    ["`cad.InspectError` is not handled here — add `cad.InspectError` to this function's `fails { ... }` clause", "after `fails`"], ["`try` wraps exactly one failure into a `Result<T, E>` and this call names 2", "by name"],
    ["error: expected exactly one build entry: models/lid/main.blood", "blood build lid.main"], ["trailing brace closure cannot be written unparenthesized in a condition", "parentheses"], ["the operand of `?` is a call that can fail", "leave out the `?`"], ["a step gave no shape: cad.FeatureError.NoExactWall { why: WallTrouble.Uneven { x: 31.7, y: 28.2, z: 118.9, by: -0.3 }, instead: cad.any_shell(part, open, 2.78) }", "Use that one"],
    ["the round corners: it gave no shape: cad.FeatureError.NoEdgeRoom { x: 60.0, y: 0.0, z: 12.5, why: the rounds or chamfers of two edges meet there, largest: radius 30.0 }", "is what to write instead"],
    ["pin and arm are one because of a press fit or `joins`, and yet they move against each other", "Give both parts the same moves"]] as const) {
    const { text } = await run([message]);
    if (!text.includes(advice)) problems.push(`the advice for ${message} is not found: ${text.slice(0, 200)}`);
  }
  // an error that holds its cause, in both ways to write it. Advice for another cause would be wrong
  for (const [message, advice, wrong] of [
    ["a step gave no shape: cad.FeatureError.Shape { 0: ShapeError.Folded }", "out of order", "any_shell"], ["FeatureError.Shape(.Folded)", "out of order", "any_shell"],
    ["cad.FeatureError.Shape { 0: ShapeError.InsideOut }", "thicken", "out of order"], ["FeatureError.Shape(InsideOut)", "thicken", "out of order"], ["FeatureError.Shape", "refused", "any_shell"],
  ] as const) {
    const { text } = await run([message]);
    if (!text.includes(advice) || text.includes(wrong)) problems.push(`the answer for ${message} is about another cause: ${text.slice(0, 300)}`);
  }
  // a word or a few are a task, and neither a piece of a message nor a call that no model needs
  for (const [word, section] of [["check at both ends", "(models.md#the-ends-of-the-ranges)"], ["spool holder", "(recipes.md#a-holder-for-a-spool-or-a-roll-on-a-rod)"], ["folder beside a clone", "(start.md"], ["tolerance", "cad.Tolerance"], ["supports", "models.md#supports-and-a-brim"], ["brim", "models.md#supports-and-a-brim"]] as const) {
    const { text } = await run([word]);
    if (!text.includes(section)) problems.push(`${word} does not lead to ${section}: ${text.slice(0, 300)}`);
  }
  const page = await run(["STEP"]);
  if (!page.text.startsWith("(step.md)")) problems.push(`the name of a page does not lead to it: ${page.text.slice(0, 200)}`);
  // what an agent looks up while it writes: an option, a name that several types have, and one from another program
  for (const [word, start] of [["most_reach", "kit.PartOptions.most_reach: Option<f64> = .None\n  The farthest"], ["most_reech", 'Nothing about "most_reech". The nearest name is most_reach:\nkit.PartOptions.most_reach'],
    ["min_wall", 'Nothing about "min_wall". The nearest names:\n  scripts/guide.sh cad.PrintRules.least_wall '], ["radius", "N types have `radius`:\n  cad.DrillOptions.radius: f64\n"]] as const) {
    const { text } = await run([word]);
    // how many types have a name changes with each new one
    if (!text.replace(/^\d+ types/, "N types").startsWith(start) || text.length > MOST) problems.push(`${word} gives another answer: ${text.slice(0, 300)}`);
  }
  // the start of a word is no name, and a type without a field says so. An error of another package has its own meaning
  for (const [word, status, start] of [["widt", 1, 'Nothing about "widt". The nearest name is width:\n'], ["bde", 1, 'Nothing about "bde". The nearest name is bed:\n'],
    ["cad.DrillOptions.most_reach", 0, "cad.DrillOptions has no `most_reach`. One type has it:\nkit.PartOptions.most_reach: "], ["view.MeshError.InsideOut", 0, "view.MeshError.InsideOut\n  A surface that encloses no volume"]] as const) {
    const found = await run([word]);
    if (found.status !== status || !found.text.startsWith(start)) problems.push(`${word} gives another answer: ${found.text.slice(0, 300)}`);
  }
  const none = await run(["cad.filet"]);
  if (none.status !== 1 || !none.text.startsWith("Nothing about") || !none.text.includes("cad.fillet")) problems.push(`a name with a mistake does not lead to the right one: ${none.text}`);

  if (problems.length > 0) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log(`ok: ${links} links lead somewhere, and the guide answers ${topics.length} topics within ${MOST} bytes, also from a first call beside a design with an error`);
}
