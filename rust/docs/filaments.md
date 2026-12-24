# Which filament a part prints in

`bloodcad-filaments` knows which product somebody prints with, and what has really been measured on it. It works
without a network. Nothing here says that a part holds: that is decided by the strength solver, from the measurements
that this crate gives it.

## The catalog

The products and the values that their makers publish come from the
[Open Filament Database](https://openfilamentdatabase.org) (MIT licence, in `crates/filaments/data/ofd/LICENSE`, which
goes along with every copy and every release). `catalog.ndjson` is a snapshot of one commit: 2,324 products, 16,675
colors and variants, and 748 values for 128 of the products.

- Each value is of a product **line**. The database has no test of one color, so nothing here is one
- Values stay as the sheet prints them, in its unit, with its `±`, the line of the sheet, the address and the day on
  which it was read. They are converted when they are used, and never in the file
- What a sheet does not say is left out in the file and is "not said" in the program: 335 values have no direction
- A variant that has something else in it than its line gets no value of the line. That is told by the tags of the
  database and by words in the names, such as glow, silk, matte, marble, wood or carbon. A new tag counts as a change
  until somebody says otherwise. Copper, bronze, silver and gold count as colors, since the database cannot tell

## Choosing a product

By its exact id only, a path such as `polylite/PLA/pla_pro` or its uuid:

```rust
let catalog = Catalog::bundled()?;
let choice = catalog.choose("polylite/PLA/pla_pro", Some("black"))?;
```

`catalog.find("PLA Pro")` lists every product with these words, and also finds the number under the bars of a spool. It
never chooses: `choose("PLA Pro", None)` is refused with that list, since several makers sell something of that name.
An id that the database has replaced is refused with the new one.

## Taking a newer catalog

The tool reads a packed archive in memory. It unpacks nothing to the disk, runs nothing of it and uses no network, so
get the archive first. In the folder `rust`:

```sh
commit=c2834d9bba51533b8867ad4dbd04632bae28161c
curl -fLo ofd.tgz https://codeload.github.com/OpenFilamentCollective/open-filament-database/tar.gz/$commit

# makes the snapshot again and fails if one byte differs from the one in the repository
cargo run -p bloodcad-filaments-update -- check ofd.tgz

# says what another archive would change, and writes nothing
cargo run -p bloodcad-filaments-update -- changes ofd.tgz

# takes it
cargo run -p bloodcad-filaments-update -- take ofd.tgz
```

`take` writes nothing when a value that a product already had would change or go. Read the list, compare the values
with the sheets, and then add `--accept-changed-values`. Change the digest in `crates/filaments/tests/catalog.rs` in the
same commit. A field of the database that the tool does not know stops it, so that a value for one color, for example,
cannot get lost without a word.
