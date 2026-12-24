//! Shells, plates and offsets, against what the sizes of a part say

mod walls {
    #[path = "../edges/foot.rs"]
    mod foot;
    mod offsets;
    mod plates;
    mod shells;
    mod support;
    mod tees;
}
