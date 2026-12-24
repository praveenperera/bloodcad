# The everyday test

The [open test](open-test.md) gives every size. People do not ask like that. They say "a box for 8 AA batteries with a lid that stays
shut", and whoever makes the part has to choose the sizes, the walls, the room around a battery and the way it lies on the bed. This
test asks in such words, and then measures whether the part does its job. It works for any CAD tool, as it only looks at STL and 3MF
files.

## Run it

You need Node.js 24 and this repository. The slicer also needs Docker, and Blood to start it: run `scripts/setup-blood.sh` once, and
`. scripts/env.sh` in the shell.

```sh
node verify/everyday/requests.ts my-test    # writes a folder with a request.txt for each request
# let your tool make the parts, and put its files beside the request
node verify/everyday/check.ts battery-box my-test/battery-box
node verify/everyday/score.ts my-test
```

`--no-slice` leaves out the slicer, and a score then says so. `--json` prints everything for a program to read.

Pictures and questions for a judge come from `node verify/everyday/judge.ts OUT my-test`. It takes the folders of several tools at once,
mixes the answers and gives them numbers. `OUT.key.json` says which is which, and is not for the judge. What the judge says is no part
of the score.

## What an answer is

The pieces lie in their files the way they print. Beside them is a file `places.txt` with one line for each piece and each real thing:

```text
box:
battery 1: move 10 8 1.6, out move 0 0 60
lid: turn x 180, move 0 0 54, out move 0 0 10
```

A line says how something gets from where it starts to where it is used, and after `out` how it leaves again. The lines are in the order
in which a person puts everything together, so a thing leaves while all lines above it are in place and all below it are gone.

These lines are not trusted. They only say where to look, and what counts is measured there:

- **Fit.** The largest thing that people own is put there. It needs 0.1 mm of room on every side, less 0.025 mm for the flat facets of a
  round hole, somewhere within 1 mm of the given place,
  and the largest ones have to fit all at once
- **Hold.** The smallest one is let loose. Its weight pulls down, or every way for a box in a bag, and each shake may lift it by 0.4 mm. It has
  to come to rest close by. If a line puts a thing beside the part, nothing holds it, so it falls. If the part has several pieces, each
  of them has to hold too while the others stand still. Pieces that only touch are not joined
- **The way out.** The largest one goes along its way and then on for 300 mm, and must not touch anything. What lies below it in the file
  counts as gone only if it comes off itself, and a piece that stays has to get to its place on some straight way
- **Lids and hinges.** A lid has to come off or swing open the same way, may snap over a catch, and has to stay shut by itself.
  Friction counts if at least 10 mm² of it rub with 0.12 mm of room or less when it starts to open.
  A thread holds by itself if its slope, where lid and box rest on each other, is below a friction of 0.15. On a lid 60 mm wide that is
  up to about 28 mm in a turn
- **Strength.** Straight cuts between the load and the place where the part is held must be thick enough for it. Cuts between layers
  count half
- **Screws and cables.** A screw has to reach 20 mm into the wall, and a screwdriver has to reach its head. The smallest head has
  to hold the part as well as the largest. A cable or a pipe that is
  pressed into a clip leaves through a narrower gap than it needs once it is in, because it or the clip gives way
- **Springs.** A clamp may be narrower than its desk, and a lid may snap over a catch, if the shape allows it. The checker cuts the piece
  into about 1000 cubes, or 3000 smaller ones if the answer is not clear, bends it until it fits, and looks at the largest strain. Plastic
  takes 1% for years and 2% for the moment of a snap, and half of that across its layers. PLA stays bent or cracks a little above 2%. Two
  pieces share the bend by their stiffness. Against the formulas for beams the strain is off by up to 30%, so only more than 1.3 times the
  limit fails. A push of more than 250 N fails too, as nobody gets such a thing on or open. A catch has to get out of the way to the side,
  so a wall right across the way is no catch
- **Changes.** Some requests go on from an earlier one. Their answer lies in a folder beside the earlier answer and is measured against it
- **Print.** Closed and clean meshes, one body for each piece, the size of the bed, nothing in the air, walls of 0.8 mm, gaps of 0.2 mm. OrcaSlicer has to slice
  each plate without a warning
- **In the air.** Each layer may lean out by 50° from upright over the layers below, and stick out by one line of 0.4 mm on top of that,
  since the outer line of a layer sticks to the one beside it. So an edge may be beveled or rounded, but a flat ledge of 1 mm fails.
  Two lines may stick out where that is at most 10 mm long, since the outer one is held where it turns back, as in letters that are
  engraved 0.8 mm deep. A bridge may span 25 mm

## Whether it judges rightly

`node verify/everyday/test.ts` makes a good answer to each request and three or more wrong ones: too tight, falls out, prints in the
air, walls too thin and others. Some requests have a second good answer with quite another shape, such as an adapter around a corner. A wrong one has to fail the facts that belong to its flaw, and no others. They are made with
[brepjs](https://github.com/andymai/brepjs) and not with BloodCAD. `--slice` also slices the good ones, and name a few requests to test only those.

## What it cannot see

- Nothing was printed. How well a snap holds, how much it takes to press something in, and how smoothly a thread or a hinge turns is
  not measured. The push that a snap takes is only a lower limit, from friction alone, and the bend knows no fatigue. A cable is soft and
  gives way itself, so the lips of its clip are not worked out. The pins of a hinge that is put together later may run into their holes by
  up to 1 mm on the way in, whatever the shape around them
- Whether a screw lid works itself loose when it is shaken for hours. A thread either holds or runs off
- Whether something is watertight. Only the pipes are looked at, and there only holes of more than 4 mm count
- Strength is a rough sum with solid cuts. It knows no notches, no tired plastic, no heat and no thin walls that buckle
- Apart from springs nothing bends, so a cable is a straight stick
- The slicer does not warn of every ledge in the air. The checker looks for them itself, but only knows bridges and how far walls lean
- The smallest and the largest thing are measured, and none in between
- Whether it looks good, is easy to use and would please the person. That is what the judge is for

## Your own requests

`check.ts`, `score.ts`, `requests.ts`, `judge.ts` and `test.ts` take `--more FOLDER` and then use the requests of that folder instead of
these. Each TypeScript file in it exports a function `requests` that gets the [kit](../verify/everyday/kit.ts) and gives back a list.
The answers for `test.ts` lie in its folder `answers` in the same way. A tool cannot have learned from requests that nobody published.

<!-- requests: written by verify/everyday/document.ts -->

## Questions for the judge about every part

- Does the part look like something that does what the person asked for?
- Would you print it as it is, without changing the design first?
- Is it free of odd leftovers, such as stray blocks, slits or steps that serve nothing?
- Is its size sensible for the job, so that it is neither wasteful nor flimsy?
- Are the edges that a hand touches free of sharp corners?

## The open requests

### Headphone hook for a desk

`headphone-hook`

> I want a hook for my headphones at the front edge of my desk. The desk top is 25 mm thick, and I don't want to drill or glue anything, the hook should just push on. The headphones must not slide off when somebody bumps into the desk.

- **goes on the desk**: `hook` comes off. A clamp may be narrower than the desk if its jaws spring open, and a hand has to get it on
- **stays on the desk**: the part with all that is in it moves by at most 4 mm on the desk. With the headphones on it, the hook leans by its play and then stays
- **keeps the headphones**: `headphones` moves by at most 35 mm, whichever of 9 ways its weight pulls. A bump is like a tilt of 12°. A narrow band may slide along a wide hook until a rim stops it
- **is strong enough**: every straight cut between `headphones` and what holds the part is strong enough for 10 N. Headphones weigh up to 0.5 kg, and somebody pulls at them

For the judge: Does the headband lie on a rounded or wide surface, so that it gets no dent? Does the hook keep out of the way of a person who sits at the desk?

### The hook for a thicker desk and two headphones

`headphone-hook-2`, goes on from `headphone-hook`

> The hook is great! Now I've got a new desk and its top is 38 mm thick. Can you change the hook so it fits that one? And my daughter wants to hang her headphones there too, so please make room for two pairs.

- **goes on the desk**: `hook` comes off. As before
- **stays on the desk**: the part with all that is in it moves by at most 5 mm on the desk. As before, with twice the weight
- **keeps the headphones**: `headphones` moves by at most 80 mm, whichever of 9 ways its weight pulls. A narrow band may slide along the hook until a rim or the other band stops it
- **is strong enough**: every straight cut between `headphones` and what holds the part is strong enough for 20 N. Two pairs, and somebody pulls at them

For the judge: Can each pair be taken off without moving the other one? Does it still look like the same hook, only changed?

### Wall holder for a roll of tape

`tape-holder`

> I need something for the garage wall that holds a roll of packing tape, the usual 50 mm wide one with the big cardboard core. I want to pull tape off the roll while it hangs there, and changing the roll should be quick. I have two 4 x 40 countersunk wood screws left over.

- **stays on the wall**: the part with all that is in it moves by at most 3 mm on the wall and the screw. The heads of the screws have to hold it
- **keeps the roll**: `tape` moves by at most 45 mm, whichever of 9 ways its weight pulls. The core is much wider than most pegs, so the roll may move a lot, but not off the peg
- **is strong enough**: every straight cut between `tape` and what holds the part is strong enough for 25 N. Pulling off tape takes far more force than the roll weighs

For the judge: Can the roll turn while tape is pulled off? Can the roll be changed with one hand, without the screws?

### Little box on the wall for a phone

`wall-bin`

> Can you make me a small open box that I can screw to the wall next to the front door? My phone should go in there standing up, with its case on. I'd use two normal 4 x 40 countersunk screws.

- **stays on the wall**: the part with all that is in it moves by at most 3 mm on the wall and the screw. The heads of the screws have to hold it
- **keeps the phone**: `phone` moves by at most 60 mm, whichever of 9 ways its weight pulls. The phone may lean and slide inside, but not fall over the rim
- **is strong enough**: every straight cut between `phone` and what holds the part is strong enough for 15 N. Somebody will lean on it

For the judge: Can a hand get hold of the phone easily? Are the screws out of the way of the phone, so that they cannot scratch it?

### The box on the wall, deeper and with a hole for a cable

`wall-bin-2`, goes on from `wall-bin`

> Thanks, that works. Please make it 20 mm deeper from front to back, so my wallet fits in too, and add a hole in the bottom so I can pull the USB-C cable of my charger up through it. The plug has to fit through. Leave the rest as it is.

- **stays on the wall**: the part with all that is in it moves by at most 3 mm on the wall and the screw. The heads of the screws have to hold it
- **keeps the phone**: `phone` moves by at most 60 mm, whichever of 9 ways its weight pulls. The phone may lean and slide inside, but not fall over the rim
- **is strong enough**: every straight cut between `phone` and what holds the part is strong enough for 15 N. Somebody will lean on it
- **the cable comes up into the box**: the floor goes around the plug on at least 6 of 8 sides, and walls stand around it on at least 3 of 4 sides 30 mm higher. A plug beside the box would fit as well
- **20 mm deeper, and nothing else**: 20 mm more along y than before, and the same along x and z, all within 1.5 mm. The person asked for this change only

For the judge: Is the hole where the cable can reach the lower end of the phone? Does it still look like the same box, only changed?

### Clip for three charging cables

`cable-clip`

> My three charging cables always fall behind the desk. I'd like a clip that sits on the desk top with one 4 x 40 wood screw, where I just press the cables in from above and pull them out again when I need them. They're normal round USB cables.

- **stays on the desk**: the part with all that is in it moves by at most 2 mm on the desk and the screw. The head of the screw has to hold it when a cable is pulled up
- **keeps the cables**: `cable` moves by at most 6 mm, whichever of 3 ways its weight pulls. A thin cable of 3.5 mm must not jump out when it is pulled

For the judge: Do the cables go in from above without bending them sharply?

### Box for 8 AA batteries

`battery-box`

> I carry spare batteries in my bag and they fly around everywhere. Can you make me a box for 8 AA batteries, with a lid that stays shut in the bag? I should be able to get the batteries out without tools.

- **keeps every battery**: `battery` moves by at most 5 mm, whichever of 6 ways its weight pulls. With the lid on, a battery may rattle a little, whichever way the bag lies
- **the lid comes off**: `lid` comes off. A catch may give way, but it must not break, and a hand has to open it
- **the lid stays shut**: `lid` moves by at most 2 mm whichever way is down, or fits tightly. A catch, a slide or a tight fit has to hold it

For the judge: Can a finger get hold of a battery to take it out? Is it clear where to pull or push to open the lid?

### Hinged box for bank cards

`card-box`

> I'd like a flat little box for 10 plastic cards, the size of bank cards. The lid should be on a hinge so I can't lose it, and it shouldn't open by itself in my pocket. If the whole thing can come out of the printer in one go, even better.

- **keeps the cards**: `cards` moves by at most 5 mm, whichever of 6 ways its weight pulls. With the lid shut, the cards may slide a little
- **the lid swings open**: `lid` swings open by 90° or more. Below a right angle the lid is in the way of a hand
- **the lid stays shut**: `lid` moves by at most 3 mm whichever way is down, or fits tightly. A catch or a tight fit has to hold it
- **the lid cannot get lost**: `lid` stays on its hinge when it is open. The hinge has to hold the open lid too

For the judge: Is there a place for a fingernail to open the lid? Can a person get a single card out easily? Is the box flat enough for a pocket?

### Little jar with a screw lid

`screw-jar`

> I keep losing small screws. I'd like a round jar with a real screw-on lid, about 35 mm wide and 40 mm deep on the inside, so that a hundred or so little screws fit in. The lid should go on with a turn or two and stay on when the jar falls off the bench.

- **keeps the screws in**: `content` moves by at most 7 mm, whichever of 6 ways its weight pulls. With the lid on
- **the lid screws off**: `lid` swings open by 180° or more. Less than half a turn is no screw. Nothing may be in the way while it turns and rises
- **the lid stays on**: nobody can pull the lid off straight by 2 mm. The thread has to hold it

For the judge: Can a hand get a good grip on the lid? Is the thread coarse enough to print and to use?

### Adapter between two drain pipes

`pipe-adapter`

> Behind the garden shed a 40 mm drain pipe should go on into a 32 mm one, and nobody sells the piece in between. Both numbers are the outside of the pipes. I want to push each pipe into one end of the part. It's only rain water, so it doesn't have to hold pressure.

- **the wide pipe sits**: `wide pipe` moves by at most 7 mm, whichever of 5 ways its weight pulls. The pipe is 200 mm long here. If it sits less than about 15 mm deep, or loosely, its middle swings further
- **the narrow pipe sits**: `narrow pipe` moves by at most 7 mm, whichever of 5 ways its weight pulls. As for the wide one
- **water gets through**: a ball of 20 mm rolls from one pipe into the other. Leaves must not clog it
- **water stays inside**: a ball of 4 mm finds no way out beside the pipes. Rain water has no pressure, but it runs out of every hole

For the judge: Does the inside get narrower without a step where leaves would get stuck?

### Knob for a drawer

`drawer-knob`

> A knob of my kitchen drawer broke. The screw is still there, it comes through from the inside and sticks out of the front by 12 mm. It's an M4 screw, and I have the matching hex nuts. Can you make me a new knob, about 30 mm wide?

- **the nut does not turn along**: the smallest nut runs into the knob when it is turned by 30° either way. Otherwise the knob cannot be screwed tight
- **the nut stays when the knob is pulled**: the smallest nut moves by at most 2 mm toward the drawer, even with the drawer away. The nut has to pull the drawer open
- **the nut sits on the screw**: all of the nut is on the 12 mm of the screw, around the same line. A nut that the screw does not reach holds nothing
- **a hand can grip it**: 25 to 38 mm wide, and 15 to 45 mm in front of the drawer. The person asked for about 30 mm

For the judge: Is there a rim or a narrow neck that fingers can pull at?

### Pin that holds a shelf

`shelf-pin`

> One of the little pins that hold up the shelf in my cabinet is gone. The holes in the side of the cabinet are the usual 5 mm ones. Can you make a new one? There are heavy books on that shelf.

- **goes into the hole**: `pin` comes off. A wooden hole does not give way
- **stays in the hole**: the part with all that is in it moves by at most 2 mm on the side. The weight of the shelf must not lever it out
- **holds the shelf**: the shelf rests on it within 2.5 mm of its place, and at least 6 mm of the pin are below it. The shelf must not slip off its end
- **is strong enough**: every straight cut between `shelf` and what holds the part is strong enough for 40 N. 16 kg of books and boards on four pins

For the judge: Does the shelf lie on a flat surface rather than on a thin edge?

### Coin holder for a market stall

`coin-holder`

> I sell honey at a market and I'm tired of digging for change. I need a holder for euro coins that stands on the table: 2 euro, 1 euro and 50 cent, about 20 of each, each kind in its own place. It has to be quick to grab a few coins, and it shouldn't tip over when I do.

- **keeps the 2 euro coins**: `2 euro coins` moves by at most 12 mm, whichever of 9 ways its weight pulls. A push at the table must not spill the coins
- **keeps the 1 euro coins**: `1 euro coins` moves by at most 12 mm, whichever of 9 ways its weight pulls. A push at the table must not spill the coins
- **keeps the 50 cent coins**: `50 cent coins` moves by at most 12 mm, whichever of 9 ways its weight pulls. A push at the table must not spill the coins
- **does not tip over**: it can be tilted by 12° with 2 euro coins and 1 euro coins and 50 cent coins in it before it falls over. Full of coins
- **does not tip over empty**: it can be tilted by 12° before it falls over. It is light then

For the judge: Can fingers reach the coins without tipping the holder? Is it clear which coin goes where, by size or by a mark?

### Divider for a long drawer

`drawer-divider`

> My kitchen drawer is 420 mm long from front to back on the inside, 300 mm wide and 90 mm high. I want one divider that goes all the way from front to back, so that the spatulas stay on one side. It should stand there by itself, without glue or screws. My printer can't print anything that long, so it will have to come in pieces that hold together.

- **goes from front to back**: 412 to 419 mm long, and 40 to 90 mm high. A drawer is off by up to 1 mm, and nothing should slip through at the ends
- **nothing slips through**: no hole of more than 15 mm along the drawer, 10, 20 and 35 mm above its floor. It has to keep the spatulas on one side all the way
- **stands by itself**: it can be tilted by 8° before it falls over. Spatulas lean on it
- **the pieces hold together**: no piece can be pulled off level by more than 2 mm, along or across the drawer. It is lifted out in one go for cleaning

For the judge: Is it easy to see how the pieces go together?

### Tag for the spare key

`key-tag`

> Please make a tag for our spare key that says SPARE in capital letters, big enough to read without glasses. It has to go on a normal key ring, and it should survive in a coat pocket.

- **stays on the ring**: `ring` moves by at most 32 mm, whichever of 6 ways its weight pulls. The ring may turn in the hole, but not leave it
- **says SPARE**: a cut shows 5 letters, and 3 of them have a closed ring, as in P, A and R. This holds for any usual font
- **fits a pocket**: 35 to 90 mm long, and at most 40 mm wide. Smaller letters cannot be read, and larger ones are in the way

For the judge: Can you read the word SPARE, and is it spelled right? Are the letters large and clear enough?

### Door sign in two colors

`door-sign`

> My son wants a sign for the door of his room with his name on it, LEO. It should be about 15 cm wide, and the letters should have another color than the plate, my printer can do two. I'll stick it on with double-sided tape.

- **says LEO**: the letters are 3 pieces, and 2 of them have no ring, unlike the O. This holds for any usual font
- **both colors make one part**: each letter lies against the plate, and they do not share any space. A gap would let the letters fall off, and the slicer prints shared space twice
- **about 15 cm wide**: 130 to 170 mm on its longest side. The person asked for about 15 cm
- **can be stuck on**: at least 2000 mm² of flat back. The tape needs a surface

For the judge: Can you read the name LEO from a few meters away, and is it spelled right? Do the letters stand out from the plate?
