//! Shells, plates and offsets, against what the sizes of a part say

mod shells {
    mod any;
    mod cones;
    mod ends;
    mod facets;
    #[path = "../edges/foot.rs"]
    mod foot;
    mod hollows;
    mod offsets;
    mod pipes;
    mod plates;
    mod support;
    mod tees;
}
