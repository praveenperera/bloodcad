// checks a finished part against the ladder
// node check.ts PART FILE.stl|FOLDER [--full] [--json]
import { check, FULL, QUICK, readDelivery } from "./facts.ts";
import { targetOf } from "./ladder.ts";

const flags = process.argv.slice(2).filter((a) => a.startsWith("--")), [id, path] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const strange = flags.find((f) => f !== "--full" && f !== "--json");
if (!id || !path || strange) {
  console.error(`${strange ? `unknown option ${strange}\n` : ""}usage: node check.ts PART FILE.stl|FOLDER [--full] [--json]`);
  process.exit(2);
}
try {
  const target = targetOf(id);
  const results = check(target, readDelivery(target, path), flags.includes("--full") ? FULL : QUICK);
  const failed = results.filter((r) => !r.ok).length;
  if (flags.includes("--json")) console.log(JSON.stringify({ part: id, ok: failed === 0, facts: results }, null, 2));
  else {
    for (const r of results) console.log(`${r.ok ? "ok  " : "FAIL"} ${r.id}\n       wanted   ${r.wanted}\n       measured ${r.measured}`);
    console.log(failed ? `${failed} of ${results.length} facts failed` : `all ${results.length} facts hold`);
  }
  process.exitCode = failed ? 1 : 0;
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 2;
}
