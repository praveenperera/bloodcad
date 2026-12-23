/** Points, directions and rigid moves in millimeters and degrees */
export type Vec = [number, number, number];

export const sub = (a: Vec, b: Vec): Vec => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: Vec, b: Vec): Vec => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const scale = (a: Vec, s: number): Vec => [a[0] * s, a[1] * s, a[2] * s];
export const dot = (a: Vec, b: Vec): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const length = (a: Vec): number => Math.sqrt(dot(a, a));
export const unit = (a: Vec): Vec => scale(a, 1 / length(a));

/** A rigid move: the rows of a rotation, then the shift */
export type Move = readonly [Vec, Vec, Vec, Vec];

export const STILL: Move = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0]];
export const shift = (x: number, y: number, z: number): Move => [STILL[0], STILL[1], STILL[2], [x, y, z]];

/** A turn by the right-hand rule around a line through `at` */
export function turn(axis: Vec, degrees: number, at: Vec = [0, 0, 0]): Move {
  const [x, y, z] = unit(axis);
  const angle = (degrees * Math.PI) / 180, c = Math.cos(angle), s = Math.sin(angle), k = 1 - c;
  const rows: [Vec, Vec, Vec] = [
    [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
    [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
    [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
  ];
  return [...rows, sub(at, [dot(rows[0], at), dot(rows[1], at), dot(rows[2], at)])];
}

export const place = (m: Move, p: Vec): Vec => [dot(m[0], p) + m[3][0], dot(m[1], p) + m[3][1], dot(m[2], p) + m[3][2]];

/** Moves done one after the other, the first one first */
export function then(...moves: Move[]): Move {
  return moves.reduce((first, next) => {
    const column = (i: number): Vec => [first[0][i], first[1][i], first[2][i]];
    const row = (r: Vec): Vec => [dot(r, column(0)), dot(r, column(1)), dot(r, column(2))];
    return [row(next[0]), row(next[1]), row(next[2]), place(next, first[3])];
  }, STILL);
}
