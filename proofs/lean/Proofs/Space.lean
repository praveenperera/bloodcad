/-!
Points and straight maps of space, written down as in `cad/math.blood` and `cad/affine.blood`

`α` is any commutative ring, so all of this holds for the real numbers and for the rationals. It does not hold for the
64-bit numbers of the program, which round
-/

open Lean.Grind

namespace Proofs

/-- `cad.V3` -/
structure V3 (α : Type) where
  x : α
  y : α
  z : α
deriving DecidableEq, Repr

@[ext] theorem V3.ext {α : Type} {a b : V3 α} (hx : a.x = b.x) (hy : a.y = b.y) (hz : a.z = b.z) : a = b := by
  cases a; cases b; simp_all

section Ring
variable {α : Type} [CommRing α]

def V3.zero : V3 α := ⟨0, 0, 0⟩
def V3.plus (a b : V3 α) : V3 α := ⟨a.x + b.x, a.y + b.y, a.z + b.z⟩
def V3.minus (a b : V3 α) : V3 α := ⟨a.x - b.x, a.y - b.y, a.z - b.z⟩
def V3.times (a : V3 α) (k : α) : V3 α := ⟨a.x * k, a.y * k, a.z * k⟩
def V3.dot (a b : V3 α) : α := a.x * b.x + a.y * b.y + a.z * b.z
def V3.cross (a b : V3 α) : V3 α :=
  ⟨a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x⟩

/-- `cad.Affine`: the images of the three axes and of the origin -/
structure Map (α : Type) where
  x : V3 α
  y : V3 α
  z : V3 α
  origin : V3 α
deriving DecidableEq, Repr

omit [CommRing α] in
@[ext] theorem Map.ext {m n : Map α} (hx : m.x = n.x) (hy : m.y = n.y) (hz : m.z = n.z) (ho : m.origin = n.origin) :
    m = n := by
  cases m; cases n; simp_all

/-- `Affine.vector` -/
def Map.vector (m : Map α) (v : V3 α) : V3 α := ((m.x.times v.x).plus (m.y.times v.y)).plus (m.z.times v.z)
/-- `Affine.point` -/
def Map.point (m : Map α) (p : V3 α) : V3 α := (m.vector p).plus m.origin
/-- `Affine.then` -/
def Map.next (first next : Map α) : Map α :=
  ⟨next.vector first.x, next.vector first.y, next.vector first.z, next.point first.origin⟩
/-- `Affine.about` -/
def Map.about (m : Map α) (center : V3 α) : Map α := { m with origin := center.minus (m.vector center) }
/-- `Affine.identity` -/
def Map.still : Map α := ⟨⟨1, 0, 0⟩, ⟨0, 1, 0⟩, ⟨0, 0, 1⟩, V3.zero⟩
/-- What `Affine.mirrors` compares with zero -/
def Map.det (m : Map α) : α := (m.x.cross m.y).dot m.z

/-- How `Affine.turn` moves one axis: the part along `d` stays, and the rest turns -/
def turned (s c : α) (d v : V3 α) : V3 α :=
  ((v.times c).plus ((d.cross v).times s)).plus (d.times (d.dot v * (1 - c)))
/-- `Affine.turn`, with the sine and the cosine of its angle -/
def turn (s c : α) (d through : V3 α) : Map α :=
  Map.about ⟨turned s c d ⟨1, 0, 0⟩, turned s c d ⟨0, 1, 0⟩, turned s c d ⟨0, 0, 1⟩, V3.zero⟩ through

/-- `Affine.mirror`, for a plane through `through` with the normal `n` -/
def mirror (n through : V3 α) : Map α :=
  Map.about
    ⟨V3.minus ⟨1, 0, 0⟩ (n.times (2 * n.x)), V3.minus ⟨0, 1, 0⟩ (n.times (2 * n.y)), V3.minus ⟨0, 0, 1⟩ (n.times (2 * n.z)),
      V3.zero⟩ through

/-- Whether a map keeps every length and every angle -/
def Map.Rigid (m : Map α) : Prop := ∀ v w : V3 α, (m.vector v).dot (m.vector w) = v.dot w

macro "spell" : tactic => `(tactic|
  simp only [turn, turned, mirror, Map.about, Map.vector, Map.point, Map.next, Map.still, Map.det, V3.zero,
    V3.plus, V3.minus, V3.times, V3.dot, V3.cross] at *)

/-- `Affine.then` does the first map and then the next one -/
theorem point_next (m n : Map α) (p : V3 α) : (m.next n).point p = n.point (m.point p) := by
  ext <;> spell <;> grind

/-- Two maps after each other multiply how much they change a volume, and whether they mirror -/
theorem det_next (m n : Map α) : (m.next n).det = m.det * n.det := by spell; grind

/-- **1.** Turning back undoes a turn around any axis -/
theorem turn_back (s c : α) (d o : V3 α) (hd : d.dot d = 1) (h : s * s + c * c = 1) :
    (turn s c d o).next (turn (-s) c d o) = Map.still := by
  ext <;> spell <;> grind

/-- **1.** A turn keeps lengths and angles -/
theorem turn_rigid (s c : α) (d o : V3 α) (hd : d.dot d = 1) (h : s * s + c * c = 1) : (turn s c d o).Rigid := by
  intro v w; spell; grind

/-- **1.** A turn does not mirror -/
theorem turn_det (s c : α) (d o : V3 α) (hd : d.dot d = 1) (h : s * s + c * c = 1) : (turn s c d o).det = 1 := by
  spell; grind

/-- **2.** A mirror undoes itself -/
theorem mirror_back (n o : V3 α) (hn : n.dot n = 1) : (mirror n o).next (mirror n o) = Map.still := by
  ext <;> spell <;> grind

/-- **2.** A mirror keeps lengths and angles -/
theorem mirror_rigid (n o : V3 α) (hn : n.dot n = 1) : (mirror n o).Rigid := by
  intro v w; spell; grind

/-- **2.** A mirror turns every triangle around -/
theorem mirror_det (n o : V3 α) (hn : n.dot n = 1) : (mirror n o).det = -1 := by spell; grind

/-- Six times the volume of the pyramid from `o` to a triangle, as `volume_inside` in `cad/solid.blood` adds it up -/
def six (o a b c : V3 α) : α := (a.minus o).dot ((b.minus o).cross (c.minus o))

/-- **3.** A map changes the volume of every pyramid by the same factor, which is its `det` -/
theorem six_moved (m : Map α) (o a b c : V3 α) :
    six (m.point o) (m.point a) (m.point b) (m.point c) = m.det * six o a b c := by
  simp only [six]; spell; grind

/-- **3.** Swapping two corners of a triangle, as `Solid.mirrored_onto` does, turns the sign around -/
theorem six_swapped (o a b c : V3 α) : six o a c b = -six o a b c := by simp only [six]; spell; grind

end Ring
end Proofs
