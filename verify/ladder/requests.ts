// writes every request as plain text, each in a folder of its own with the files that it comes with
// node requests.ts FOLDER
import { copyFileSync, existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { targets } from "./ladder.ts";
import { requestOf } from "./request.ts";

const [folder, more] = process.argv.slice(2);
if (!folder || more || folder.startsWith("-")) {
  console.error("usage: node requests.ts FOLDER");
  process.exit(2);
}
// old requests or solutions in there would mix with the new ones
if (existsSync(folder) && readdirSync(folder).length) {
  console.error(`${folder} is not empty`);
  process.exit(2);
}
for (const target of targets) {
  const own = join(folder, target.id);
  mkdirSync(own, { recursive: true });
  writeFileSync(join(own, "request.txt"), requestOf(target));
  for (const { file } of target.given ?? []) copyFileSync(new URL(`given/${file}`, import.meta.url), join(own, file));
}
console.log(`${targets.length} requests are in ${folder}`);
