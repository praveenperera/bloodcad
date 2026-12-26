//! The same project as one that the Blood program writes, entry by entry
//!
//! The solids are ones that both kernels make bit for bit the same. The hashes are those of the
//! files that `print` of BloodCAD in Blood saved for them

use feruscad_kernel::{Affine, RoundOptions, cylinder};
use feruscad_units::Length;

use super::super::disk::hash;
use super::super::material::Material;
use super::{
    Extras, Mesh, Part, Pose, Project, Result, brick, color, entries, id, moved, plate, pose,
    project, v3,
};
use crate::part::{Brim, Supports};
use crate::print::Body;

/// The path of a file, the name of an entry in it if it is an archive, and the hash of the contents
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "compare.3mf",
        "[Content_Types].xml",
        "29e69469e29bca0a5aa5b2c7e38f3d619b5e7ebc5584c2c269500ac6a25616ea",
    ),
    (
        "compare.3mf",
        "_rels/.rels",
        "fe1d94984dbe3fc545ff011400b38a42c2936574920648608f86cac85a7cbff1",
    ),
    (
        "compare.3mf",
        "3D/3dmodel.model",
        "67637969712ae02bd09b671498f0a2ae2da290a92e7969cc2f7427ac3c6243e2",
    ),
    (
        "compare.3mf",
        "Metadata/model_settings.config",
        "f0e66037acb2ab7fcd6698548d76d5ae5e8d37a2c620b2cc8cb0879ed580d81e",
    ),
    (
        "plate-1.3mf",
        "[Content_Types].xml",
        "29e69469e29bca0a5aa5b2c7e38f3d619b5e7ebc5584c2c269500ac6a25616ea",
    ),
    (
        "plate-1.3mf",
        "_rels/.rels",
        "fe1d94984dbe3fc545ff011400b38a42c2936574920648608f86cac85a7cbff1",
    ),
    (
        "plate-1.3mf",
        "3D/3dmodel.model",
        "0ab278cd8abe69d30e547050b7ceb304cfbc09586ee6e0d9fb0e4cee9d1804b2",
    ),
    (
        "plate-1.3mf",
        "Metadata/model_settings.config",
        "da8f1a7c9b58ead2f6a81e42133994cd36056dabd0fea25b5702c013cb48194b",
    ),
    (
        "plate-2.3mf",
        "[Content_Types].xml",
        "29e69469e29bca0a5aa5b2c7e38f3d619b5e7ebc5584c2c269500ac6a25616ea",
    ),
    (
        "plate-2.3mf",
        "_rels/.rels",
        "fe1d94984dbe3fc545ff011400b38a42c2936574920648608f86cac85a7cbff1",
    ),
    (
        "plate-2.3mf",
        "3D/3dmodel.model",
        "bcdf31603832c71f4f8884afdf4602e18d3b52d99570d00ea257a5694051911f",
    ),
    (
        "plate-2.3mf",
        "Metadata/model_settings.config",
        "970fd815ad86f2a669bbbbdfbc2b09c140c7d86d65b3db645cb70148c033cb77",
    ),
    (
        "plate-3.3mf",
        "[Content_Types].xml",
        "29e69469e29bca0a5aa5b2c7e38f3d619b5e7ebc5584c2c269500ac6a25616ea",
    ),
    (
        "plate-3.3mf",
        "_rels/.rels",
        "fe1d94984dbe3fc545ff011400b38a42c2936574920648608f86cac85a7cbff1",
    ),
    (
        "plate-3.3mf",
        "3D/3dmodel.model",
        "39365eb6819f1165c49c5d42d3da111da5df79bc0eae864a02aac1d135d243df",
    ),
    (
        "plate-3.3mf",
        "Metadata/model_settings.config",
        "219a72b85db5cc7c502ef0735db7acbcdb0fe3dd0103c6fcbc31cff6e1e3e7ac",
    ),
    (
        "assembly.3mf",
        "[Content_Types].xml",
        "29e69469e29bca0a5aa5b2c7e38f3d619b5e7ebc5584c2c269500ac6a25616ea",
    ),
    (
        "assembly.3mf",
        "_rels/.rels",
        "fe1d94984dbe3fc545ff011400b38a42c2936574920648608f86cac85a7cbff1",
    ),
    (
        "assembly.3mf",
        "3D/3dmodel.model",
        "5ed2d8ca7c8e107f7090213f2dad0431a4e060f6a91719deb5dae9ff751b24fe",
    ),
    (
        "assembly.3mf",
        "Metadata/model_settings.config",
        "27e74c4684fe83133dd55cda04a3c0d9ea07c8d1225498c577ee309a4f8389e7",
    ),
    (
        "parts/plate.stl",
        "",
        "a32c09ab0f91fd05b40dee81c58f4fd2af320a0bcae3ac950ac8c0dfb542a734",
    ),
    (
        "parts/post.stl",
        "",
        "c6bc07f868ad3f866a0eaa5fd8b2fa47cdded5aa9ff39b25c7b99498052e91ce",
    ),
    (
        "parts/sign.base.stl",
        "",
        "59f1dcbcb5747b153b81a4e4f5cb45063e8fd836dcacf66b5f8f897da3554c4d",
    ),
    (
        "parts/sign.bar.stl",
        "",
        "24b4291d0d1be7d1683d0a5b1068873eafe4acfef52198310411a857148af920",
    ),
    (
        "parts/ell.stl",
        "",
        "bf497cef4914a0f174bf76b9a6d3ea26178fc20fc6c3363f0a5225a6a35a9e48",
    ),
    (
        "parts/cube.stl",
        "",
        "8caf9b1533bb973073f06e0268853faa466c5da77670bd5de3aa588b8dbc6971",
    ),
    (
        "assembled/plate.stl",
        "",
        "a32c09ab0f91fd05b40dee81c58f4fd2af320a0bcae3ac950ac8c0dfb542a734",
    ),
    (
        "assembled/post.stl",
        "",
        "39303056a1b9bc86dc4f18b1be9dd069fe288da4207a6909d1a775575008f23b",
    ),
    (
        "assembled/sign.base.stl",
        "",
        "a516e7f1e2bf3cb2e12dabc0cccf98917eab79819ea1af91270f134f0e5882ce",
    ),
    (
        "assembled/sign.bar.stl",
        "",
        "f7c053b084529a81c8549b971204ce17709443a8682d869dccf631243f82dc80",
    ),
    (
        "assembled/ell.stl",
        "",
        "f7c08b73167c6c5d4663b5a9cb823107dcda8bad3e862b457831a76d12fa2ae0",
    ),
    (
        "assembled/cube.stl",
        "",
        "589b8fce0f95d301ebfa9caef1076c22c3ff17699b3ccf69acdc33e01a765bd6",
    ),
    (
        "parts.json",
        "",
        "9beddd56fc1db3b45dc2584084ceaabaeea52e3dd0a99fcb17bf859e81613177",
    ),
];

/// A part of one body with everything that it may have
fn whole(
    name: &str,
    mesh: Mesh,
    material: Option<Material>,
    (on_plate, in_assembly): (Pose, Pose),
    extras: Extras,
) -> Part {
    let body = Body::new(id(name), mesh, material, 1.try_into().ok());
    Part::new(id(name), vec![body], on_plate, in_assembly, extras).unwrap()
}

fn extras(supports: Supports, brim: Brim) -> Extras {
    Extras::new(Some(supports), Some(brim)).unwrap()
}

/// Solids with filaments, supports, brims and turns
fn compared() -> Result<Project> {
    let still = Pose::STILL;
    let mesh = |s: &feruscad_kernel::Solid| Mesh::of(s).unwrap();
    let round = |radius, height, at| {
        let options = RoundOptions {
            at,
            ..RoundOptions::default()
        };
        cylinder(radius, height, options).unwrap()
    };
    let drilled = brick(v3(60.0, 40.0, 4.0), v3(-30.0, -20.0, 0.0))
        .cut(&round(7.0, 12.0, v3(5.0, 3.0, -1.0)))
        .unwrap();
    let post = round(6.8, 30.3, v3(0.0, 0.0, 0.0));
    let ell = brick(v3(30.0, 10.0, 8.1), v3(-15.0, -5.0, 0.0))
        .union(&brick(v3(9.7, 20.0, 5.0), v3(-15.0, -5.0, 0.0)))
        .unwrap();
    let bar = brick(v3(30.0, 4.3, 1.0), v3(-15.0, -2.0, 4.2));
    let base = brick(v3(50.0, 20.0, 5.0), v3(-25.0, -10.0, 0.0))
        .cut(&bar)
        .unwrap();
    let black = Material::new(1, Some("Black & matte".into()), Some(color("#112233")))?;
    let red = Material::new(3, Some("Red \"silk\"".into()), Some(color("#EE2222")))?;
    let one = vec![
        whole(
            "plate",
            mesh(&drilled),
            None,
            (moved(-40.0, 0.1, 0.0), still),
            extras(Supports::FromBed, Brim::Width(Length::mm(4.5))),
        ),
        whole(
            "post",
            mesh(&post),
            Some(black.clone()),
            (
                moved(50.0, 0.0, 0.0),
                pose(Affine::turn_x(180.0)).then(moved(5.0, 3.0, 34.3))?,
            ),
            extras(Supports::Off, Brim::Off),
        ),
    ];
    let bodies = vec![
        Body::new(id("base"), mesh(&base), Some(black), None),
        Body::new(id("bar"), mesh(&bar), Some(red), None),
    ];
    let two = vec![
        Part::new(
            id("sign"),
            bodies,
            pose(Affine::turn_z(90.0)).then(moved(-30.0, 12.5, 0.0))?,
            moved(0.0, 0.0, 40.0),
            extras(Supports::Everywhere, Brim::Auto),
        )?,
        whole(
            "ell",
            mesh(&ell),
            None,
            (moved(30.0, 0.0, 0.0), pose(Affine::turn_z(37.0))),
            Extras::default(),
        ),
    ];
    let cube = brick(v3(10.0, 10.0, 10.0), v3(-5.0, -5.0, 0.0));
    let three = vec![whole(
        "cube",
        mesh(&cube),
        None,
        (still, moved(100.0, 0.0, 0.0)),
        Extras::default(),
    )];
    let plates = vec![
        plate("plate, post", one),
        plate("sign & <ell>", two),
        plate("cube", three),
    ];
    project("compare", (256.0, 210.5), plates)
}

/// The list without what only FerusCAD says: the role of each part, and how many there are of each
fn without_roles(list: &[u8]) -> Vec<u8> {
    let text = str::from_utf8(list).unwrap();
    let counts = "  \"part_counts\": {\n    \"printed\": 5,\n    \"reference\": 0\n  },\n";
    let role = "      \"role\": \"printed\",\n";
    assert_eq!(
        (text.matches(counts).count(), text.matches(role).count()),
        (1, 5),
        "{text}"
    );
    text.replace(counts, "").replace(role, "").into_bytes()
}

#[test]
fn every_file_is_the_one_of_the_reference() {
    let project = compared().unwrap();
    let mut found: Vec<(String, String, String)> = Vec::new();
    for file in project.threemf_files().unwrap() {
        for (name, bytes) in entries(&file) {
            let bytes = if name == "3D/3dmodel.model" {
                let text = String::from_utf8(bytes).unwrap();
                let tag = "<metadata name=\"Application\">FerusCAD</metadata>";
                assert!(
                    text.contains(tag),
                    "{}: missing FerusCAD metadata",
                    file.path()
                );
                text.replacen(tag, "<metadata name=\"Application\">BloodCAD</metadata>", 1)
                    .into_bytes()
            } else {
                bytes
            };
            found.push((file.path().into(), name, hash(&bytes)));
        }
    }
    for file in project.parts_files().unwrap() {
        let bytes = if file.path() == "parts.json" {
            without_roles(file.bytes())
        } else {
            file.bytes().to_vec()
        };
        found.push((file.path().into(), String::new(), hash(&bytes)));
    }
    let known = KNOWN
        .iter()
        .map(|&(path, entry, hash)| (path.into(), entry.into(), hash.into()));
    let mut known: Vec<(String, String, String)> = known.collect();
    known.sort();
    found.sort();
    assert_eq!(found, known);
}
