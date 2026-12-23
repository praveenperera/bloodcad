// writes every request as plain text, each in a folder of its own
// node requests.ts FOLDER [--more FOLDER]
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { requestOf } from "./request.ts";
import { requestsOf } from "./requests/index.ts";

const args = process.argv.slice(2), more = args.indexOf("--more"), extra = more >= 0 ? args.splice(more, 2)[1] : undefined, [folder, rest] = args;
if (!folder || rest || folder.startsWith("-") || (more >= 0 && !extra)) {
  console.error("usage: node requests.ts FOLDER [--more FOLDER]");
  process.exit(2);
}
// old requests or answers in there would mix with the new ones
if (existsSync(folder) && readdirSync(folder).length) {
  console.error(`${folder} is not empty`);
  process.exit(2);
}
const requests = await requestsOf(extra);
for (const request of requests) {
  mkdirSync(join(folder, request.id), { recursive: true });
  writeFileSync(join(folder, request.id, "request.txt"), requestOf(request));
}
console.log(`${requests.length} requests are in ${folder}`);
