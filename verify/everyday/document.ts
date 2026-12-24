// writes docs/everyday.md from the open requests, or with --check compares it
import { readFileSync, writeFileSync } from "node:fs";
import { JUDGE, type Request, type Rule } from "./request.ts";
import { requests } from "./requests/index.ts";

const asks = (rule: Rule): string => {
  switch (rule.kind) {
    case "held": return `\`${rule.what}\` moves by at most ${rule.most} mm, whichever of ${rule.ways.length} ways its weight pulls`;
    case "mounted": return `the part with all that is in it moves by at most ${rule.most} mm on the ${rule.on.join(" and the ")}`;
    case "opens": return `\`${rule.piece}\` ${rule.degrees ? `swings open by ${rule.degrees}° or more` : "comes off"}${rule.snap ? `, and snaps over at most ${rule.snap} mm` : ""}`;
    case "shut": return `\`${rule.piece}\` moves by at most ${rule.most} mm whichever way is down, or fits tightly`;
    case "joined": return `\`${rule.piece}\` stays on its hinge when it is open`;
    case "stands": return `it can be tilted by ${rule.degrees}°${rule.with.length ? ` with ${rule.with.join(" and ")} in it` : ""} before it falls over`;
    case "carries": return `every straight cut between \`${rule.thing}\` and what holds the part is strong enough for ${rule.newtons} N`;
    case "own": return rule.wanted;
  }
};
const describe = (r: Request) => `### ${r.title}

\`${r.id}\`${r.after ? `, goes on from \`${r.after}\`` : ""}

> ${r.ask}

${r.rules.map((rule) => `- **${rule.id}**: ${asks(rule)}. ${rule.why[0].toUpperCase()}${rule.why.slice(1)}`).join("\n")}

For the judge: ${r.judge.join(" ")}
`;

const path = new URL("../../docs/everyday.md", import.meta.url).pathname, START = "<!-- requests: written by verify/everyday/document.ts -->\n";
const page = readFileSync(path, "utf8"), head = page.slice(0, page.indexOf(START) + START.length);
if (!page.includes(START)) throw new Error(`docs/everyday.md has no line ${START.trim()}`);
const text = `${head}\n## Questions for the judge about every part\n\n${JUDGE.map((q) => `- ${q}`).join("\n")}\n\n## The open requests\n\n${requests.map(describe).join("\n")}`;
if (!process.argv.includes("--check")) writeFileSync(path, text);
else if (page !== text) { console.error("docs/everyday.md is out of date, so run verify/everyday/document.ts"); process.exitCode = 1; }
