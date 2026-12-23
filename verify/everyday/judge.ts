// prepares what cannot be measured for a judge: pictures and yes or no questions, without a word about who made the part
// node judge.ts OUT ANSWERS [ANSWERS ...] [--more FOLDER]
// OUT gets a folder with a number for each answer, in a random order, and OUT.key.json says which is which. The judge must not see it
import { randomInt } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { boundsOf, moved } from "../ladder/mesh.ts";
import { STILL, then, type Vec } from "../ladder/vec.ts";
import { draw, type Shown } from "./picture.ts";
import { JUDGE } from "./request.ts";
import { requestsOf } from "./requests/index.ts";
import { meshesIn, readScene, Unreadable, type Scene } from "./scene.ts";
import { at } from "./shapes.ts";

const COLORS: Vec[] = [[95, 150, 215], [240, 160, 70], [120, 185, 110], [205, 110, 160], [150, 130, 210]], GRAY: Vec = [190, 190, 185], RED: Vec = [215, 95, 85];

function picturesOf(scene: Scene, folder: string): void {
  // side by side, as the plates come out of the printer
  let x = 0;
  const bed = scene.plates.flatMap((plate) => {
    const { low, high } = boundsOf(plate.mesh), put = x - low[0];
    x += high[0] - low[0] + 10;
    return plate.parts.map((part): Shown => ({ mesh: at(part.print.triangles, put, -low[1], -low[2]), color: COLORS[scene.parts.indexOf(part) % COLORS.length] }));
  });
  draw(join(folder, "1-as-printed.png"), bed, [0.6, -1, 0.9]);
  const pieces = scene.parts.map((part, i): Shown => ({ mesh: part.body.triangles, color: COLORS[i % COLORS.length] }));
  draw(join(folder, "2-in-use.png"), pieces, [0.7, -1, 0.6]);
  draw(join(folder, "3-in-use-from-behind-and-below.png"), pieces, [-0.7, 1, -0.5]);
  const { low, high } = boundsOf(scene.whole()), within = { low: low.map((v) => v - 25) as Vec, high: high.map((v) => v + 25) as Vec };
  const things = scene.reals.map(({ thing, least, line }): Shown => ({ mesh: moved(least.triangles, line.place), color: thing.fixed ? GRAY : RED, within: thing.fixed ? within : undefined }));
  draw(join(folder, "4-with-the-things.png"), [...pieces, ...things], [0.7, -1, 0.6]);
  // what comes off or opens is shown that way, so that the inside can be seen
  const open = scene.parts.map((part, i): Shown => {
    const { out } = part.line, last = out.reduce((move, step) => then(move, step.at(step.way ? Math.min(1, 60 / step.length) : 1)), STILL);
    return { mesh: moved(part.body.triangles, last), color: COLORS[i % COLORS.length] };
  });
  if (scene.parts.length > 1) draw(join(folder, "5-open.png"), open, [0.7, -1, 0.9]);
}

const args = process.argv.slice(2), more = args.indexOf("--more"), extra = more >= 0 ? args.splice(more, 2)[1] : undefined, [wish, ...folders] = args, out = wish && resolve(wish);
if (!out || !folders.length || args.some((a) => a.startsWith("-")) || (more >= 0 && !extra)) { console.error("usage: node judge.ts OUT ANSWERS [ANSWERS ...] [--more FOLDER]"); process.exit(2); }
if (existsSync(out) && readdirSync(out).length) { console.error(`${out} is not empty`); process.exit(2); }
const requests = await requestsOf(extra), jobs = folders.flatMap((answers) => requests.filter((r) => meshesIn(join(answers, r.id)).length).map((request) => ({ answers, request })));
mkdirSync(out, { recursive: true });
for (let i = jobs.length - 1; i > 0; i--) { const j = randomInt(i + 1); [jobs[i], jobs[j]] = [jobs[j], jobs[i]]; }
const key: Record<string, { answers: string; request: string } | { answers: string; request: string; unreadable: string }> = {};
for (const [i, { answers, request }] of jobs.entries()) {
  const name = String(i + 1).padStart(3, "0"), folder = join(out, name);
  try {
    const scene = readScene(request, join(answers, request.id));
    mkdirSync(folder, { recursive: true });
    picturesOf(scene, folder);
    writeFileSync(join(folder, "questions.txt"), `Somebody asked for this:

${request.ask}

The pictures show the part that they got. Red and gray are the real things around it. Answer each question with yes or no, and one short
reason. Write one line for each, such as "1: no, the lid has no grip".

${[...JUDGE, ...request.judge].map((q, k) => `${k + 1}. ${q}`).join("\n")}
`);
    key[name] = { answers, request: request.id };
  } catch (error) {
    if (!(error instanceof Unreadable)) throw error;
    key[name] = { answers, request: request.id, unreadable: error.message };
  }
}
writeFileSync(`${out}.key.json`, JSON.stringify(key, null, 2));
console.log(`${jobs.length} answers are in ${out}, and ${out}.key.json says which is which`);
