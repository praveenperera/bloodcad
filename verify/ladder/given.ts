// writes the files that some requests come with, or with --check compares them
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { writeStl } from "./mesh.ts";
import { block, cut, join, rod, trianglesOf } from "./models/kit.ts";
import { FACE_HOLES, FISH, onFace, TILTED } from "./targets/level7.ts";
import { scale } from "./vec.ts";

const folder = new URL("given/", import.meta.url).pathname;
const [nose, back, high, notch, low, under] = FISH.map((p) => p.join(" "));
const fish = `<svg xmlns="http://www.w3.org/2000/svg" width="24mm" height="16mm" viewBox="0 0 24 16">
  <path fill-rule="evenodd" d="M ${nose} A 10 10 0 0 1 ${back} L ${high} L ${notch} L ${low} L ${under} A 10 10 0 0 1 ${nose} Z M 4.4 7 A 1.1 1.1 0 0 1 6.6 7 A 1.1 1.1 0 0 1 4.4 7 Z"/>
</svg>
`;

/** A block with a round boss that leans. Nothing but the boss matters to the holder */
const machine = () => {
  const into = scale(TILTED.n, -1), solid = join(block([-45, -40, 0], [45, 40, 28]), rod(32, 31, TILTED.middle, into));
  return cut(solid, rod(6, 5, TILTED.middle, into), ...FACE_HOLES.map((a) => rod(1.65, 10, onFace(26, a, 0), into)));
};

if (process.argv.includes("--check")) {
  if (readFileSync(`${folder}fish.svg`, "utf8") !== fish) { console.error("given/fish.svg is out of date, run node given.ts"); process.exitCode = 1; }
  const written = readFileSync(`${folder}machine.stl`), path = new URL("../../out/ladder/", import.meta.url).pathname;
  mkdirSync(path, { recursive: true });
  writeStl(`${path}machine.stl`, trianglesOf(machine()));
  if (!written.equals(readFileSync(`${path}machine.stl`))) { console.error("given/machine.stl is out of date, run node given.ts"); process.exitCode = 1; }
} else {
  writeFileSync(`${folder}fish.svg`, fish);
  writeStl(`${folder}machine.stl`, trianglesOf(machine()));
}
