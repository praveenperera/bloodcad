// all requests that a tool can be asked
import { readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { kit, type Kit } from "../kit.ts";
import type { Request } from "../request.ts";
import { boxes } from "./boxes.ts";
import { holders } from "./holders.ts";
import { organizers } from "./organizers.ts";
import { pipes } from "./pipes.ts";
import { replacements } from "./replacements.ts";
import { signs } from "./signs.ts";

export const requests: Request[] = [...holders, ...boxes, ...pipes, ...replacements, ...organizers, ...signs];

/** Calls what every TypeScript file of a folder exports by a name, and puts the lists that come back into one */
export async function listsOf<With, Item>(folder: string, name: string, tools: With): Promise<Item[]> {
  const files = readdirSync(folder).filter((file) => file.endsWith(".ts")).sort(), lists: Item[][] = [];
  for (const file of files) {
    const make = (await import(pathToFileURL(resolve(join(folder, file))).href))[name] as ((tools: With) => Item[]) | undefined;
    if (typeof make !== "function") throw new Error(`${join(folder, file)} exports no function "${name}"`);
    lists.push(make(tools));
  }
  return lists.flat();
}
/** The open requests, or those of another folder. Every file there exports a function `requests`, which gets the kit */
export const requestsOf = async (folder?: string): Promise<Request[]> => (folder === undefined ? requests : listsOf<Kit, Request>(folder, "requests", kit));
