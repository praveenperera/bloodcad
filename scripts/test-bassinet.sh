#!/bin/sh
# compare fresh exports so stale files cannot hide missing output
set -eu
cd "$(dirname "$0")/.."
again=$(mktemp -d)
trap 'rm -rf "$again"' EXIT
for width in 160 170; do
  ./build/bassinet export "rim-width=$width" --out "$again/$width"
  diff -qr "out/bassinet-$width" "$again/$width"
done
verify/node_modules/.bin/node --input-type=module - "$again" <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
function positions(width) {
  const { parts } = JSON.parse(readFileSync(process.argv[2] + "/" + width + "/parts.json", "utf8"));
  const byId = new Map();
  for (const { id, print_transform, assembly_transform } of parts) {
    assert.equal(print_transform.length, 12);
    assert.equal(assembly_transform.length, 12);
    byId.set(id, [print_transform, assembly_transform]);
  }
  assert.equal(byId.size, 3);
  return byId;
}
assert.deepEqual(positions(160), positions(170));
JS
