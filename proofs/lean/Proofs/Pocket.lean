import Proofs.Look

/-!
The largest ball behind planes, as `crates/check/src/pocket.rs` finds it

All of this is about exact numbers. It proves the linear algebra and dual simplex invariants of `touching`, `Shares::taken`, `ends`,
`most_behind` and `leaving`. It proves nothing about `f64` or `Double` rounding inside `pocket.rs`; the ties compare both with the
examples Lean works out
-/

namespace Proofs.Pocket
open Proofs Proofs.Movement Proofs.Look

/-- A plane: its normal, pointing away from the material, and how far along that it lies -/
structure Plane where
  way : V3 Rat
  level : Rat

/-- Six times the signed volume spanned by the four normals, as `Shares::of` and `touching` compute it -/
def span (a b c d : V3 Rat) : Rat :=
  (a.minus d).dot ((b.minus d).cross (c.minus d))

/-- The ball that touches four planes, as `touching` computes it -/
def touching (s0 s1 s2 s3 : Plane) : Option (V3 Rat × Rat) :=
  let a := s0.way.minus s3.way
  let b := s1.way.minus s3.way
  let c := s2.way.minus s3.way
  let i := s0.level - s3.level
  let j := s1.level - s3.level
  let k := s2.level - s3.level
  let bc := b.cross c
  let ca := c.cross a
  let ab := a.cross b
  let size := a.dot bc
  if size = 0 then none
  else
    let p := ((bc.times i).plus ((ca.times j).plus (ab.times k))).times (1 / size)
    some (p, s3.level - s3.way.dot p)

/-- **`touching` gives a ball that touches all four planes** whenever their normals do not lie in one plane -/
theorem touching_touches {s0 s1 s2 s3 : Plane} {p : V3 Rat} {r : Rat} (h : touching s0 s1 s2 s3 = some (p, r)) :
    s0.way.dot p + r = s0.level ∧ s1.way.dot p + r = s1.level ∧ s2.way.dot p + r = s2.level ∧ s3.way.dot p + r = s3.level := by
  simp only [touching] at h
  split at h
  · contradiction
  · rename_i nz
    have inv : 1 / ((s0.way.minus s3.way).dot ((s1.way.minus s3.way).cross (s2.way.minus s3.way))) *
        ((s0.way.minus s3.way).dot ((s1.way.minus s3.way).cross (s2.way.minus s3.way))) = 1 := Rat.div_mul_cancel nz
    injection h with eq
    injection eq with hp hr
    subst hp hr
    generalize hsz : (s0.way.minus s3.way).dot ((s1.way.minus s3.way).cross (s2.way.minus s3.way)) = sz at inv
    generalize hinv : 1 / sz = inv_sz at inv
    let num := (((s1.way.minus s3.way).cross (s2.way.minus s3.way)).times (s0.level - s3.level)).plus
      ((((s2.way.minus s3.way).cross (s0.way.minus s3.way)).times (s1.level - s3.level)).plus
        (((s0.way.minus s3.way).cross (s1.way.minus s3.way)).times (s2.level - s3.level)))
    let pt := num.times inv_sz
    change s0.way.dot pt + (s3.level - s3.way.dot pt) = s0.level
      ∧ s1.way.dot pt + (s3.level - s3.way.dot pt) = s1.level
      ∧ s2.way.dot pt + (s3.level - s3.way.dot pt) = s2.level
      ∧ s3.way.dot pt + (s3.level - s3.way.dot pt) = s3.level
    refine ⟨?_, ?_, ?_, ?_⟩
    · have e : s0.way.dot pt + (s3.level - s3.way.dot pt) = s3.level + (s0.level - s3.level) * (inv_sz * sz) := by
        rw [← hsz]; simp only [pt, num, V3.dot, V3.cross, V3.minus, V3.plus, V3.times]; grind
      rw [e, inv]; grind
    · have e : s1.way.dot pt + (s3.level - s3.way.dot pt) = s3.level + (s1.level - s3.level) * (inv_sz * sz) := by
        rw [← hsz]; simp only [pt, num, V3.dot, V3.cross, V3.minus, V3.plus, V3.times]; grind
      rw [e, inv]; grind
    · have e : s2.way.dot pt + (s3.level - s3.way.dot pt) = s3.level + (s2.level - s3.level) * (inv_sz * sz) := by
        rw [← hsz]; simp only [pt, num, V3.dot, V3.cross, V3.minus, V3.plus, V3.times]; grind
      rw [e, inv]; grind
    · grind

/-- **That ball is the only one touching all four planes** -/
theorem touching_unique {s0 s1 s2 s3 : Plane} {p q : V3 Rat} {r u : Rat} (nz : span s0.way s1.way s2.way s3.way ≠ 0)
    (hp0 : s0.way.dot p + r = s0.level) (hp1 : s1.way.dot p + r = s1.level) (hp2 : s2.way.dot p + r = s2.level)
    (hp3 : s3.way.dot p + r = s3.level)
    (hq0 : s0.way.dot q + u = s0.level) (hq1 : s1.way.dot q + u = s1.level) (hq2 : s2.way.dot q + u = s2.level)
    (hq3 : s3.way.dot q + u = s3.level) : p = q ∧ r = u := by
  let a := s0.way.minus s3.way
  let b := s1.way.minus s3.way
  let c := s2.way.minus s3.way
  let d := p.minus q
  have da : a.dot d = 0 := by
    have : a.dot d = (s0.way.dot p - s3.way.dot p) - (s0.way.dot q - s3.way.dot q) := by
      simp only [a, d, V3.dot, V3.minus]; grind
    grind
  have db : b.dot d = 0 := by
    have : b.dot d = (s1.way.dot p - s3.way.dot p) - (s1.way.dot q - s3.way.dot q) := by
      simp only [b, d, V3.dot, V3.minus]; grind
    grind
  have dc : c.dot d = 0 := by
    have : c.dot d = (s2.way.dot p - s3.way.dot p) - (s2.way.dot q - s3.way.dot q) := by
      simp only [c, d, V3.dot, V3.minus]; grind
    grind
  have sz : a.dot (b.cross c) ≠ 0 := nz
  have mx : a.dot (b.cross c) * d.x = (b.cross c).x * a.dot d + (c.cross a).x * b.dot d + (a.cross b).x * c.dot d := by
    simp only [V3.dot, V3.cross]; grind
  have my : a.dot (b.cross c) * d.y = (b.cross c).y * a.dot d + (c.cross a).y * b.dot d + (a.cross b).y * c.dot d := by
    simp only [V3.dot, V3.cross]; grind
  have mz : a.dot (b.cross c) * d.z = (b.cross c).z * a.dot d + (c.cross a).z * b.dot d + (a.cross b).z * c.dot d := by
    simp only [V3.dot, V3.cross]; grind
  rw [da, db, dc] at mx my mz
  have dx0 : d.x = 0 := by rcases Rat.mul_eq_zero.mp (by grind : a.dot (b.cross c) * d.x = 0) with h | h <;> grind
  have dy0 : d.y = 0 := by rcases Rat.mul_eq_zero.mp (by grind : a.dot (b.cross c) * d.y = 0) with h | h <;> grind
  have dz0 : d.z = 0 := by rcases Rat.mul_eq_zero.mp (by grind : a.dot (b.cross c) * d.z = 0) with h | h <;> grind
  have eqp : p = q := by ext <;> simp only [d, V3.minus] at dx0 dy0 dz0 <;> grind
  subst eqp
  exact ⟨rfl, by grind⟩

/-- The four parts that make `way` from four normals, as `Shares::taken` computes them -/
def taken (a b c d way : V3 Rat) : Rat × Rat × Rat × Rat :=
  let u := a.minus d
  let v := b.minus d
  let w := c.minus d
  let size := u.dot (v.cross w)
  let x := way.minus d
  let i := x.dot (v.cross w) / size
  let j := x.dot (w.cross u) / size
  let k := x.dot (u.cross v) / size
  (i, j, k, 1 - i - j - k)

/-- The four parts always add up to one -/
theorem taken_sum (a b c d way : V3 Rat) :
    let (i, j, k, m) := taken a b c d way
    i + j + k + m = 1 := by
  simp only [taken]; grind

/-- **`Shares::taken` makes the given way from the four normals** whenever they do not lie in one plane -/
theorem taken_makes {a b c d way : V3 Rat} (nz : span a b c d ≠ 0) :
    let (i, j, k, m) := taken a b c d way
    ((a.times i).plus (b.times j)).plus ((c.times k).plus (d.times m)) = way := by
  simp only [taken]
  let u := a.minus d
  let v := b.minus d
  let w := c.minus d
  let x := way.minus d
  have sz : u.dot (v.cross w) ≠ 0 := nz
  have ci : x.dot (v.cross w) / u.dot (v.cross w) * u.dot (v.cross w) = x.dot (v.cross w) := Rat.div_mul_cancel sz
  have cj : x.dot (w.cross u) / u.dot (v.cross w) * u.dot (v.cross w) = x.dot (w.cross u) := Rat.div_mul_cancel sz
  have ck : x.dot (u.cross v) / u.dot (v.cross w) * u.dot (v.cross w) = x.dot (u.cross v) := Rat.div_mul_cancel sz
  have cramx : u.dot (v.cross w) * x.x = x.dot (v.cross w) * u.x + x.dot (w.cross u) * v.x + x.dot (u.cross v) * w.x := by
    simp only [V3.dot, V3.cross]; grind
  have cramy : u.dot (v.cross w) * x.y = x.dot (v.cross w) * u.y + x.dot (w.cross u) * v.y + x.dot (u.cross v) * w.y := by
    simp only [V3.dot, V3.cross]; grind
  have cramz : u.dot (v.cross w) * x.z = x.dot (v.cross w) * u.z + x.dot (w.cross u) * v.z + x.dot (u.cross v) * w.z := by
    simp only [V3.dot, V3.cross]; grind
  have eq_of {lhs rhs : Rat} (h : (lhs - rhs) * u.dot (v.cross w) = 0) : lhs = rhs := by
    rcases Rat.mul_eq_zero.mp h with h | h <;> grind
  ext
  · apply eq_of
    rw [← ci, ← cj, ← ck] at cramx
    simp only [u, v, w, x, V3.plus, V3.times, V3.minus] at cramx ⊢
    generalize x.dot (v.cross w) / u.dot (v.cross w) = i at *
    generalize x.dot (w.cross u) / u.dot (v.cross w) = j at *
    generalize x.dot (u.cross v) / u.dot (v.cross w) = k at *
    generalize u.dot (v.cross w) = s at *
    grind
  · apply eq_of
    rw [← ci, ← cj, ← ck] at cramy
    simp only [u, v, w, x, V3.plus, V3.times, V3.minus] at cramy ⊢
    generalize x.dot (v.cross w) / u.dot (v.cross w) = i at *
    generalize x.dot (w.cross u) / u.dot (v.cross w) = j at *
    generalize x.dot (u.cross v) / u.dot (v.cross w) = k at *
    generalize u.dot (v.cross w) = s at *
    grind
  · apply eq_of
    rw [← ci, ← cj, ← ck] at cramz
    simp only [u, v, w, x, V3.plus, V3.times, V3.minus] at cramz ⊢
    generalize x.dot (v.cross w) / u.dot (v.cross w) = i at *
    generalize x.dot (w.cross u) / u.dot (v.cross w) = j at *
    generalize x.dot (u.cross v) / u.dot (v.cross w) = k at *
    generalize u.dot (v.cross w) = s at *
    grind

/-- **For the origin, `Shares::taken` gives four weights whose pushes cancel to zero** -/
theorem taken_zero {a b c d : V3 Rat} (nz : span a b c d ≠ 0) :
    let (i, j, k, m) := taken a b c d ⟨0, 0, 0⟩
    i + j + k + m = 1 ∧ ((a.times i).plus (b.times j)).plus ((c.times k).plus (d.times m)) = ⟨0, 0, 0⟩ :=
  ⟨taken_sum a b c d ⟨0, 0, 0⟩, taken_makes nz⟩

/-- The four corners of the tetrahedron `ends(far)` lie three times as far out as its faces do.
`part` stands for `1 / √3`, bracketed from above by `1 ≤ 3 * part * part` (since `1 / √3` is irrational, no single rational
satisfies both sides at once; `ends_bound` and `most_behind_bounds` need the upper bracket, `box_in_ends` needs the lower) -/
theorem ends_bound {part far : Rat} {p : V3 Rat} (h3 : 1 ≤ 3 * part * part)
    (e1 : (⟨part, part, part⟩ : V3 Rat).dot p ≤ far)
    (e2 : (⟨part, -part, -part⟩ : V3 Rat).dot p ≤ far)
    (e3 : (⟨-part, part, -part⟩ : V3 Rat).dot p ≤ far)
    (e4 : (⟨-part, -part, part⟩ : V3 Rat).dot p ≤ far) :
    p.dot p ≤ (3 * far) * (3 * far) := by
  simp only [V3.dot] at e1 e2 e3 e4 ⊢
  have hx1 : part * p.x ≤ far := by grind
  have hx2 : -(part * p.x) ≤ far := by grind
  have hy1 : part * p.y ≤ far := by grind
  have hy2 : -(part * p.y) ≤ far := by grind
  have hz1 : part * p.z ≤ far := by grind
  have hz2 : -(part * p.z) ≤ far := by grind
  have sq {u : Rat} (h1 : u ≤ far) (h2 : -u ≤ far) : u * u ≤ far * far := by
    have a := Rat.mul_nonneg (by grind : 0 ≤ far - u) (by grind : 0 ≤ far + u)
    grind
  have sx := sq hx1 hx2
  have sy := sq hy1 hy2
  have sz := sq hz1 hz2
  have sum_sq : part * part * (p.x * p.x + p.y * p.y + p.z * p.z) ≤ 3 * (far * far) := by grind
  have mul3 := Rat.mul_le_mul_of_nonneg_left sum_sq (by decide : (0 : Rat) ≤ 3)
  have p2 : 0 ≤ p.x * p.x + p.y * p.y + p.z * p.z := by
    have := Proofs.Gap.square p.x; have := Proofs.Gap.square p.y; have := Proofs.Gap.square p.z; grind
  have lo := Rat.mul_le_mul_of_nonneg_right h3 p2
  grind

/-- **The four planes of `ends(far)` never cut off a ball inside the box around both solids.**
`p` is any place in `[low, high]`, and `(q, r)` is any ball of radius `r ≥ 0` inside `[low, high]`.
`part` brackets `1 / √3` from below with `3 * part * part ≤ 1` and `1 ≤ 3 * part` -/
theorem box_in_ends {low high p q : V3 Rat} {r far part : Rat} (h3 : 3 * part * part ≤ 1) (hp3 : 1 ≤ 3 * part)
    (hr : 0 ≤ r) (hf : 0 ≤ far) (hfar : (high.minus low).dot (high.minus low) ≤ far * far)
    (pl : low.x ≤ p.x ∧ low.y ≤ p.y ∧ low.z ≤ p.z) (ph : p.x ≤ high.x ∧ p.y ≤ high.y ∧ p.z ≤ high.z)
    (ql : low.x + r ≤ q.x ∧ low.y + r ≤ q.y ∧ low.z + r ≤ q.z)
    (qh : q.x + r ≤ high.x ∧ q.y + r ≤ high.y ∧ q.z + r ≤ high.z)
    (sx sy sz : Rat) (hsx : sx = 1 ∨ sx = -1) (hsy : sy = 1 ∨ sy = -1) (hsz : sz = 1 ∨ sz = -1) :
    (⟨sx * part, sy * part, sz * part⟩ : V3 Rat).dot (q.minus p) + r ≤ far := by
  let Lx := high.x - low.x
  let Ly := high.y - low.y
  let Lz := high.z - low.z
  have hp : 0 ≤ part := by grind
  have bx : sx * (q.x - p.x) ≤ Lx - r := by rcases hsx with rfl | rfl <;> grind
  have by_ : sy * (q.y - p.y) ≤ Ly - r := by rcases hsy with rfl | rfl <;> grind
  have bz : sz * (q.z - p.z) ≤ Lz - r := by rcases hsz with rfl | rfl <;> grind
  have d_le : (⟨sx * part, sy * part, sz * part⟩ : V3 Rat).dot (q.minus p)
      ≤ part * (Lx + Ly + Lz) - 3 * part * r := by
    have a := Rat.mul_le_mul_of_nonneg_left bx hp
    have b := Rat.mul_le_mul_of_nonneg_left by_ hp
    have c := Rat.mul_le_mul_of_nonneg_left bz hp
    simp only [V3.dot, V3.minus]; grind
  have r_term : r ≤ 3 * part * r := by
    have := Rat.mul_le_mul_of_nonneg_right hp3 hr; grind
  -- `part * (Lx + Ly + Lz) ≤ far` by Cauchy-Schwarz
  have cs : part * (Lx + Ly + Lz) ≤ far := by
    have u : (⟨part, part, part⟩ : V3 Rat).dot ⟨part, part, part⟩ ≤ 1 * 1 := by
      simp only [V3.dot]; grind
    have v : (⟨Lx, Ly, Lz⟩ : V3 Rat).dot ⟨Lx, Ly, Lz⟩ ≤ far * far := by
      simpa only [Lx, Ly, Lz, V3.dot, V3.minus] using hfar
    have := dot_le (by decide : (0 : Rat) ≤ 1) hf u v
    simp only [V3.dot] at this
    grind
  grind

/-- **`most_behind` is an upper bound on the radius of every ball behind the four planes and `ends(far)`.**
`w0, w1, w2, w3` are any nonnegative weights with positive sum (as produced by clamping negative weights to zero), and
`rest` is the residual weighted normal `∑ (w_k / all) * s_k.way`, with length at most `restLen`.
`part` brackets `1 / √3` from above with `1 ≤ 3 * part * part` -/
theorem most_behind_bounds {s0 s1 s2 s3 : Plane} {w0 w1 w2 w3 far restLen part : Rat} {p : V3 Rat} {r : Rat}
    (h3 : 1 ≤ 3 * part * part) (hf : 0 ≤ far) (hr : 0 ≤ r)
    (hw0 : 0 ≤ w0) (hw1 : 0 ≤ w1) (hw2 : 0 ≤ w2) (hw3 : 0 ≤ w3)
    (hall : 0 < w0 + w1 + w2 + w3)
    (hlen0 : 0 ≤ restLen)
    (hlen : let rest := ((s0.way.times w0).plus (s1.way.times w1)).plus ((s2.way.times w2).plus (s3.way.times w3))
            (rest.times (1 / (w0 + w1 + w2 + w3))).dot (rest.times (1 / (w0 + w1 + w2 + w3))) ≤ restLen * restLen)
    (e1 : (⟨part, part, part⟩ : V3 Rat).dot p + r ≤ far)
    (e2 : (⟨part, -part, -part⟩ : V3 Rat).dot p + r ≤ far)
    (e3 : (⟨-part, part, -part⟩ : V3 Rat).dot p + r ≤ far)
    (e4 : (⟨-part, -part, part⟩ : V3 Rat).dot p + r ≤ far)
    (h0 : s0.way.dot p + r ≤ s0.level) (h1 : s1.way.dot p + r ≤ s1.level)
    (h2 : s2.way.dot p + r ≤ s2.level) (h3p : s3.way.dot p + r ≤ s3.level) :
    r ≤ (w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level) / (w0 + w1 + w2 + w3) + restLen * (3 * far) := by
  let all := w0 + w1 + w2 + w3
  have inv : 1 / all * all = 1 := Rat.div_mul_cancel (by grind)
  have inv0 : 0 ≤ 1 / all := Rat.not_lt.mp fun lt => by
    have := Rat.mul_lt_mul_of_pos_right lt hall; grind
  have p_bound : p.dot p ≤ (3 * far) * (3 * far) :=
    ends_bound h3 (by grind) (by grind) (by grind) (by grind)
  let rest := (((s0.way.times w0).plus (s1.way.times w1)).plus ((s2.way.times w2).plus (s3.way.times w3))).times (1 / all)
  have neg_rest_sq : (rest.times (-1)).dot (rest.times (-1)) ≤ restLen * restLen := by
    have e : (rest.times (-1)).dot (rest.times (-1)) = rest.dot rest := by simp only [V3.dot, V3.times]; grind
    rw [e]; exact hlen
  have cs := dot_le hlen0 (by grind : 0 ≤ 3 * far) neg_rest_sq p_bound
  have cs' : -rest.dot p ≤ restLen * (3 * far) := by
    have e : (rest.times (-1)).dot p = -rest.dot p := by simp only [V3.dot, V3.times]; grind
    rwa [e] at cs
  have a0 := Rat.mul_le_mul_of_nonneg_left h0 hw0
  have a1 := Rat.mul_le_mul_of_nonneg_left h1 hw1
  have a2 := Rat.mul_le_mul_of_nonneg_left h2 hw2
  have a3 := Rat.mul_le_mul_of_nonneg_left h3p hw3
  have wsum : (w0 * s0.way.dot p + w1 * s1.way.dot p + w2 * s2.way.dot p + w3 * s3.way.dot p) + all * r
      ≤ w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level := by grind
  have scaled := Rat.mul_le_mul_of_nonneg_left wsum inv0
  have e_rest : 1 / all * (w0 * s0.way.dot p + w1 * s1.way.dot p + w2 * s2.way.dot p + w3 * s3.way.dot p) = rest.dot p := by
    simp only [rest, V3.dot, V3.plus, V3.times]; grind
  have e_r : 1 / all * (all * r) = r := by grind
  have e_lvl : 1 / all * (w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level)
      = (w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level) / all := by
    rw [Rat.div_def, Rat.div_def]; grind
  grind

/-- **When all four dual weights are nonnegative, `most_behind` is exact**: it equals the radius of the ball touching all four planes -/
theorem most_behind_tight {s0 s1 s2 s3 : Plane} {p : V3 Rat} {r : Rat} (nz : span s0.way s1.way s2.way s3.way ≠ 0)
    (h0 : s0.way.dot p + r = s0.level) (h1 : s1.way.dot p + r = s1.level)
    (h2 : s2.way.dot p + r = s2.level) (h3 : s3.way.dot p + r = s3.level) :
    let (w0, w1, w2, w3) := taken s0.way s1.way s2.way s3.way ⟨0, 0, 0⟩
    w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level = r := by
  have hz := taken_zero nz
  rcases h : taken s0.way s1.way s2.way s3.way ⟨0, 0, 0⟩ with ⟨w0, w1, w2, w3⟩
  rw [h] at hz
  obtain ⟨sum1, zero_n⟩ := hz
  dsimp only
  have dot0 : w0 * s0.way.dot p + w1 * s1.way.dot p + w2 * s2.way.dot p + w3 * s3.way.dot p = 0 := by
    have e : w0 * s0.way.dot p + w1 * s1.way.dot p + w2 * s2.way.dot p + w3 * s3.way.dot p
        = (((s0.way.times w0).plus (s1.way.times w1)).plus ((s2.way.times w2).plus (s3.way.times w3))).dot p := by
      simp only [V3.dot, V3.plus, V3.times]; grind
    rw [e, zero_n]; simp only [V3.dot]; grind
  have : w0 * s0.level + w1 * s1.level + w2 * s2.level + w3 * s3.level
      = (w0 * s0.way.dot p + w1 * s1.way.dot p + w2 * s2.way.dot p + w3 * s3.way.dot p) + (w0 + w1 + w2 + w3) * r := by
    rw [← h0, ← h1, ← h2, ← h3]; grind
  rw [this, dot0, sum1]; grind

/-- **A pivot candidate always exists**: since the four parts of `taken` sum to one, at least one is positive -/
theorem pivot_exists {t0 t1 t2 t3 : Rat} (sum1 : t0 + t1 + t2 + t3 = 1) :
    0 < t0 ∨ 0 < t1 ∨ 0 < t2 ∨ 0 < t3 := by
  grind

/-- **Replacing the plane whose push runs out first keeps a valid dual certificate**, and **shrinks the ball radius**
(here written for the first of the four planes leaving; the other three are symmetric by reordering the planes) -/
theorem pivot_keeps_dual {a b c d next : V3 Rat} {u0 u1 u2 u3 t0 t1 t2 t3 : Rat}
    (hu0 : 0 ≤ u0) (hu1 : 0 ≤ u1) (hu2 : 0 ≤ u2) (hu3 : 0 ≤ u3) (usum : u0 + u1 + u2 + u3 = 1)
    (ustill : ((a.times u0).plus (b.times u1)).plus ((c.times u2).plus (d.times u3)) = ⟨0, 0, 0⟩)
    (tsum : t0 + t1 + t2 + t3 = 1)
    (tmakes : ((a.times t0).plus (b.times t1)).plus ((c.times t2).plus (d.times t3)) = next)
    (ht0 : 0 < t0)
    (min1 : 0 < t1 → u0 / t0 ≤ u1 / t1)
    (min2 : 0 < t2 → u0 / t0 ≤ u2 / t2)
    (min3 : 0 < t3 → u0 / t0 ≤ u3 / t3) :
    let step := u0 / t0
    let v1 := u1 - step * t1
    let v2 := u2 - step * t2
    let v3 := u3 - step * t3
    0 ≤ step ∧ 0 ≤ v1 ∧ 0 ≤ v2 ∧ 0 ≤ v3 ∧ step + v1 + v2 + v3 = 1
      ∧ ((next.times step).plus (b.times v1)).plus ((c.times v2).plus (d.times v3)) = ⟨0, 0, 0⟩ := by
  intro step v1 v2 v3
  have cancel0 : step * t0 = u0 := Rat.div_mul_cancel (by grind)
  have step0 : 0 ≤ step := Rat.not_lt.mp fun lt => by
    have := Rat.mul_lt_mul_of_pos_right lt ht0; grind
  have nonneg {uk tk : Rat} (huk : 0 ≤ uk) (hmin : 0 < tk → u0 / t0 ≤ uk / tk) : 0 ≤ uk - step * tk := by
    by_cases pos : 0 < tk
    · have := Rat.mul_le_mul_of_nonneg_right (hmin pos) (Rat.le_of_lt pos)
      have c := Rat.div_mul_cancel (a := uk) (by grind : tk ≠ 0)
      grind
    · have := Rat.mul_nonneg step0 (by grind : 0 ≤ -tk)
      grind
  refine ⟨step0, nonneg hu1 min1, nonneg hu2 min2, nonneg hu3 min3, by grind, ?_⟩
  rw [← tmakes]
  have hx : (a.x * u0 + b.x * u1) + (c.x * u2 + d.x * u3) = 0 := by
    have := congrArg V3.x ustill; simpa only [V3.plus, V3.times] using this
  have hy : (a.y * u0 + b.y * u1) + (c.y * u2 + d.y * u3) = 0 := by
    have := congrArg V3.y ustill; simpa only [V3.plus, V3.times] using this
  have hz : (a.z * u0 + b.z * u1) + (c.z * u2 + d.z * u3) = 0 := by
    have := congrArg V3.z ustill; simpa only [V3.plus, V3.times] using this
  ext <;> simp only [v1, v2, v3, V3.plus, V3.times] <;> grind

/-- **One dual pivot reduces the ball radius by `step * by`**, where `by` is how far the old ball stuck past the new plane -/
theorem pivot_shrinks_radius {a b c d next p p' : V3 Rat} {la lb lc ld lnext r r' u0 u1 u2 u3 t0 t1 t2 t3 : Rat}
    (usum : u0 + u1 + u2 + u3 = 1)
    (ustill : ((a.times u0).plus (b.times u1)).plus ((c.times u2).plus (d.times u3)) = ⟨0, 0, 0⟩)
    (tsum : t0 + t1 + t2 + t3 = 1)
    (tmakes : ((a.times t0).plus (b.times t1)).plus ((c.times t2).plus (d.times t3)) = next)
    (ht0 : 0 < t0) (hu0 : 0 ≤ u0)
    (old0 : a.dot p + r = la) (old1 : b.dot p + r = lb) (old2 : c.dot p + r = lc) (old3 : d.dot p + r = ld)
    (new0 : next.dot p' + r' = lnext) (new1 : b.dot p' + r' = lb) (new2 : c.dot p' + r' = lc) (new3 : d.dot p' + r' = ld)
    (beyond : 0 < next.dot p + r - lnext) :
    r' = r - (u0 / t0) * (next.dot p + r - lnext) ∧ r' ≤ r := by
  let step := u0 / t0
  have cancel0 : step * t0 = u0 := Rat.div_mul_cancel (by grind)
  have step0 : 0 ≤ step := Rat.not_lt.mp fun lt => by
    have := Rat.mul_lt_mul_of_pos_right lt ht0; grind
  have sum_old : u0 * la + u1 * lb + u2 * lc + u3 * ld = r := by
    have dot0 : u0 * a.dot p + u1 * b.dot p + u2 * c.dot p + u3 * d.dot p = 0 := by
      have e : u0 * a.dot p + u1 * b.dot p + u2 * c.dot p + u3 * d.dot p
          = (((a.times u0).plus (b.times u1)).plus ((c.times u2).plus (d.times u3))).dot p := by
        simp only [V3.dot, V3.plus, V3.times]; grind
      rw [e, ustill]; simp only [V3.dot]; grind
    rw [← old0, ← old1, ← old2, ← old3]; grind
  have sum_t : t0 * la + t1 * lb + t2 * lc + t3 * ld = next.dot p + r := by
    have e : t0 * a.dot p + t1 * b.dot p + t2 * c.dot p + t3 * d.dot p = next.dot p := by
      rw [← tmakes]; simp only [V3.dot, V3.plus, V3.times]; grind
    rw [← old0, ← old1, ← old2, ← old3]; grind
  have new_still : ((next.times step).plus (b.times (u1 - step * t1))).plus
      ((c.times (u2 - step * t2)).plus (d.times (u3 - step * t3))) = ⟨0, 0, 0⟩ := by
    rw [← tmakes]
    have hx : (a.x * u0 + b.x * u1) + (c.x * u2 + d.x * u3) = 0 := by
      have := congrArg V3.x ustill; simpa only [V3.plus, V3.times] using this
    have hy : (a.y * u0 + b.y * u1) + (c.y * u2 + d.y * u3) = 0 := by
      have := congrArg V3.y ustill; simpa only [V3.plus, V3.times] using this
    have hz : (a.z * u0 + b.z * u1) + (c.z * u2 + d.z * u3) = 0 := by
      have := congrArg V3.z ustill; simpa only [V3.plus, V3.times] using this
    ext <;> simp only [V3.plus, V3.times] <;> grind
  have sum_new : step * lnext + (u1 - step * t1) * lb + (u2 - step * t2) * lc + (u3 - step * t3) * ld = r' := by
    have dot0 : step * next.dot p' + (u1 - step * t1) * b.dot p' + (u2 - step * t2) * c.dot p'
        + (u3 - step * t3) * d.dot p' = 0 := by
      have e : step * next.dot p' + (u1 - step * t1) * b.dot p' + (u2 - step * t2) * c.dot p'
          + (u3 - step * t3) * d.dot p'
          = (((next.times step).plus (b.times (u1 - step * t1))).plus
            ((c.times (u2 - step * t2)).plus (d.times (u3 - step * t3)))).dot p' := by
        simp only [V3.dot, V3.plus, V3.times]; grind
      rw [e, new_still]; simp only [V3.dot]; grind
    rw [← new0, ← new1, ← new2, ← new3]; grind
  have drop : r' = r - step * (next.dot p + r - lnext) := by grind
  have dec : 0 ≤ step * (next.dot p + r - lnext) := Rat.mul_nonneg step0 (Rat.le_of_lt beyond)
  exact ⟨drop, by grind⟩

/-- **Replacing a plane with a positive share keeps the four normals out of one plane**: their signed volume scales by `t0` -/
theorem pivot_nonsingular {a b c d next : V3 Rat} {t0 t1 t2 t3 : Rat}
    (tsum : t0 + t1 + t2 + t3 = 1)
    (tmakes : ((a.times t0).plus (b.times t1)).plus ((c.times t2).plus (d.times t3)) = next) :
    span next b c d = t0 * span a b c d := by
  rw [← tmakes]
  simp only [span, V3.dot, V3.cross, V3.minus, V3.plus, V3.times]
  grind

/-- The conditions can be met: four planes of a regular tetrahedron around the origin, one pivot that cuts its radius from 3 to 2,
and concrete rational brackets for `ends_bound` / `most_behind_bounds` (`part = 3/5`) and `box_in_ends` (`part = 1/2`) -/
example :
    let s0 : Plane := ⟨⟨1, 1, 1⟩, 3⟩
    let s1 : Plane := ⟨⟨1, -1, -1⟩, 3⟩
    let s2 : Plane := ⟨⟨-1, 1, -1⟩, 3⟩
    let s3 : Plane := ⟨⟨-1, -1, 1⟩, 3⟩
    let next : Plane := ⟨⟨1, 0, 0⟩, 1⟩
    touching s0 s1 s2 s3 = some (⟨0, 0, 0⟩, 3)
      ∧ taken s0.way s1.way s2.way s3.way ⟨0, 0, 0⟩ = (1/4, 1/4, 1/4, 1/4)
      ∧ touching next s1 s2 s3 = some (⟨-1, -1, -1⟩, 2)
      ∧ (1 : Rat) ≤ 3 * (3/5) * (3/5)
      ∧ (3 : Rat) * (1/2) * (1/2) ≤ 1 ∧ (1 : Rat) ≤ 3 * (1/2) := by
  refine ⟨?_, ?_, ?_, by decide +kernel, by decide +kernel, by decide +kernel⟩
  · unfold touching; dsimp only
    rw [ite_eq_right (by decide +kernel)]
    congr 1; ext <;> decide +kernel
  · simp only [taken, V3.dot, V3.cross, V3.minus]
    refine Prod.ext (by decide +kernel) (Prod.ext (by decide +kernel) (Prod.ext (by decide +kernel) (by decide +kernel)))
  · unfold touching; dsimp only
    rw [ite_eq_right (by decide +kernel)]
    congr 1; ext <;> decide +kernel

end Proofs.Pocket
