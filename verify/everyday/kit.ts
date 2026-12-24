// what the requests of another folder are made with. They get it handed over, so that the folder can lie anywhere
import * as mesh from "../ladder/mesh.ts";
import * as vec from "../ladder/vec.ts";
import * as hold from "./hold.ts";
import * as shapes from "./shapes.ts";
import * as things from "./things.ts";

export const kit = { shapes, things, hold, vec, mesh };
export type Kit = typeof kit;
