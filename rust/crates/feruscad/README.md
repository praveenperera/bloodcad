# feruscad

The typed SDK of [FerusCAD](https://github.com/praveenperera/feruscad) for parts that a 3D printer makes. Every step that can go wrong returns
a fault, and none returns a damaged shape.

```rust
use feruscad::{Length, Point3, Solid, mm};

fn main() -> feruscad::Result<()> {
    let post = Solid::cylinder(mm(4.0), mm(10.0), Point3::ORIGIN)?;
    let long = post.moved(Point3::new(mm(0.0), mm(0.0), mm(5.0)))?;
    assert_eq!(long.bounds().high().z, mm(15.0));
    Ok(())
}
```

The command `feruscad` is in the crate [feruscad-cli](https://crates.io/crates/feruscad-cli). It needs no compiler for its models. The
[pages about the SDK](https://github.com/praveenperera/feruscad/tree/master/rust/docs) have more examples.

It is early, and names still change.
