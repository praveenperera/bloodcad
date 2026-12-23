/** The parts of the work, in the order of docs/parity.tsv, each with its own files in cases/ */
export const AREAS = [
  "foundation", "curves-2d", "solids", "topology", "io", "text-projection", "implicit", "mechanisms", "csg-history",
] as const;
export type Area = (typeof AREAS)[number];
export const isArea = (text: string): text is Area => (AREAS as readonly string[]).includes(text);
