# 0.1.0

The first release of the engine in Rust. It checks a model, builds it, and writes files for a slicer only if everything
that the model asks for holds.

- One program runs models in a small language of their own, without a compiler. Three more judge, compare and draw
  finished files
- The same model gives the same files on Linux, macOS and Windows, byte by byte
- How to install it: [install.md](https://github.com/praveenperera/bloodcad/blob/master/rust/docs/install.md)
- How to write a model: [language.md](https://github.com/praveenperera/bloodcad/blob/master/rust/docs/language.md)

It is early. Names still change, and nothing made with it has been printed yet. Look at every part in your slicer before
you print it.

`SHA256SUMS` has the checksum of each archive. The programs are not signed.
