# Certificates

A check says that two parts keep their gap, and one has to believe it. A certificate says it in a way that another program can prove again,
from the exported files and nothing else. It is for somebody who gets parts from others, or who wants to know that a mistake in the engine
did not hide itself.

```sh
feruscad export box.fcad --out out/box --certificate out/box/certificate.json   # the files and the certificate
feruscad-check certificate out/box out/box/certificate.json                     # proves every claim again
```

Nothing of it runs without `--certificate`, so the usual checks take as long as before. `check` takes the option too, and writes the
certificate for the files that an export of the same model would have.

## What is certified

The certificate identifies every mesh and position in `parts.json`, including reference meshes in `assembled/`. A corner
is the exact image of the numbers in the file.

| Claim | For | What it says |
| --- | --- | --- |
| `clearance` | each `clearance` of a design | The parts are nowhere closer than the least gap that the fit allows, which is 0.02 mm below the one it names or as `within` says. With `pulled`, this goes for the second part after that move |
| `no_overlap` | every two printed pieces that are not pressed together | They share no material, or moving the second one by 0.001 mm or less sets it free. That much is a touch, and 32-bit files have no zero |
| `contact` | each `rests_on` | The same, and somewhere the two are at most 0.001 mm apart, or as far as `within` says |

A fit can include a reference part. If no fit covers a pair with a reference part in its finished position, the certificate lists that pair as
`unsupported`. A gap after a pull covers only the moved position.

Each claim has one of three outcomes, and none of them can pass for another one:

- `certified` comes with a proof that the claim holds
- `refuted` comes with a witness that it does not: a ball that lies inside of both parts, or two places that are too close. For a contact it
  can also be a proof that the parts are apart
- `unsupported` comes with a reason. Nothing is known from the certificate then, neither that the claim holds nor that it does not

`feruscad` calls a claim certified or refuted only after the code of `feruscad-check` has accepted its witness, read back from the text of
the certificate and the bytes of the files. A witness that it does not accept makes the claim unsupported.

A certificate does not change what a check says or how it ends. A design whose checks pass can have claims without a proof.

## The proof

Two parts are clear of each other when one of them can go away along a straight way for ever, and the two never come closer than the gap.
The surfaces do not meet on that whole way then, and at its end the parts are far from each other. So they share nothing at its start
either, also not one all inside of the other.

For parts that lie beside each other, one plane between them proves it. A lid on its box or a pin in its hole has no such plane. There all
pairs of a triangle of one part and a triangle of the other are divided into cells, and each cell has a plane of its own:

- All corners of its triangles of the first part are below the plane, and all those of the second part above it
- Between the highest and the lowest of them is at least the gap
- The way does not run back through the plane, so what is above it stays there

`first_order` and `second_order` list all triangles of both parts, and a cell is a run of each. `steps` begins with one cell that has all of
both. A step cuts the topmost cell in two, or gives it its plane. A cut keeps both halves, so there is no way to leave a pair out.

Parts that touch have no gap at the start. The second one goes `freed_by_mm` along the way first, which is at most 0.001 mm, and the planes
are for the place where it is then.

## What `feruscad-check` proves again

`feruscad-check certificate FOLDER FILE.json` shares no code with the engine and searches for nothing. It reads `parts.json`, the STL files
of the parts and the certificate, and

- compares the sums of the files with those in `parts.json` and in the certificate, and the places of the parts
- refuses a surface that is not closed, a part that is bent by its place, and a field or a version that it does not know
- looks whether each list has every triangle once, and whether the cuts and planes use up all cells
- puts every corner of every triangle into the comparisons above
- looks for two parts that no claim is about, and calls that a fault

Each number is kept as two bounds that are rounded outward, and a comparison counts only where the bounds are sure. So rounding can make it
reject a claim that is true by a hair, and never accept one that is not. No claim can ask for a depth of more than 0.001 mm or a gap of
zero.

It prints each claim with `certified`, `refuted`, `unsupported` or `rejected`, which is a witness that proves nothing, and then how many
there are of each. The exit status is 0 only when every claim is certified and nothing is missing. For a design with parts that no claim can
be about it is 1, and the lines say which.

A design with a single piece has no claims. Its certificate says nothing, and passes.

## What is unsupported

| `reason` | When |
| --- | --- |
| `no_straight_way` | No straight way takes one part off the other, or none was found: links of a chain, hooks in each other, a nut on its screw, a ball in its socket, a snap fit that has snapped |
| `too_many_pieces` | The proof would need more than 60000 steps |
| `too_close` | The gap is so close to its limit that rounding decides |
| `pressed` | A press fit, where parts share material on purpose |
| `body_of_part` | A fit about one body of a part that prints in place, as the claims are about whole parts |
| `other_check` | A check of the finished object without a claim: gaps between bodies of one part, a gap on the sides only, ways, rests, play and motion |
| `no_files` | A part that has no files, as a check already says |
| `stopped` | A step of the search failed |
| `not_confirmed` | `feruscad-check` did not accept the witness that was found |

The search tries the ways of `pulled`, the axes, where the largest faces look, and the way from the middle of one part to that of the
other. A pair that comes apart only by some other way is `no_straight_way` too. Giving the fit its `pulled` can help.

Parts that touch along faces which run in the direction of the way are hard: those faces never come apart on it. A lid without any play in
its box is such a pair.

## What a certificate does not say

- That one part supports another against gravity along `down`, as in `rests_on`. A `contact` certificate proves that the parts touch within
  the stated gap and have no overlap deeper than the stated limit
- That a gap is not too wide. `clearance` in a check has an upper limit too, and the certificate has only the lower one
- Anything about parts on the bed, their bodies, walls, overhangs or motion
- Anything about the 3MF and STL files outside of `parts/`. `feruscad-check parts FOLDER` compares those
- That the parts are the ones that somebody wanted. It binds the claims to the files and not to the model

## The fields of a certificate

```json
{"format": "feruscad-certificate", "version": 1, "unit": "mm",
 "parts": [{"id": "cup", "assembly_transform": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], "bodies": [{"id": "cup", "sha256": "9f2c.."}]}, ..],
 "claims": [
  {"outcome": "certified", "claim": "clearance", "first": "cup", "second": "lid", "second_moved_mm": [0, 0, 0.5], "min_gap_mm": 0.28,
   "separation": {"kind": "pieces", "way": [0, 0, 1], "first_order": [4, 5, ..], "second_order": [0, 1, ..],
                  "steps": [{"split_first": 12}, {"plane": {"normal": [1, 0, 0], "offset_mm": -17.85}}, ..]}},
  {"outcome": "refuted", "claim": "no_overlap", "first": "cup", "second": "pin", "max_depth_mm": 0.001,
   "witness": {"center_mm": [3.5, 2, 2], "radius_mm": 0.499}},
  {"outcome": "unsupported", "about": "cup and ring ..", "parts": ["cup", "ring"], "reason": "no_straight_way", "text": ".."}
 ]}
```

A separation of kind `plane` has a `normal` and an `offset_mm`, and its way is the normal. `normal` and `way` are 1 long, up to a billionth.
A triangle is known by its number in the STL files of its part, which are read one after the other, beginning with 0. Every version of the
format has its own number, and `feruscad-check` refuses one that it does not know.
