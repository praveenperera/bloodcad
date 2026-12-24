// slices the plates of an answer with OrcaSlicer, by the same check that BloodCAD uses for its own files
import { execFile } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { boundsOf, type Triangles } from "../ladder/mesh.ts";
import type { Mesh, Point } from "../threemf.ts";
import { move, writePortable } from "../orca/write.ts";
import type { Outcome, Scene } from "./scene.ts";

/** Joins equal corners, which a slicer needs to see that a mesh is closed */
function meshOf(triangles: Triangles): Mesh {
  const ids = new Map<string, number>(), points: Point[] = [], corners: number[] = [];
  for (let i = 0; i < triangles.length; i += 3) {
    const p: Point = [triangles[i], triangles[i + 1], triangles[i + 2]], key = p.join();
    let id = ids.get(key);
    if (id === undefined) { id = points.length; ids.set(key, id); points.push(p); }
    corners.push(id);
  }
  return { points, triangles: Array.from({ length: corners.length / 3 }, (_, i): Point => [corners[3 * i], corners[3 * i + 1], corners[3 * i + 2]]) };
}

/** Slices each plate in the middle of the bed, and turns what OrcaSlicer says into facts */
export async function sliceOf({ plates }: Scene): Promise<Outcome[]> {
  const folder = mkdtempSync(join(tmpdir(), "everyday-"));
  try {
    const files = plates.map((plate, i) => {
      const { low, high } = boundsOf(plate.mesh), path = join(folder, `plate-${i + 1}.3mf`), transform = move(128 - (low[0] + high[0]) / 2, 128 - (low[1] + high[1]) / 2, -low[2]);
      const bodies = plate.parts.map((p) => ({ name: p.name, mesh: meshOf(p.print.triangles) }));
      writePortable(path, [bodies.length === 1 ? { name: bodies[0].name, transform, mesh: bodies[0].mesh } : { name: "plate", transform, bodies }]);
      return path;
    });
    const said = await new Promise<string>((done, fail) => execFile("blood", ["run", "orca.main", "--", "check", ...files], { cwd: new URL("../..", import.meta.url), maxBuffer: 1 << 26, timeout: 15 * 60_000 }, (error, stdout, stderr) =>
      // it ends with 1 if a file has a problem, and then says so in its lines
      /^(ok|FAIL) /m.test(stdout) ? done(stdout) : fail(new Error(`OrcaSlicer could not be started, so use --no-slice, or load scripts/env.sh and install Docker: ${stderr.trim().slice(-300) || error?.message}`))));
    const lines = said.split("\n"), missing = plates.filter((_, i) => !lines.some((line) => /^(ok|FAIL) /.test(line) && line.includes(`plate-${i + 1}.3mf`)));
    // it may have been stopped halfway, and what it did not get to is not good
    if (missing.length) throw new Error(`OrcaSlicer stopped before it said anything about ${missing.map((p) => p.name).join(", ")}`);
    return plates.map((plate, i) => {
      const own = lines.flatMap((line, at) => {
        if (!line.includes(`plate-${i + 1}.3mf`) || !/^(FAIL|note)/.test(line)) return [];
        const more = lines.slice(at + 1), end = more.findIndex((l) => !l.startsWith("       "));
        return line.startsWith("FAIL") ? more.slice(0, end < 0 ? undefined : end).map((l) => l.trim()) : [line.replace(/^note [^:]*: /, "")];
      });
      return { id: `slice: ${plate.name}`, ok: own.length === 0, wanted: "OrcaSlicer slices it, prints every body and warns of nothing", measured: own.join("; ") || "no warning" };
    });
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}
