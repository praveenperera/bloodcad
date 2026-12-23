# The everyday test

The [open test](open-test.md) gives every size. People do not ask like that. They say "a box for 8 AA batteries with a lid that stays
shut", and whoever makes the part has to choose the sizes, the walls, the room around a battery and the way it lies on the bed. This
test asks in such words, and then measures whether the part does its job. It works for any CAD tool, as it only looks at STL and 3MF
files.

## Run it

You need Node.js 24, this repository and Docker for the slicer. There is nothing to install.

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

- **Fit.** The largest thing that people own is put there. It needs 0.1 mm of room on every side, somewhere within 1 mm of the given place
- **Hold.** The smallest one is let loose. Its weight pulls down, or every way for a box in a bag, and each shake may lift it by 0.4 mm. It has
  to come to rest close by. If a line puts a thing beside the part, nothing holds it, so it falls
- **The way out.** The largest one goes along its way and then on for 300 mm, and must not touch anything
- **Lids and hinges.** A lid has to come off or swing open the same way, may snap over a small ridge, and has to stay shut by itself
- **Strength.** Straight cuts between the load and the place where the part is held must be thick enough for it. Cuts between layers
  count half
- **Print.** Closed and clean meshes, the size of the bed, nothing in the air, walls of 0.8 mm, gaps of 0.2 mm. OrcaSlicer has to slice
  each plate without a warning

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

- **goes on the desk**: `hook` comes off, and snaps over at most 1 mm. A clamp may be up to 1 mm narrower than the desk and spring open
- **stays on the desk**: the part with all that is in it moves by at most 4 mm on the desk. With the headphones on it, the hook leans by its play and then stays
- **keeps the headphones**: `headphones` moves by at most 35 mm, whichever of 9 ways its weight pulls. A bump is like a tilt of 12°. A narrow band may slide along a wide hook until a rim stops it
- **is strong enough**: every straight cut between `headphones` and what holds the part is strong enough for 10 N. Headphones weigh up to 0.5 kg, and somebody pulls at them

For the judge: Does the headband lie on a rounded or wide surface, so that it gets no dent? Does the hook keep out of the way of a person who sits at the desk?

### Box for 8 AA batteries

`battery-box`

> I carry spare batteries in my bag and they fly around everywhere. Can you make me a box for 8 AA batteries, with a lid that stays shut in the bag? I should be able to get the batteries out without tools.

- **keeps every battery**: `battery` moves by at most 5 mm, whichever of 6 ways its weight pulls. With the lid on, a battery may rattle a little, whichever way the bag lies
- **the lid comes off**: `lid` comes off, and snaps over at most 0.8 mm. A wall of plastic gives way by less than 1 mm
- **the lid stays shut**: `lid` moves by at most 2 mm whichever way is down, or fits tightly. A catch, a slide or a tight fit has to hold it

For the judge: Can a finger get hold of a battery to take it out? Is it clear where to pull or push to open the lid?

### Hinged box for bank cards

`card-box`

> I'd like a flat little box for 10 plastic cards, the size of bank cards. The lid should be on a hinge so I can't lose it, and it shouldn't open by itself in my pocket. If the whole thing can come out of the printer in one go, even better.

- **keeps the cards**: `cards` moves by at most 5 mm, whichever of 6 ways its weight pulls. With the lid shut, the cards may slide a little
- **the lid swings open**: `lid` swings open by 90° or more, and snaps over at most 0.8 mm. Below a right angle the lid is in the way of a hand
- **the lid stays shut**: `lid` moves by at most 3 mm whichever way is down, or fits tightly. A catch or a tight fit has to hold it
- **the lid cannot get lost**: `lid` stays on its hinge when it is open. The hinge has to hold the open lid too

For the judge: Is there a place for a fingernail to open the lid? Can a person get a single card out easily? Is the box flat enough for a pocket?

### Adapter between two drain pipes

`pipe-adapter`

> Behind the garden shed a 40 mm drain pipe should go on into a 32 mm one, and nobody sells the piece in between. Both numbers are the outside of the pipes. I want to push each pipe into one end of the part. It's only rain water, so it doesn't have to hold pressure.

- **the wide pipe sits**: `wide pipe` moves by at most 7 mm, whichever of 5 ways its weight pulls. The pipe is 200 mm long here. If it sits less than about 15 mm deep, or loosely, its middle swings further
- **the narrow pipe sits**: `narrow pipe` moves by at most 7 mm, whichever of 5 ways its weight pulls. As for the wide one
- **water gets through**: a ball of 20 mm rolls from one pipe into the other. Leaves must not clog it

For the judge: Does the inside get narrower without a step where leaves would get stuck?
