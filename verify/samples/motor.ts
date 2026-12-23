// writes motor.step, a motor made up for the guide and the tests: node verify/samples/motor.ts
import { writeFileSync } from "node:fs";
import { box, chamfer, cut, cylinder, edgeFinder, exportSTEPConfigured, fuse, unwrap } from "brepjs/quick";

const block = box(42.3, 42.3, 40, { at: [0, 0, 20], centered: true });
let motor: any = unwrap(chamfer(block, edgeFinder().inDirection("Z").findAll(block), 4));
motor = unwrap(fuse(motor, cylinder(11, 2, { at: [0, 0, 40] })));
// the shaft is round near the motor and has a flat at its end
const shaft = unwrap(cut(cylinder(2.5, 20, { at: [0, 0, 40] }), box(10, 10, 15, { at: [2 + 5, 0, 45 + 7.5], centered: true })));
motor = unwrap(fuse(motor, shaft));
for (const x of [-15.5, 15.5]) for (const y of [-15.5, 15.5]) motor = unwrap(cut(motor, cylinder(1.25, 4.5, { at: [x, y, 35.5] })));
const plug = box(6, 16, 10, { at: [24.15, 0, 7], centered: true });
const text = unwrap(exportSTEPConfigured([{ shape: motor, name: "motor" }, { shape: plug, name: "plug" }], { unit: "mm", modelUnit: "mm" })) as string;
// the same bytes each time
writeFileSync(new URL("motor.step", import.meta.url), text.replace(/(FILE_NAME\([^,]*,)'[^']*'/, "$1'2026-01-01T00:00:00'"));
