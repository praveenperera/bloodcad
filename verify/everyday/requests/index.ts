// all requests that a tool can be asked
import { readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { Request } from "../request.ts";
import { boxes } from "./boxes.ts";
import { holders } from "./holders.ts";
import { pipes } from "./pipes.ts";

export const requests: Request[] = [...holders, ...boxes, ...pipes];

/** The open requests, or those of another folder, where every file has a list named `requests` */
export async function requestsOf(folder?: string): Promise<Request[]> {
  if (folder === undefined) return requests;
  const files = readdirSync(folder).filter((name) => name.endsWith(".ts")).sort();
  return (await Promise.all(files.map((name) => import(pathToFileURL(resolve(join(folder, name))).href)))).flatMap((module) => (module.requests as Request[] | undefined) ?? []);
}
