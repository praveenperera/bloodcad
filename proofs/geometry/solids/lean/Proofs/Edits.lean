/-!
The edits of `kernel/boolean/clean.rs` and the files below it, which change a closed surface in place

A surface is closed when each side has one partner that runs the other way between the same two places. Each edit here takes apart some
pairs and joins the sides anew. What is proven: the surface stays closed, whatever made the program choose the edit
-/

namespace Proofs.Edits

/-- `Side::after`: the next side of the same triangle -/
def after (h : Nat) : Nat := if h % 3 = 2 then h - 2 else h + 1

theorem after_three (h : Nat) : after (after (after h)) = h := by
  have m : h % 3 = 0 ∨ h % 3 = 1 ∨ h % 3 = 2 := by omega
  have a0 (k) (e : k % 3 ≠ 2) : after k = k + 1 := by simp [after, e]
  have a2 (k) (e : k % 3 = 2) : after k = k - 2 := by simp [after, e]
  rcases m with m | m | m
  · rw [a0 h (by omega), a0 (h + 1) (by omega), a2 (h + 1 + 1) (by omega)]; omega
  · rw [a0 h (by omega), a2 (h + 1) (by omega), a0 (h + 1 - 2) (by omega)]; omega
  · rw [a2 h (by omega), a0 (h - 2) (by omega), a0 (h - 2 + 1) (by omega)]; omega

theorem after_same {a b : Nat} (h : after a = after b) : a = b := by
  have := after_three a; have := after_three b; rw [h] at *; omega

/-- A surface: `lives` tells which sides are still there, `at_ h` is the place where side `h` starts, and `pair h` its partner. A side starts
where the one before it in its triangle ends -/
structure Closed {P : Type} (lives : Nat → Prop) (at_ : Nat → P) (pair : Nat → Nat) : Prop where
  inside : ∀ h, lives h → lives (pair h)
  back : ∀ h, lives h → pair (pair h) = h
  apart : ∀ h, lives h → pair h ≠ h
  starts : ∀ h, lives h → at_ (pair h) = at_ (after h)
  ends : ∀ h, lives h → at_ (after (pair h)) = at_ h

/-- `link`: two sides become partners of each other -/
def link (pair : Nat → Nat) (a b : Nat) : Nat → Nat := fun h => if h = a then b else if h = b then a else pair h

variable {P : Type} {lives : Nat → Prop} {at_ : Nat → P} {pair : Nat → Nat}

/-- **`untangle` keeps the surface closed.** Two edges `a` and `b` lead from one place to another one, the same for both. Their four sides are joined the
other way round, which cuts the surface along the two edges -/
theorem untangle_closed (c : Closed lives at_ pair) {a b : Nat} (la : lives a) (lb : lives b) (start : at_ a = at_ b)
    (end_ : at_ (after a) = at_ (after b)) (apart : a ≠ b) (other : pair a ≠ b) :
    Closed lives at_ (link (link pair a (pair b)) b (pair a)) := by
  have aa := c.back a la
  have bb := c.back b lb
  have pa := c.inside a la
  have pb := c.inside b lb
  have sa := c.starts a la
  have sb := c.starts b lb
  have ea := c.ends a la
  have eb := c.ends b lb
  have na := c.apart a la
  have nb := c.apart b lb
  have ab : pair b ≠ a := fun e => other (by rw [← e, bb])
  have pp : pair a ≠ pair b := fun e => apart (by rw [← aa, e, bb])
  -- what the partner of each side is now
  have at_a : link (link pair a (pair b)) b (pair a) a = pair b := by simp only [link]; grind
  have at_b : link (link pair a (pair b)) b (pair a) b = pair a := by simp only [link]; grind
  have at_pa : link (link pair a (pair b)) b (pair a) (pair a) = b := by simp only [link]; grind
  have at_pb : link (link pair a (pair b)) b (pair a) (pair b) = a := by simp only [link]; grind
  have at_other : ∀ h, h ≠ a → h ≠ b → h ≠ pair a → h ≠ pair b → link (link pair a (pair b)) b (pair a) h = pair h := by
    intro h; simp only [link]; grind
  have ways : ∀ h, h = a ∨ h = b ∨ h = pair a ∨ h = pair b ∨ (h ≠ a ∧ h ≠ b ∧ h ≠ pair a ∧ h ≠ pair b) := by intro h; grind
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> intro h lh <;> rcases ways h with e | e | e | e | ⟨x, y, z, w⟩
  all_goals first
    | subst h
    | skip
  all_goals first
    | (rw [at_a]; first | assumption | grind)
    | (rw [at_b]; first | assumption | grind)
    | (rw [at_pa]; first | assumption | grind)
    | (rw [at_pb]; first | assumption | grind)
    | skip
  · rw [at_other h x y z w]; exact c.inside h lh
  · have i := c.inside h lh
    have j := c.back h lh
    rw [at_other h x y z w, at_other (pair h) (by grind) (by grind) (by grind) (by grind), j]
  · rw [at_other h x y z w]; exact c.apart h lh
  · rw [at_other h x y z w]; exact c.starts h lh
  · rw [at_other h x y z w]; exact c.ends h lh

/-- **Two triangles that lie back to back can go.** Each side of the one is the partner of a side of the other, so nobody else misses them -/
theorem back_to_back_closed (c : Closed lives at_ pair) (gone : Nat → Prop) (both : ∀ h, lives h → (gone (pair h) ↔ gone h)) :
    Closed (fun h => lives h ∧ ¬gone h) at_ pair :=
  ⟨fun h l => ⟨c.inside h l.1, fun g => l.2 ((both h l.1).mp g)⟩, fun h l => c.back h l.1, fun h l => c.apart h l.1, fun h l => c.starts h l.1, fun h l => c.ends h l.1⟩

/-- **A point can go anywhere without opening the surface.** `fan` are the sides that start at it. It has to hold with every side the next one around the
point, as `Workshop::fan` collects them -/
theorem moved_closed (c : Closed lives at_ pair) (fan : Nat → Prop) [DecidablePred fan] (goal : P)
    (whole : ∀ h, lives h → (fan (after (pair h)) ↔ fan h)) :
    Closed lives (fun h => if fan h then goal else at_ h) pair := by
  refine ⟨c.inside, c.back, c.apart, ?_, ?_⟩ <;> intro h l
  · have w := whole (pair h) (c.inside h l)
    rw [c.back h l] at w
    simp only [w, c.starts h l]
  · simp only [whole h l, c.ends h l]

/-- **An edge without length can go with both of its triangles**, as in `close_edge`. `a` is the edge, `b` and `d` the two other sides of its triangle, and `x`, `y`
and `z` the same on the other side. The partners of `b` and `d` lie on each other, and so do those of `y` and `z`, and they are joined. This is about two triangles that share
only that edge -/
theorem edge_closed (c : Closed lives at_ pair) {a x : Nat} (la : lives a) (e : pair a = x)
    (own : lives (after a) ∧ lives (after (after a)) ∧ lives (after x) ∧ lives (after (after x)))
    (nowhere : at_ a = at_ (after a))
    (gone : Nat → Prop) (is_gone : ∀ h, gone h ↔ h = a ∨ h = after a ∨ h = after (after a) ∨ h = x ∨ h = after x ∨ h = after (after x))
    (out : ¬gone (pair (after a)) ∧ ¬gone (pair (after (after a))) ∧ ¬gone (pair (after x)) ∧ ¬gone (pair (after (after x)))) :
    Closed (fun h => lives h ∧ ¬gone h) at_
      (link (link pair (pair (after a)) (pair (after (after a)))) (pair (after x)) (pair (after (after x)))) := by
  have ax := c.apart a la
  have lx := c.inside a la
  have xa := c.back a la
  rw [e] at ax lx xa
  obtain ⟨lb, ld, ly, lz⟩ := own
  have a3 := after_three a
  have x3 := after_three x
  have same := @after_same
  generalize hb : after a = b at *
  generalize hd : after b = d at *
  generalize hy : after x = y at *
  generalize hz : after y = z at *
  have bb := c.back b lb
  have dd := c.back d ld
  have yy := c.back y ly
  have zz := c.back z lz
  obtain ⟨ob, od, oy, oz⟩ := out
  have not_xb : x ≠ b := by grind
  have not_xd : x ≠ d := by grind
  have six : a ≠ b ∧ a ≠ d ∧ b ≠ d ∧ x ≠ y ∧ x ≠ z ∧ y ≠ z ∧ a ≠ y ∧ a ≠ z ∧ b ≠ y ∧ b ≠ z ∧ d ≠ y ∧ d ≠ z := by grind [after]
  have four : pair b ≠ pair d ∧ pair b ≠ pair y ∧ pair b ≠ pair z ∧ pair d ≠ pair y ∧ pair d ≠ pair z ∧ pair y ≠ pair z := by grind
  -- what the partner of each side is now
  generalize hq : link (link pair (pair b) (pair d)) (pair y) (pair z) = q
  have at_b : q (pair b) = pair d := by rw [← hq]; simp only [link]; grind
  have at_d : q (pair d) = pair b := by rw [← hq]; simp only [link]; grind
  have at_y : q (pair y) = pair z := by rw [← hq]; simp only [link]; grind
  have at_z : q (pair z) = pair y := by rw [← hq]; simp only [link]; grind
  have at_other : ∀ h, h ≠ pair b → h ≠ pair d → h ≠ pair y → h ≠ pair z → q h = pair h := by
    intro h; rw [← hq]; simp only [link]; grind
  have ways : ∀ h, h = pair b ∨ h = pair d ∨ h = pair y ∨ h = pair z ∨ (h ≠ pair b ∧ h ≠ pair d ∧ h ≠ pair y ∧ h ≠ pair z) := by intro h; grind
  have ib := c.inside b lb
  have id := c.inside d ld
  have iy := c.inside y ly
  have iz := c.inside z lz
  have sb := c.starts b lb
  have sd := c.starts d ld
  have sy := c.starts y ly
  have sz := c.starts z lz
  have eb := c.ends b lb
  have ed := c.ends d ld
  have ey := c.ends y ly
  have ez := c.ends z lz
  have sa := c.starts a la
  have ea := c.ends a la
  have stays : ∀ h, lives h → ¬gone h → h ≠ pair b → h ≠ pair d → h ≠ pair y → h ≠ pair z → ¬gone (pair h) := by
    intro h lh g n1 n2 n3 n4 bad
    have := c.back h lh
    grind
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> rintro h ⟨lh, g⟩ <;> rcases ways h with e | e | e | e | ⟨n1, n2, n3, n4⟩
  all_goals first
    | rw [at_other h n1 n2 n3 n4]
    | subst h
  all_goals first
    | (rw [at_b]; first | exact ⟨by assumption, by assumption⟩ | assumption | grind)
    | (rw [at_d]; first | exact ⟨by assumption, by assumption⟩ | assumption | grind)
    | (rw [at_y]; first | exact ⟨by assumption, by assumption⟩ | assumption | grind)
    | (rw [at_z]; first | exact ⟨by assumption, by assumption⟩ | assumption | grind)
    | skip
  · exact ⟨c.inside h lh, stays h lh g n1 n2 n3 n4⟩
  · have back := c.back h lh
    rw [at_other (pair h) (by grind) (by grind) (by grind) (by grind), back]
  · exact c.apart h lh
  · exact c.starts h lh
  · exact c.ends h lh

/-- **`swap_edge` keeps the surface closed.** Triangles `a b c` and `b a d` become `a d c` and `d b c`. `leaves` are the sides that start at the tip `c`, as `Workshop::fan`
collects them. None of them may lead to `d`, and `c` may not be `d`. Without the first the new edge could be there already, and without the second it would have no length -/
theorem swap_closed (c : Closed lives at_ pair) {h g h1 h2 g1 g2 : Nat} (l : lives h) (e : pair h = g)
    (e1 : after h = h1) (e2 : after h1 = h2) (e3 : after g = g1) (e4 : after g1 = g2)
    (own : lives h1 ∧ lives h2 ∧ lives g1 ∧ lives g2)
    (leaves : Nat → Prop) (whole : ∀ k, lives k → (leaves (after (pair k)) ↔ leaves k)) (tip : leaves h2)
    (none_there : ∀ k, lives k → leaves k → at_ (after k) ≠ at_ g2) (two : at_ h2 ≠ at_ g2) :
    Closed lives (fun k => if k = h1 then at_ g2 else if k = g1 then at_ h2 else at_ k)
      (link (link (link pair h (pair g1)) g (pair h1)) h1 g1) := by
  obtain ⟨l1, l2, m1, m2⟩ := own
  have lg := c.inside h l
  have gh := c.back h l
  have hg := c.apart h l
  rw [e] at lg gh hg
  have e5 : after h2 = h := by rw [← e2, ← e1, after_three]
  have e6 : after g2 = g := by rw [← e4, ← e3, after_three]
  have same := @after_same
  have six : h ≠ h1 ∧ h ≠ h2 ∧ h1 ≠ h2 ∧ g ≠ g1 ∧ g ≠ g2 ∧ g1 ≠ g2 := by grind [after]
  have s := c.starts h l
  have t := c.ends h l
  rw [e] at s t
  rw [e3] at t
  rw [e1] at s
  -- the sides that lie across the two edges that change hands
  have pb := c.back h1 l1
  have pa := c.back g1 m1
  have ib := c.inside h1 l1
  have ia := c.inside g1 m1
  have nb := c.apart h1 l1
  have na := c.apart g1 m1
  have sb := c.starts h1 l1
  have sa := c.starts g1 m1
  have eb := c.ends h1 l1
  have ea := c.ends g1 m1
  rw [e2] at sb
  rw [e4] at sa
  have apart : h1 ≠ g ∧ h2 ≠ g ∧ g1 ≠ h ∧ g2 ≠ h := by grind
  have apart2 : h1 ≠ g1 ∧ h1 ≠ g2 ∧ h2 ≠ g1 ∧ h2 ≠ g2 := by grind
  have no_loop : pair g1 ≠ h1 := by
    intro x
    have w := whole g1 m1
    rw [x, e2] at w
    exact none_there g1 m1 (w.mp tip) (by rw [e4])
  have no_loop2 : pair h1 ≠ g1 := fun x => no_loop (by rw [← x, pb])
  have not_far : pair h1 ≠ g2 := by grind
  have not_tip : pair g1 ≠ h2 := by grind
  have more : pair h1 ≠ h ∧ pair h1 ≠ g ∧ pair g1 ≠ h ∧ pair g1 ≠ g ∧ pair h1 ≠ pair g1 := by grind
  generalize hq : link (link (link pair h (pair g1)) g (pair h1)) h1 g1 = q
  have q0 : q h = pair g1 := by rw [← hq]; simp only [link]; grind
  have q1 : q g = pair h1 := by rw [← hq]; simp only [link]; grind
  have q2 : q (pair g1) = h := by rw [← hq]; simp only [link]; grind
  have q3 : q (pair h1) = g := by rw [← hq]; simp only [link]; grind
  have q4 : q h1 = g1 := by rw [← hq]; simp only [link]; grind
  have q5 : q g1 = h1 := by rw [← hq]; simp only [link]; grind
  have at_other : ∀ k, k ≠ h → k ≠ g → k ≠ pair g1 → k ≠ pair h1 → k ≠ h1 → k ≠ g1 → q k = pair k := by
    intro k; rw [← hq]; simp only [link]; grind
  have ways : ∀ k, k = h ∨ k = g ∨ k = pair g1 ∨ k = pair h1 ∨ k = h1 ∨ k = g1 ∨
      (k ≠ h ∧ k ≠ g ∧ k ≠ pair g1 ∧ k ≠ pair h1 ∧ k ≠ h1 ∧ k ≠ g1) := by intro k; grind
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> intro k lk <;> rcases ways k with x | x | x | x | x | x | ⟨n1, n2, n3, n4, n5, n6⟩
  all_goals first
    | (have b := c.back k lk
       have i := c.inside k lk
       have a := c.apart k lk
       have st := c.starts k lk
       have en := c.ends k lk
       have := at_other k n1 n2 n3 n4 n5 n6
       have := at_other (pair k)
       grind)
    | (subst x; grind)

/-! ## Points with one fan each -/

/-- What `Draft::part_fans` does to the number of a point. `fan h` names the fan that side `h` is in, `is_new` tells whether some triangle of a fan is marked, and `fresh`
is the number that a fan gets -/
def parted {F : Type} (fan : Nat → F) (is_new : F → Prop) [DecidablePred is_new] (fresh : F → Nat) (corner : Nat → Nat) (h : Nat) : Nat :=
  if is_new (fan h) then fresh (fan h) else corner h

/-- **After `Draft::part_fans`, which a Boolean calls before it cleans anything, each point belongs to one fan**, also where two surfaces meet in a point or along an edge. It takes that new numbers were free and differ, and that
the fans without a new triangle, which come from solids, had points of their own already -/
theorem one_fan_each {F : Type} (fan : Nat → F) (is_new : F → Prop) [DecidablePred is_new] (fresh : F → Nat) (corner : Nat → Nat) (many : Nat)
    (known : ∀ h, corner h < many) (free : ∀ f, many ≤ fresh f) (differ : ∀ f g, fresh f = fresh g → f = g)
    (old : ∀ h k, ¬is_new (fan h) → ¬is_new (fan k) → (corner h = corner k ↔ fan h = fan k)) (h k : Nat) :
    parted fan is_new fresh corner h = parted fan is_new fresh corner k ↔ fan h = fan k := by
  have a := known h; have b := known k; have x := free (fan h); have y := free (fan k)
  have z := differ (fan h) (fan k); have w := old h k
  unfold parted; split <;> split <;> grind

end Proofs.Edits
