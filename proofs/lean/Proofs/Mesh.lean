import Proofs.Space

/-!
Closed meshes, numbered as in `cad/solid.blood`: side `h` runs from corner `h` to the next corner of its triangle, and `pair h` is
the same edge seen from the neighboring triangle

The numbers of sides are whole numbers here and in the program, so what is said about them holds there as it is
-/

open Lean.Grind

namespace Proofs

/-- `after`: the next side of the same triangle -/
def after (h : Nat) : Nat := if h % 3 = 2 then h - 2 else h + 1

/-- What `Solid.from_triangles` checks: every side has one other side, which runs the other way between the same places -/
structure Closed {P : Type} (sides : Nat) (corner : Nat → P) (pair : Nat → Nat) : Prop where
  whole : 3 ∣ sides
  inside : ∀ h, h < sides → pair h < sides
  back : ∀ h, h < sides → pair (pair h) = h
  starts : ∀ h, h < sides → corner (pair h) = corner (after h)
  ends : ∀ h, h < sides → corner (after (pair h)) = corner h

/-- The corners in `Solid.mirrored_onto`, which swaps the second and the third one of each triangle -/
def swapped {P : Type} (corner : Nat → P) (h : Nat) : P :=
  if h % 3 = 0 then corner h else if h % 3 = 1 then corner (h + 1) else corner (h - 1)

/-- The pairs in `Solid.mirrored_onto`, which gives side `3 t + k` the place of side `3 t + 2 - k` -/
def swappedPair (pair : Nat → Nat) (h : Nat) : Nat :=
  let other := pair (3 * (h / 3) + 2 - h % 3)
  other / 3 * 3 + 2 - other % 3

/-- The sides of the triangle `t` -/
theorem after_first (t : Nat) : after (3 * t) = 3 * t + 1 := by simp only [after]; split <;> omega
theorem after_second (t : Nat) : after (3 * t + 1) = 3 * t + 2 := by simp only [after]; split <;> omega
theorem after_third (t : Nat) : after (3 * t + 2) = 3 * t := by simp only [after]; split <;> omega
theorem swapped_first {P : Type} (c : Nat → P) (t : Nat) : swapped c (3 * t) = c (3 * t) := by
  simp only [swapped]; split <;> first | rfl | omega
theorem swapped_second {P : Type} (c : Nat → P) (t : Nat) : swapped c (3 * t + 1) = c (3 * t + 2) := by
  simp only [swapped]; split <;> first | omega | (split <;> first | rfl | omega)
theorem swapped_third {P : Type} (c : Nat → P) (t : Nat) : swapped c (3 * t + 2) = c (3 * t + 1) := by
  simp only [swapped]; split <;> first | omega | (split <;> first | rfl | omega)

/-- **4.** The pairs of a mirrored solid fit together again, so it stays closed without another look at it -/
theorem swapped_closed {P : Type} {sides : Nat} {corner : Nat → P} {pair : Nat → Nat} (c : Closed sides corner pair) :
    Closed sides (swapped corner) (swappedPair pair) := by
  obtain ⟨n, hn⟩ := c.whole
  -- a side of the new triangle runs along this side of the old one, the other way
  let flip (h : Nat) : Nat := 3 * (h / 3) + 2 - h % 3
  have flip_flip (h) : flip (flip h) = h := by simp only [flip]; omega
  have flip_in (h) (hh : h < sides) : flip h < sides := by simp only [flip]; omega
  have pairs (h) : swappedPair pair h = flip (pair (flip h)) := by simp only [swappedPair, flip]; omega
  have each (h : Nat) : ∃ t, h = 3 * t ∨ h = 3 * t + 1 ∨ h = 3 * t + 2 := ⟨h / 3, by omega⟩
  have flips (t) : flip (3 * t) = 3 * t + 2 ∧ flip (3 * t + 1) = 3 * t + 1 ∧ flip (3 * t + 2) = 3 * t := by
    simp only [flip]; omega
  have first (h) : swapped corner h = corner (after (flip h)) := by
    obtain ⟨t, e | e | e⟩ := each h <;>
      simp only [e, flips, after_first, after_second, after_third, swapped_first, swapped_second, swapped_third]
  have second (h) : swapped corner (after h) = corner (flip h) := by
    obtain ⟨t, e | e | e⟩ := each h <;>
      simp only [e, flips, after_first, after_second, after_third, swapped_first, swapped_second, swapped_third]
  refine ⟨c.whole, ?_, ?_, ?_, ?_⟩
  · intro h hh; rw [pairs]; exact flip_in _ (c.inside _ (flip_in _ hh))
  · intro h hh; rw [pairs, pairs, flip_flip, c.back _ (flip_in _ hh), flip_flip]
  · intro h hh; rw [pairs, first, flip_flip, second]; exact c.ends _ (flip_in _ hh)
  · intro h hh; rw [pairs, second, flip_flip, first]; exact c.starts _ (flip_in _ hh)

section Ring
variable {α : Type} [CommRing α]

/-- Adds up the first `n` numbers -/
def total (n : Nat) (f : Nat → α) : α := ((List.range n).map f).sum

theorem total_zero (f : Nat → α) : total 0 f = 0 := by simp [total]

theorem total_succ (n : Nat) (f : Nat → α) : total (n + 1) f = total n f + f n := by
  simp only [total, List.range_succ, List.map_append, List.map_cons, List.map_nil]
  generalize (List.range n).map f = l
  induction l with
  | nil => simp; grind
  | cons a l ih => simp only [List.cons_append, List.sum_cons, ih]; grind

theorem total_congr {n : Nat} {f g : Nat → α} (h : ∀ i, i < n → f i = g i) : total n f = total n g := by
  induction n with
  | zero => simp [total_zero]
  | succ n ih => rw [total_succ, total_succ, ih (fun i hi => h i (by omega)), h n (by omega)]

theorem total_minus (n : Nat) (f g : Nat → α) : total n (fun i => f i - g i) = total n f - total n g := by
  induction n with
  | zero => simp only [total_zero]; grind
  | succ n ih => simp only [total_succ, ih]; grind

theorem total_times (n : Nat) (k : α) (f : Nat → α) : total n (fun i => k * f i) = k * total n f := by
  induction n with
  | zero => simp only [total_zero]; grind
  | succ n ih => simp only [total_succ, ih]; grind

theorem sum_perm {a b : List α} (h : a.Perm b) : a.sum = b.sum := by
  induction h with
  | nil => rfl
  | cons _ _ ih => simp only [List.sum_cons, ih]
  | swap _ _ _ => simp only [List.sum_cons]; grind
  | trans _ _ i j => exact i.trans j

/-- Numbers may be added in the order of their partners -/
theorem total_pair {n : Nat} {pair : Nat → Nat} (inside : ∀ h, h < n → pair h < n) (back : ∀ h, h < n → pair (pair h) = h)
    (f : Nat → α) : total n (fun h => f (pair h)) = total n f := by
  have : ((List.range n).map pair).Perm (List.range n) := by
    rw [List.perm_ext_iff_of_nodup]
    · intro a
      simp only [List.mem_map, List.mem_range]
      constructor
      · rintro ⟨h, hh, rfl⟩; exact inside h hh
      · intro ha; exact ⟨pair a, inside a ha, back a ha⟩
    · rw [List.nodup_iff_pairwise_ne, List.pairwise_map]
      refine List.Pairwise.imp_of_mem ?_ List.nodup_range
      intro a b ha hb hab e
      exact hab (by rw [← back a (List.mem_range.mp ha), ← back b (List.mem_range.mp hb), e])
    · exact List.nodup_range
  have := sum_perm (this.map f)
  simpa [total, List.map_map, Function.comp_def] using this

/-- Three sides for each triangle -/
theorem total_three (n : Nat) (f : Nat → α) :
    total (3 * n) f = total n (fun t => f (3 * t) + f (3 * t + 1) + f (3 * t + 2)) := by
  induction n with
  | zero => simp [total_zero]
  | succ n ih =>
    rw [show 3 * (n + 1) = 3 * n + 1 + 1 + 1 by omega, total_succ, total_succ, total_succ, total_succ, ih]; grind

/-- Six times the volume that `n` triangles go around, measured from `o`: the sum in `volume_inside` -/
def volume6 (n : Nat) (corner : Nat → V3 α) (o : V3 α) : α :=
  total n (fun t => six o (corner (3 * t)) (corner (3 * t + 1)) (corner (3 * t + 2)))

/-- What the place `o` adds to one triangle, as a sum over its sides -/
def lean (o a b : V3 α) : α := o.dot (a.cross b)

theorem six_from (o a b c : V3 α) :
    six o a b c = six V3.zero a b c - (lean o a b + lean o b c + lean o c a) := by
  simp only [six, lean]; spell; grind

theorem lean_back (o a b : V3 α) : lean o b a = -lean o a b := by simp only [lean]; spell; grind

/-- **5.** The volume of a closed mesh does not depend on the place that it is measured from -/
theorem volume_anywhere (halves : ∀ x : α, 2 * x = 0 → x = 0) {n : Nat} {corner : Nat → V3 α} {pair : Nat → Nat}
    (c : Closed (3 * n) corner pair) (o p : V3 α) : volume6 n corner o = volume6 n corner p := by
  have none (o : V3 α) : volume6 n corner o = volume6 n corner V3.zero := by
    have sides : total (3 * n) (fun h => lean o (corner h) (corner (after h))) = 0 := by
      have there := total_pair c.inside c.back (fun h => lean o (corner h) (corner (after h)))
      have turned : total (3 * n) (fun h => lean o (corner (pair h)) (corner (after (pair h))))
          = total (3 * n) (fun h => (-1) * lean o (corner h) (corner (after h))) := by
        apply total_congr
        intro h hh
        rw [c.starts h hh, c.ends h hh, lean_back]; grind
      rw [total_times] at turned
      exact halves _ (by grind)
    have split : volume6 n corner o
        = volume6 n corner V3.zero - total (3 * n) (fun h => lean o (corner h) (corner (after h))) := by
      rw [total_three]
      simp only [volume6]
      rw [← total_minus]
      apply total_congr
      intro t _
      rw [after_first, after_second, after_third]; exact six_from o _ _ _
    rw [split, sides]; grind
  rw [none o, none p]

/-- **5.** `check/mesh.blood` measures with the first corner and two sides of each triangle, which is the same number -/
theorem six_by_sides (o a b c : V3 α) : (a.minus o).dot ((b.minus a).cross (c.minus a)) = six o a b c := by
  simp only [six]; spell; grind

/-- **3.** What becomes of the volume when a solid is moved without a mirror -/
theorem volume_moved (n : Nat) (corner : Nat → V3 α) (m : Map α) (o : V3 α) :
    volume6 n (fun h => m.point (corner h)) (m.point o) = m.det * volume6 n corner o := by
  simp only [volume6, six_moved, total_times]

/-- **3.** What becomes of it with a mirror, where `Solid.mirrored_onto` swaps two corners of each triangle -/
theorem volume_mirrored (n : Nat) (corner : Nat → V3 α) (m : Map α) (o : V3 α) :
    volume6 n (swapped (fun h => m.point (corner h))) (m.point o) = -m.det * volume6 n corner o := by
  simp only [volume6, swapped_first, swapped_second, swapped_third]
  rw [← total_times]
  apply total_congr
  intro t _
  rw [six_swapped, six_moved]; grind

end Ring

section Order
variable {α : Type} [Field α] [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

/-- **3.** `Solid.moved` keeps the outside of a solid outside, for every map that does not flatten it: it swaps the corners
just when `Affine.mirrors` says so -/
theorem stays_outside_out [DecidableLT α] (n : Nat) (corner : Nat → V3 α) (m : Map α) (o : V3 α) (flat : m.det ≠ 0)
    (out : 0 < volume6 n corner o) :
    0 < (if m.det < 0 then volume6 n (swapped (fun h => m.point (corner h))) (m.point o)
      else volume6 n (fun h => m.point (corner h)) (m.point o)) := by
  split
  · rename_i h
    rw [volume_mirrored]
    exact OrderedRing.mul_pos (by grind) out
  · rw [volume_moved]
    exact OrderedRing.mul_pos (by grind) out

end Order
end Proofs
