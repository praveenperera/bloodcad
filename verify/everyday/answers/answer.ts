// answers made by hand, right ones and wrong ones, that show whether the checker judges rightly
// they are made with another kernel than BloodCAD, by the same few calls as the reference models of the ladder
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { writeStl } from "../../ladder/mesh.ts";
import * as models from "../../ladder/models/kit.ts";


/** The pieces as they print, and the text of places.txt */
export type Made = { pieces: Record<string, models.Shape | models.Shape[]>; places: string };
export type Answer<Flaw extends string = string, Shape extends string = string> = {
  request: string;
  /** Without a version it is a good answer */
  make: (version?: Flaw | Shape) => Made;
  /** More good answers with another shape, which have to hold as well */
  shapes?: Record<Shape, string>;
  /** Each wrong answer, with the facts that have to fail, and no others. A star at the end stands for all that start like this */
  flaws: Record<Flaw, { what: string; caughtBy: string[]; /** The slicer has to warn of it too. It says nothing about many ledges, so few have this */ sliced?: true }>;
};
export const answer = <Flaw extends string, Shape extends string = never>(a: Answer<Flaw, Shape>): Answer => a as unknown as Answer;

/** What the answers of another folder are made with */
export const answerKit = { models, answer };
export type AnswerKit = typeof answerKit;

export function writeAnswer(folder: string, { pieces, places }: Made): void {
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  for (const [name, shape] of Object.entries(pieces)) writeStl(join(folder, `${name}.stl`), models.trianglesOf(shape));
  writeFileSync(join(folder, "places.txt"), places);
}
