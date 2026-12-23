// checks a finished part against the ladder
// node check.ts PART FILE.stl|FILE.3mf|FOLDER [--full] [--json]
import { check, FULL, QUICK, readDelivery, type Outcome } from "./facts.ts";
import { targetOf } from "./ladder.ts";
import { isMain } from "./main.ts";
import type { Joining } from "./mesh.ts";

/** What --json prints about a part that could be read, and about one that could not or that is too broken to measure */
export type Report = { part: string } & ({ facts: Outcome[]; joined: Record<string, Joining> } | { unreadable: string });

/** Says that corners were joined, so that nobody has to wonder why a slicer sees gaps in the same file */
export const joinedText = (joined: Record<string, Joining>): string[] =>
  Object.entries(joined).map(([file, { corners, most }]) => `joined ${corners} corner${corners === 1 ? "" : "s"} of ${file} that rounding to 32 bits had split, at most ${most.toExponential(1)} mm apart`);

if (isMain(import.meta.url)) {
  const flags = process.argv.slice(2).filter((a) => a.startsWith("--")), [id, path, more] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
  const strange = flags.find((f) => f !== "--full" && f !== "--json");
  if (!id || !path || more || strange) {
    console.error(`${strange ? `unknown option ${strange}\n` : ""}usage: node check.ts PART FILE.stl|FILE.3mf|FOLDER [--full] [--json]`);
    process.exit(2);
  }
  const json = flags.includes("--json");
  try {
    const target = targetOf(id);
    let joined, facts;
    try {
      const delivery = readDelivery(target, path);
      joined = Object.fromEntries(delivery.joined);
      facts = check(target, delivery, flags.includes("--full") ? FULL : QUICK);
    } catch (error) {
      if (!json) throw error;
      console.log(JSON.stringify({ part: id, unreadable: error instanceof Error ? error.message : String(error) } satisfies Report));
      process.exit(1);
    }
    const failed = facts.filter((r) => !r.ok).length;
    if (json) console.log(JSON.stringify({ part: id, facts, joined } satisfies Report, null, 2));
    else {
      for (const line of joinedText(joined)) console.log(`note ${line}`);
      for (const r of facts) console.log(`${r.ok ? "ok  " : "FAIL"} ${r.id}\n       wanted   ${r.wanted}\n       measured ${r.measured}`);
      console.log(failed ? `${failed} of ${facts.length} facts failed` : `all ${facts.length} facts hold`);
    }
    process.exitCode = failed ? 1 : 0;
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 2;
  }
}
