import { readFileSync } from "node:fs";
import {
  box, cut, cylinder, draw, drawFaceOutline, drawText, drawingToSketchOnPlane, faceFinder, fontMetrics, fuse, getFont, loadFont, measureArea, measureVolume,
  rotate, setFallbackFont, sketchExtrude, sketchText, textBlueprints, textMetrics, translate, unwrap, type Shape3D,
} from "brepjs/quick";
import { builds, refuses, refusesAlone, single, type Allowance, type Cases } from "../harness.ts";
import { area, count, flag, length, type Facts } from "../measure.ts";

const read = (name: string) => {
  const bytes = readFileSync(new URL(`../../fonts/inter/${name}`, import.meta.url));
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.length) as ArrayBuffer;
};
const TRUETYPE = read("Inter-Bold-subset.ttf"), CFF = read("Inter-Bold-subset.otf");
/** The fonts of brepjs are global, so each case loads the ones it needs under names of its own */
const named = async (fontFamily: string, data: ArrayBuffer) => { unwrap(await loadFont(data, fontFamily)); return fontFamily; };
/** Whether a font has the letter H, which tells the two apart. The types of brepjs leave the method out */
const knowsH = (font: unknown) => flag((font as { charToGlyphIndex(letter: string): number }).charToGlyphIndex("H") > 0);
const hasH = (name?: string) => knowsH(getFont(name));

const letters = (data: ArrayBuffer, words: string, fontSize: number, allowance: Allowance = {}) => single(async () => {
  const fontFamily = await named(data === CFF ? "cff" : "truetype", data);
  return sketchExtrude(drawingToSketchOnPlane(drawText(words, { fontSize, fontFamily, startX: 3, startY: -2 }), "XY") as any, fontSize / 8);
}, allowance);

const ell = (): Shape3D => {
  const outline = draw([0, 0]).lineTo([30, 0]).lineTo([30, 5]).lineTo([5, 5]).lineTo([5, 20]).lineTo([0, 20]).close();
  const body = sketchExtrude(drawingToSketchOnPlane(outline, "XY") as any, 12) as Shape3D;
  return unwrap(cut(body, cylinder(2, 20, { at: [20, -5, 6], axis: [0, 1, 0] })));
};
const outlineOf = (name: string, shape: Shape3D, at: [number, number, number]): Facts => {
  const face = faceFinder().atDistance(0, at).findUnique(shape);
  const slab = sketchExtrude(drawingToSketchOnPlane(drawFaceOutline(unwrap(face)), "XY") as any, 2) as Shape3D;
  const size = unwrap(measureVolume(slab)) / 2;
  return { [`${name}-area`]: area(size), [`${name}-length`]: length((unwrap(measureArea(slab)) - 2 * size) / 2) };
};

export default {
  "letters": letters(TRUETYPE, "Bold & 8é", 16),
  "cff-letters": letters(CFF, "B8é5", 16),
  "small-letters": letters(TRUETYPE, "Bg", 1),
  "large-letters": letters(CFF, "8é", 400, { chord: 0.1 }),
  "raised-letters": single(async () => {
    const fontFamily = await named("truetype", TRUETYPE);
    const text = sketchExtrude(drawingToSketchOnPlane(drawText("Bold 8", { fontSize: 12, fontFamily, startX: 4, startY: 6 }), "XY", 3) as any, 0.8);
    return unwrap(fuse(box(50, 20, 3), text as any));
  }),
  "engraved-letters": single(async () => {
    const fontFamily = await named("cff", CFF);
    const text = drawText("B8é5", { fontSize: 12, fontFamily, startX: 4, startY: 6 });
    return unwrap(cut(box(50, 20, 3), sketchExtrude(drawingToSketchOnPlane(text, "XY", 2.4) as any, 5) as any));
  }),
  "letters-on-a-plane": single(async () => {
    const fontFamily = await named("truetype", TRUETYPE);
    return sketchText("L8", { fontSize: 10, fontFamily, startX: 1, startY: 2 }, { plane: "XZ", origin: 5 }).extrude(2);
  }),
  "metrics": builds(async () => {
    const fontFamily = await named("truetype", TRUETYPE);
    const values: Facts = {};
    for (const [name, fontSize] of [["one", undefined], ["ten", 10]] as const) {
      const options = fontSize === undefined ? { fontFamily } : { fontFamily, fontSize };
      const f = unwrap(fontMetrics(options)), t = unwrap(textMetrics("Bold 8", options));
      Object.assign(values, {
        [`${name}-font-ascender`]: length(f.ascender), [`${name}-font-descender`]: length(f.descender),
        [`${name}-line`]: length(f.lineHeight), [`${name}-units`]: count(f.unitsPerEm),
        [`${name}-width`]: length(t.width), [`${name}-height`]: length(t.height),
        [`${name}-ascender`]: length(t.ascender), [`${name}-descender`]: length(t.descender),
      });
    }
    return { values };
  }),
  "fonts-by-name": builds(async () => {
    unwrap(await loadFont(TRUETYPE, "label"));
    const kept = unwrap(await loadFont(CFF, "label"));
    const keptHasH = knowsH(kept);
    unwrap(await loadFont(CFF, "label", true));
    return { values: { "fallback-has-h": FALLBACK_HAS_H, "default-has-h": hasH(), "kept-has-h": keptHasH, "replaced-has-h": hasH("label") } };
  }),
  "unknown-font": refuses(/\.NotLoaded$/, /^No font loaded/, () => fontMetrics({ fontFamily: "other" })),
  "text-in-an-unknown-font": refusesAlone(/^NotLoaded$/, "brepjs draws in the default font without a word",
    () => drawText("L", { fontFamily: "other" })),
  "data-that-is-no-font": refuses(/\.NotAFont$/, /Unsupported OpenType signature/, () => loadFont(new TextEncoder().encode("not a font at all").buffer as ArrayBuffer, "broken")),
  "cut-off-font": refuses(/\.Truncated$/, /outside the bounds/, () => loadFont(TRUETYPE.slice(0, 5000), "cut-off")),
  "letter-that-the-font-lacks": refusesAlone(/^no glyph for 28450$/, "brepjs draws an empty box instead of the letter",
    async () => drawText("A漢", { fontFamily: await named("truetype", TRUETYPE) })),
  "letters-without-size": refuses(/^BadSize$/, /requires at least one curve/, async () =>
    sketchExtrude(drawingToSketchOnPlane(drawText("A", { fontSize: 0, fontFamily: await named("truetype", TRUETYPE) }), "XY") as any, 1)),
  "outline-of-a-face": builds(() => ({ values: { ...outlineOf("end", ell(), [2, 2, 12]), ...outlineOf("base", ell(), [10, 5, 6]) } })),
  "outline-of-a-tilted-face": builds(() => {
    const turned = (shape: Shape3D) => rotate(rotate(shape, 35, { axis: [1, 0, 0] }), 20, { axis: [0, 0, 1] });
    const [s, c, u, v] = [Math.sin(35 * Math.PI / 180), Math.cos(35 * Math.PI / 180), Math.sin(20 * Math.PI / 180), Math.cos(20 * Math.PI / 180)];
    const [y, z] = [2 * c - 12 * s, 2 * s + 12 * c];
    return { values: outlineOf("end", turned(ell()), [2 * v - y * u, 2 * u + y * v, z]) };
  }),
  // brepjs gives the turn and the height of a round face, so its widths have to be stretched by the radius. It
  // misses the seam of a whole cylinder, and this one has none
  "outline-of-a-round-face": builds(() => {
    const part = unwrap(cut(cylinder(10, 20), box(20, 20, 40, { at: [10, 10, 0] })));
    const face = faceFinder().atDistance(0, [-10, 0, 10]).findUnique(part);
    const slab = sketchExtrude(drawingToSketchOnPlane(drawFaceOutline(unwrap(face)), "XY") as any, 2) as Shape3D;
    return { values: { "side-area": area(unwrap(measureVolume(slab)) / 2 * 10) } };
  }),
  "outline-beside-the-face": refuses(/^NoFace$/, /found 0 element/, () => outlineOf("end", ell(), [10, 10, 12])),
} satisfies Cases;

// before any case loads a font, only the fallback answers
unwrap(setFallbackFont(CFF));
const FALLBACK_HAS_H = hasH();
unwrap(await loadFont(TRUETYPE, "truetype"));
