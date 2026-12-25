/-!
Random numbers that are the same every time
-/

/-- Random numbers that are the same every time -/
abbrev Dice := StateM UInt64

def next : Dice Nat := do
  let s := (← get) + 0x9e3779b97f4a7c15
  set s
  let x := (s ^^^ (s >>> 30)) * 0xbf58476d1ce4e5b9
  let x := (x ^^^ (x >>> 27)) * 0x94d049bb133111eb
  return (x ^^^ (x >>> 31)).toNat
def below (n : Nat) : Dice Nat := return (← next) % n
def onceIn (n : Nat) : Dice Bool := return (← below n) = 0
def pick [Inhabited α] (l : List α) : Dice α := return l.getD (← below l.length) default
