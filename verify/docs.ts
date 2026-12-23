// finds every Blood example of the guides in a file that the compiler builds, so that no guide shows a call that is gone
import { readdirSync, readFileSync } from "node:fs";

// scripts/test.sh compares joints.md with tests of its own, and parity.md shows pieces of verify/cases to contributors
const ELSEWHERE = ["docs/joints.md", "docs/parity.md"];
const PAGES = ["README.md", ...readdirSync("docs").filter(name => name.endsWith(".md")).map(name => `docs/${name}`)].filter(path => !ELSEWHERE.includes(path));
const TESTS = "verify/docs";
// complete programs of the guides
// (scripts/test-guide.sh builds the one in start.md, with the test from working.md, by doing what the pages say)
const PROGRAMS = ["models/starter/main.blood", "models/nameplate/main.blood", "models/crank/main.blood", "models/sensorbox/main.blood", "print/example/main.blood"];

/** The lines that count: how far an example is indented and its blank lines do not */
export function linesOf(text: string): string[] {
  return text.split("\n").map(line => line.trim()).filter(line => line !== "");
}

/** The Blood examples of a page, each with the line that it starts at */
export function examplesOf(page: string): { line: number; text: string }[] {
  const found: { line: number; text: string }[] = [];
  let open: { line: number; lines: string[]; blood: boolean } | undefined;
  for (const [i, line] of page.split("\n").entries()) {
    if (!line.trimStart().startsWith("```")) open?.lines.push(line);
    else if (open === undefined) open = { line: i + 1, lines: [], blood: line.trim() === "```blood" };
    else {
      if (open.blood) found.push({ line: open.line, text: open.lines.join("\n") });
      open = undefined;
    }
  }
  if (open !== undefined) throw new Error(`the block that starts at line ${open.line} has no end`);
  return found;
}

/** Whether the lines of an example follow one another in a file */
export function shows(file: string[], example: string[]): boolean {
  if (example.length === 0) return false;
  return file.some((_, at) => example.every((line, i) => file[at + i] === line));
}

/** The lines at which the examples start that no file has */
export function missing(page: string, files: string[][]): number[] {
  return examplesOf(page).filter(({ text }) => {
    // the namespace is the only line of a program that another package cannot repeat
    const lines = linesOf(text).filter(line => !line.startsWith("namespace "));
    return !files.some(file => shows(file, lines));
  }).map(({ line }) => line);
}

/** A page without the program that its own commands build, and the test of that program */
function withoutProgram(page: string): string {
  return page.replace(/```blood\n(?= *(namespace |test "))/g, "```\n");
}

if (import.meta.main) {
  const tests = readdirSync(TESTS).filter(name => name.endsWith("_tests.blood")).map(name => `${TESTS}/${name}`);
  const files = [...PROGRAMS, ...tests].map(path => linesOf(readFileSync(path, "utf8")));
  let shown = 0;
  const problems: string[] = [];
  for (const path of PAGES) {
    const text = readFileSync(path, "utf8");
    const page = ["docs/start.md", "docs/working.md"].includes(path) ? withoutProgram(text) : text;
    shown += examplesOf(page).length;
    problems.push(...missing(page, files).map(line => `${path}:${line}: no file builds this example. Put it into a test in ${TESTS}`));
  }
  if (problems.length > 0) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log(`ok: ${shown} examples of the guides are built`);
}
