//! Self-contained, offline interactive HTML/WebGL 3D viewer for designs and parts

mod track;

use std::collections::BTreeMap;

use feruscad_kernel::{Affine, Bounds, Color, V3, check_budget, v3};
use serde::Serialize;

use crate::error::SheetError;
use crate::explode::apart;
use crate::paint::part_color;
use crate::part::Part;
use crate::scene::Bed;
use track::RawTrack;

pub use track::{DriveUnit, Insertion, Mover, Track};

const TEMPLATE: &str = include_str!("viewer/template.html");

/// What the page computes without a screen, which `tests/state.test.mjs` runs by itself
const STATE: &str = include_str!("viewer/state.js");

/// Maximum combined triangles embedded in one standalone HTML viewer
///
/// Keeps generated `viewer.html` files compact enough to open smoothly in desktop and mobile
/// browsers; larger designs return [`SheetError::TooManyViewerTriangles`] so exports record a note
/// instead of emitting an unwieldy HTML file
pub const MOST_VIEWER_TRIANGLES: usize = 1_000_000;

/// Cosine of the crease threshold angle (35 degrees) for splitting smooth-group normals
const CREASE_COS: f64 = 0.819_152_044_288_991_8;

/// Maximum vertices per WebGL1 `UNSIGNED_SHORT` index chunk
const MAX_CHUNK_VERTS: usize = u16::MAX as usize;

/// Where a part sits on a build plate
#[derive(Clone, Copy, Debug)]
pub struct PlateSpot {
    /// Plate number, starting at 1
    pub plate: usize,
    /// Rigid transform placing the part mesh onto the print bed
    pub place: Affine,
}

/// Whether a part prints, with the place that only one that does can have
#[derive(Clone, Copy, Debug)]
pub enum ViewerRole {
    /// It prints, on this build plate if it is laid out on one
    Printed(Option<PlateSpot>),
    /// It is bought or existing hardware that nobody prints. The viewer tags it, can hide it, and shows it
    /// on no plate
    Reference,
}

impl ViewerRole {
    /// The name of the role in the data of the page
    fn as_str(self) -> &'static str {
        match self {
            Self::Printed(_) => "printed",
            Self::Reference => "reference",
        }
    }

    fn plate(self) -> Option<PlateSpot> {
        match self {
            Self::Printed(plate) => plate,
            Self::Reference => None,
        }
    }

    fn is_same_as(self, other: Self) -> bool {
        match (self, other) {
            (Self::Reference, Self::Reference) | (Self::Printed(None), Self::Printed(None)) => true,
            (Self::Printed(Some(a)), Self::Printed(Some(b))) => {
                a.plate == b.plate && same_affine(a.place, b.place)
            }
            _ => false,
        }
    }
}

/// One part in the interactive 3D viewer, with its mesh and placements
#[derive(Clone, Debug)]
pub struct ViewerPart {
    /// Named mesh and colors in base coordinates (such as its print pose or assembled pose)
    pub part: Part,
    /// Rigid transform placing the mesh into the assembled view
    pub assembled: Affine,
    /// Whether it prints, and where
    pub role: ViewerRole,
}

impl ViewerPart {
    /// A part already in its assembled position, without a build-plate placement
    pub fn assembled(part: Part) -> Self {
        Self {
            part,
            assembled: Affine::IDENTITY,
            role: ViewerRole::Printed(None),
        }
    }

    /// The same part as hardware that nobody prints, such as a motor. It leaves its build plate
    #[must_use]
    pub fn as_reference(mut self) -> Self {
        self.role = ViewerRole::Reference;
        self
    }

    /// The same part with a transform into the assembled view
    #[must_use]
    pub fn with_assembled(mut self, assembled: Affine) -> Self {
        self.assembled = assembled;
        self
    }

    /// The same part as one that prints, with a build-plate placement
    #[must_use]
    pub fn with_plate(mut self, plate: usize, place: Affine) -> Self {
        self.role = ViewerRole::Printed(Some(PlateSpot { plate, place }));
        self
    }
}

/// Interactive self-contained HTML 3D viewer for a design
#[derive(Clone, Debug)]
pub struct Viewer {
    title: String,
    parts: Vec<ViewerPart>,
    bed: Option<Bed>,
    tracks: Vec<Track>,
}

impl Viewer {
    /// Starts a viewer for the given parts
    pub fn new(title: impl Into<String>, parts: Vec<ViewerPart>) -> Self {
        Self {
            title: title.into(),
            parts,
            bed: None,
            tracks: Vec::new(),
        }
    }

    /// Lets the page play these: parts that follow a drive, and parts that go together one after the other
    ///
    /// The page shows its controls for them only if there are any
    #[must_use]
    pub fn with_tracks(mut self, tracks: Vec<Track>) -> Self {
        self.tracks = tracks;
        self
    }

    /// Sets the print bed dimensions shown in Build Plate view
    #[must_use]
    pub fn with_bed(mut self, bed: Bed) -> Self {
        self.bed = Some(bed);
        self
    }

    /// Builds the self-contained UTF-8 HTML document
    ///
    /// Returns [`SheetError::NoParts`] when empty, [`SheetError::TooManyViewerTriangles`] when the
    /// combined triangle count exceeds [`MOST_VIEWER_TRIANGLES`], [`SheetError::BadTrack`] for a
    /// [`Track`] that the page cannot play, or [`SheetError::OverBudget`] if the active budget runs
    /// out. Parts sharing a [`Part::with_owner`] name and placement are
    /// grouped into one logical part so multi-body parts stay together in the legend and Explode
    /// view. Output bytes are deterministic for the same input
    pub fn render(&self) -> Result<String, SheetError> {
        if self.parts.is_empty() {
            return Err(SheetError::NoParts);
        }
        let total_triangles: usize = self
            .parts
            .iter()
            .map(|p| p.part.mesh.triangle_count())
            .sum();
        check_triangle_limit(total_triangles)?;
        for track in &self.tracks {
            track.check(self.parts.len())?;
        }

        let mut pos_bytes: Vec<u8> = Vec::new();
        let mut idx_bytes: Vec<u8> = Vec::new();
        let mut norm_bytes: Vec<u8> = Vec::new();

        let groups = group_parts(&self.parts);
        let part_bounds: Vec<Bounds> = groups.iter().map(PartGroup::assembled_bounds).collect();
        let assembled_bounds = part_bounds.iter().copied().fold(Bounds::NONE, Bounds::join);
        let ways = apart(&part_bounds);
        let mut plate_bounds_map: BTreeMap<usize, Bounds> = BTreeMap::new();
        let mut raw_parts: Vec<RawPart> = Vec::with_capacity(groups.len());

        for (index, group) in groups.iter().enumerate() {
            check_budget()?;
            let first = group.members[0];
            let base_color = group
                .members
                .iter()
                .find_map(|m| m.part.color)
                .unwrap_or_else(|| part_color(index));

            let a_bounds = part_bounds[index];
            let size = a_bounds.size();
            let way = ways[index];

            let (plate_num, plate_mat) = match first.role.plate() {
                Some(spot) if spot.plate > 0 => {
                    let mut p_bounds = Bounds::NONE;
                    for member in &group.members {
                        if let Some(m_spot) = member.role.plate() {
                            p_bounds = p_bounds
                                .join(transformed_bounds(&member.part.mesh.points, m_spot.place));
                        }
                    }
                    plate_bounds_map
                        .entry(spot.plate)
                        .and_modify(|b| *b = b.join(p_bounds))
                        .or_insert(p_bounds);
                    (Some(spot.plate), Some(affine_to_gl_mat4(spot.place)))
                }
                _ => (None, None),
            };

            let mut chunks = Vec::new();
            for member in &group.members {
                let body_color = member.part.color.unwrap_or(base_color);
                chunks.extend(encode_part_chunks(
                    &member.part,
                    body_color,
                    &mut pos_bytes,
                    &mut idx_bytes,
                    &mut norm_bytes,
                )?);
            }

            raw_parts.push(RawPart {
                name: group.name.clone(),
                role: first.role.as_str(),
                color: hex_color(base_color),
                size: [round4(size.x), round4(size.y), round4(size.z)],
                assembled_bounds: bounds_array(a_bounds),
                explode: [round4(way.x), round4(way.y), round4(way.z)],
                assembled_mat: affine_to_gl_mat4(first.assembled),
                plate: plate_num,
                plate_mat,
                chunks,
            });
        }

        // Pack all three sections contiguously: Float32 (4-byte aligned), Uint16 (2-byte aligned),
        // Int8 (1-byte aligned), then adjust chunk offsets relative to the combined buffer
        let idx_base = pos_bytes.len();
        let norm_base = idx_base + idx_bytes.len();
        for part in &mut raw_parts {
            for ch in &mut part.chunks {
                ch.io += idx_base;
                ch.no += norm_base;
            }
        }
        let mut combined = Vec::with_capacity(norm_base + norm_bytes.len());
        combined.extend_from_slice(&pos_bytes);
        combined.extend_from_slice(&idx_bytes);
        combined.extend_from_slice(&norm_bytes);
        let bin_b64 = encode_base64(&combined);

        let bed_bounds = self.bed.map(|b| {
            let hw = b.width() * 0.5;
            let hd = b.depth() * 0.5;
            Bounds {
                low: v3(-hw, -hd, 0.0),
                high: v3(hw, hd, 0.0),
            }
        });
        let plates: Vec<RawPlate> = plate_bounds_map
            .into_iter()
            .map(|(number, part_b)| {
                let framed_b = match bed_bounds {
                    Some(bed) => part_b.join(bed),
                    None => part_b,
                };
                RawPlate {
                    number,
                    bounds: bounds_array(framed_b),
                    part_bounds: bounds_array(part_b),
                }
            })
            .collect();

        let payload = RawData {
            title: self.title.clone(),
            bed: self.bed.map(|b| [round4(b.width()), round4(b.depth())]),
            plates,
            assembled_bounds: bounds_array(assembled_bounds),
            parts: raw_parts,
            tracks: self.raw_tracks(&groups),
        };
        let json = serde_json::to_string(&payload).expect("viewer metadata serializes to JSON");
        let safe_json = escape_script_json(&json);
        let safe_title = escape_html(&self.title);

        let html = render_template(TEMPLATE, &safe_title, &safe_json, &bin_b64);
        Ok(html)
    }

    /// The tracks with the numbers of the parts as the page has them
    fn raw_tracks(&self, groups: &[PartGroup<'_>]) -> Vec<RawTrack> {
        let mut shown = vec![0; self.parts.len()];
        for (number, group) in groups.iter().enumerate() {
            for &member in &group.numbers {
                shown[member] = number;
            }
        }
        self.tracks.iter().map(|own| own.raw(&shown)).collect()
    }
}

fn check_triangle_limit(total_triangles: usize) -> Result<(), SheetError> {
    if total_triangles > MOST_VIEWER_TRIANGLES {
        return Err(SheetError::TooManyViewerTriangles);
    }
    Ok(())
}

struct PartGroup<'a> {
    name: String,
    owner: Option<String>,
    members: Vec<&'a ViewerPart>,
    /// The numbers of the members in all parts of the viewer
    numbers: Vec<usize>,
}

impl PartGroup<'_> {
    /// The box around all bodies in the assembled view
    fn assembled_bounds(&self) -> Bounds {
        let bodies = self.members.iter();
        bodies
            .map(|m| transformed_bounds(&m.part.mesh.points, m.assembled))
            .fold(Bounds::NONE, Bounds::join)
    }
}

/// Groups multi-body parts that share an explicit `Part::owner` and matching placement
fn group_parts(parts: &[ViewerPart]) -> Vec<PartGroup<'_>> {
    let mut groups: Vec<PartGroup<'_>> = Vec::with_capacity(parts.len());
    for (number, item) in parts.iter().enumerate() {
        if let Some(owner) = item.part.owner.as_deref()
            && let Some(existing) = groups
                .iter_mut()
                .find(|g| g.owner.as_deref() == Some(owner) && same_placement(g.members[0], item))
        {
            existing.members.push(item);
            existing.numbers.push(number);
            continue;
        }
        let name = item
            .part
            .owner
            .as_deref()
            .unwrap_or(item.part.name.as_ref())
            .to_owned();
        let owner = item.part.owner.as_deref().map(str::to_owned);
        groups.push(PartGroup {
            name,
            owner,
            members: vec![item],
            numbers: vec![number],
        });
    }
    groups
}

fn same_placement(a: &ViewerPart, b: &ViewerPart) -> bool {
    a.role.is_same_as(b.role) && same_affine(a.assembled, b.assembled)
}

fn same_affine(a: Affine, b: Affine) -> bool {
    let eq = |u: V3, v: V3| {
        u.x.to_bits() == v.x.to_bits()
            && u.y.to_bits() == v.y.to_bits()
            && u.z.to_bits() == v.z.to_bits()
    };
    eq(a.x, b.x) && eq(a.y, b.y) && eq(a.z, b.z) && eq(a.origin, b.origin)
}

/// Replaces template placeholders in a single pass so substituted text is never re-expanded
fn render_template(template: &str, title: &str, data: &str, bin: &str) -> String {
    let mut out = String::with_capacity(template.len() + title.len() * 3 + data.len() + bin.len());
    let mut rest = template;
    while let Some(pos) = rest.find("__FCAD_") {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(after) = tail.strip_prefix("__FCAD_TITLE__") {
            out.push_str(title);
            rest = after;
        } else if let Some(after) = tail.strip_prefix("__FCAD_DATA__") {
            out.push_str(data);
            rest = after;
        } else if let Some(after) = tail.strip_prefix("__FCAD_BIN__") {
            out.push_str(bin);
            rest = after;
        } else if let Some(after) = tail.strip_prefix("__FCAD_STATE__") {
            out.push_str(STATE);
            rest = after;
        } else {
            out.push_str("__FCAD_");
            rest = &tail["__FCAD_".len()..];
        }
    }
    out.push_str(rest);
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawData {
    title: String,
    bed: Option<[f64; 2]>,
    plates: Vec<RawPlate>,
    assembled_bounds: [f64; 6],
    parts: Vec<RawPart>,
    tracks: Vec<RawTrack>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawPlate {
    number: usize,
    bounds: [f64; 6],
    part_bounds: [f64; 6],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawPart {
    name: String,
    /// Either `printed` or `reference`
    role: &'static str,
    color: String,
    size: [f64; 3],
    assembled_bounds: [f64; 6],
    /// How far the part moves when Explode is at its end
    explode: [f64; 3],
    assembled_mat: [f64; 16],
    plate: Option<usize>,
    plate_mat: Option<[f64; 16]>,
    chunks: Vec<RawChunk>,
}

#[derive(Serialize)]
struct RawChunk {
    /// RGB color [0..255]
    c: [u8; 3],
    /// Position byte offset in combined binary buffer
    po: usize,
    /// Vertex count
    vc: usize,
    /// Index byte offset in combined binary buffer
    io: usize,
    /// Index count (3 * triangles)
    ic: usize,
    /// Normal byte offset in combined binary buffer
    no: usize,
}

/// Encodes one part's triangles into smooth-group-normal indexed WebGL chunks grouped by color
fn encode_part_chunks(
    part: &Part,
    base_color: Color,
    pos_bytes: &mut Vec<u8>,
    idx_bytes: &mut Vec<u8>,
    norm_bytes: &mut Vec<u8>,
) -> Result<Vec<RawChunk>, SheetError> {
    let mesh = &part.mesh;
    let mut color_groups: Vec<([u8; 3], Vec<usize>)> = Vec::new();
    for (t, own) in part.own.iter().enumerate().take(mesh.corners.len()) {
        let c = own.unwrap_or(base_color);
        let rgb = [c.red, c.green, c.blue];
        if let Some((_, list)) = color_groups.iter_mut().find(|(col, _)| *col == rgb) {
            list.push(t);
        } else {
            color_groups.push((rgb, vec![t]));
        }
    }

    let mut chunks = Vec::new();
    for (rgb, tris) in color_groups {
        check_budget()?;
        let geom = build_smooth_geometry(mesh, &tris);
        emit_u16_chunks(rgb, &geom, pos_bytes, idx_bytes, norm_bytes, &mut chunks);
    }
    Ok(chunks)
}

/// Crease-split positions, packed normals, and triangle indices for one color group
struct SmoothGeometry {
    positions: Vec<[f32; 3]>,
    normals: Vec<[i8; 3]>,
    triangles: Vec<[u32; 3]>,
}

/// Splits shared vertices across sharp creases (> 35 deg) and averages normals inside smooth fans
fn build_smooth_geometry(mesh: &crate::mesh::Mesh, tris: &[usize]) -> SmoothGeometry {
    let mut vert_tris: Vec<Vec<(usize, u8)>> = vec![Vec::new(); mesh.points.len()];
    for (local_i, &t) in tris.iter().enumerate() {
        let corners = mesh.corners[t];
        for (slot, &v) in corners.iter().enumerate() {
            vert_tris[v as usize].push((local_i, slot as u8));
        }
    }

    let mut out_pos: Vec<[f32; 3]> = Vec::new();
    let mut out_norm: Vec<[i8; 3]> = Vec::new();
    let mut out_tris: Vec<[u32; 3]> = vec![[0; 3]; tris.len()];
    let mut visited: Vec<bool> = Vec::new();

    for (v_idx, incident) in vert_tris.iter().enumerate() {
        if incident.is_empty() {
            continue;
        }
        let p = mesh.points[v_idx];
        let pos = [clean_f32(p.x), clean_f32(p.y), clean_f32(p.z)];
        visited.clear();
        visited.resize(incident.len(), false);

        for start in 0..incident.len() {
            if visited[start] {
                continue;
            }
            let seed_tri = tris[incident[start].0];
            let seed_n = mesh.normals[seed_tri];
            let mut sum = v3(0.0, 0.0, 0.0);
            let out_v = out_pos.len() as u32;

            for (k, &(local_i, slot)) in incident.iter().enumerate().skip(start) {
                if visited[k] {
                    continue;
                }
                let t = tris[local_i];
                let n = mesh.normals[t];
                if k == start || n.dot(seed_n) >= CREASE_COS {
                    visited[k] = true;
                    let w = mesh.area(t).max(1e-12);
                    sum = sum + n * w;
                    out_tris[local_i][slot as usize] = out_v;
                }
            }

            let unit = if sum.len() > 0.0 { sum.unit() } else { seed_n };
            out_pos.push(pos);
            out_norm.push([
                quantize_norm(unit.x),
                quantize_norm(unit.y),
                quantize_norm(unit.z),
            ]);
        }
    }

    SmoothGeometry {
        positions: out_pos,
        normals: out_norm,
        triangles: out_tris,
    }
}

/// Emits one or more `u16`-indexed WebGL chunks so any mesh size works in WebGL1 without extensions
fn emit_u16_chunks(
    rgb: [u8; 3],
    geom: &SmoothGeometry,
    pos_bytes: &mut Vec<u8>,
    idx_bytes: &mut Vec<u8>,
    norm_bytes: &mut Vec<u8>,
    chunks: &mut Vec<RawChunk>,
) {
    let verts = &geom.positions;
    let norms = &geom.normals;
    let tris = &geom.triangles;
    if verts.len() <= MAX_CHUNK_VERTS {
        let po = pos_bytes.len();
        let io = idx_bytes.len();
        let no = norm_bytes.len();
        for p in verts {
            for coord in p {
                pos_bytes.extend_from_slice(&coord.to_le_bytes());
            }
        }
        for n in norms {
            for comp in n {
                norm_bytes.push(*comp as u8);
            }
        }
        for t in tris {
            for &c in t {
                idx_bytes.extend_from_slice(&(c as u16).to_le_bytes());
            }
        }
        chunks.push(RawChunk {
            c: rgb,
            po,
            vc: verts.len(),
            io,
            ic: tris.len() * 3,
            no,
        });
        return;
    }

    let mut remap: Vec<u32> = vec![u32::MAX; verts.len()];
    let mut used_orig: Vec<usize> = Vec::new();
    let mut chunk_pos: Vec<[f32; 3]> = Vec::new();
    let mut chunk_norm: Vec<[i8; 3]> = Vec::new();
    let mut chunk_idx: Vec<u16> = Vec::new();

    let flush = |chunk_pos: &mut Vec<[f32; 3]>,
                 chunk_norm: &mut Vec<[i8; 3]>,
                 chunk_idx: &mut Vec<u16>,
                 used_orig: &mut Vec<usize>,
                 remap: &mut [u32],
                 pos_bytes: &mut Vec<u8>,
                 idx_bytes: &mut Vec<u8>,
                 norm_bytes: &mut Vec<u8>,
                 chunks: &mut Vec<RawChunk>| {
        if chunk_idx.is_empty() {
            return;
        }
        let po = pos_bytes.len();
        let io = idx_bytes.len();
        let no = norm_bytes.len();
        for p in chunk_pos.iter() {
            for coord in p {
                pos_bytes.extend_from_slice(&coord.to_le_bytes());
            }
        }
        for n in chunk_norm.iter() {
            for comp in n {
                norm_bytes.push(*comp as u8);
            }
        }
        for &c in chunk_idx.iter() {
            idx_bytes.extend_from_slice(&c.to_le_bytes());
        }
        chunks.push(RawChunk {
            c: rgb,
            po,
            vc: chunk_pos.len(),
            io,
            ic: chunk_idx.len(),
            no,
        });
        for &orig in used_orig.iter() {
            remap[orig] = u32::MAX;
        }
        used_orig.clear();
        chunk_pos.clear();
        chunk_norm.clear();
        chunk_idx.clear();
    };

    for &t in tris {
        let needed = t.iter().filter(|&&c| remap[c as usize] == u32::MAX).count();
        if chunk_pos.len() + needed > MAX_CHUNK_VERTS {
            flush(
                &mut chunk_pos,
                &mut chunk_norm,
                &mut chunk_idx,
                &mut used_orig,
                &mut remap,
                pos_bytes,
                idx_bytes,
                norm_bytes,
                chunks,
            );
        }
        for c in t {
            let ci = c as usize;
            let mapped = if remap[ci] != u32::MAX {
                remap[ci] as u16
            } else {
                let id = chunk_pos.len() as u16;
                remap[ci] = u32::from(id);
                used_orig.push(ci);
                chunk_pos.push(verts[ci]);
                chunk_norm.push(norms[ci]);
                id
            };
            chunk_idx.push(mapped);
        }
    }
    flush(
        &mut chunk_pos,
        &mut chunk_norm,
        &mut chunk_idx,
        &mut used_orig,
        &mut remap,
        pos_bytes,
        idx_bytes,
        norm_bytes,
        chunks,
    );
}

fn transformed_bounds(points: &[V3], at: Affine) -> Bounds {
    let mut b = Bounds::NONE;
    for &p in points {
        let q = at.point(p);
        b.low = b.low.low(q);
        b.high = b.high.high(q);
    }
    b
}

fn bounds_array(b: Bounds) -> [f64; 6] {
    [
        round4(b.low.x),
        round4(b.low.y),
        round4(b.low.z),
        round4(b.high.x),
        round4(b.high.y),
        round4(b.high.z),
    ]
}

fn affine_to_gl_mat4(m: Affine) -> [f64; 16] {
    [
        round6(m.x.x),
        round6(m.x.y),
        round6(m.x.z),
        0.0,
        round6(m.y.x),
        round6(m.y.y),
        round6(m.y.z),
        0.0,
        round6(m.z.x),
        round6(m.z.y),
        round6(m.z.z),
        0.0,
        round6(m.origin.x),
        round6(m.origin.y),
        round6(m.origin.z),
        1.0,
    ]
}

fn clean_f32(x: f64) -> f32 {
    let v = x as f32;
    if v == 0.0 { 0.0 } else { v }
}

fn quantize_norm(x: f64) -> i8 {
    let v = (x.clamp(-1.0, 1.0) * 127.0).round();
    (if v == 0.0 { 0.0 } else { v }) as i8
}

fn round4(x: f64) -> f64 {
    let v = (x * 1e4).round() / 1e4;
    if v == 0.0 { 0.0 } else { v }
}

fn round6(x: f64) -> f64 {
    let v = (x * 1e6).round() / 1e6;
    if v == 0.0 { 0.0 } else { v }
}

fn hex_color(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue)
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escapes characters that could prematurely close a `<script>` tag inside HTML
fn escape_script_json(json: &str) -> String {
    json.replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Standard base64 encoder (RFC 4648) with zero external dependencies
fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{Axis, BoxPosition, Direction, PartMove, PartPath, PartTrack, block};

    use super::track::MOST_PLACES;

    use super::*;
    use crate::{Mesh, TrackError};

    fn cube_part(name: &str, size: f64, at: V3) -> Part {
        let solid = block(v3(size, size, size), BoxPosition::Corner(at)).unwrap();
        Part::new(name, Mesh::of_solid(&solid).unwrap()).unwrap()
    }

    fn extract_scene_json(html: &str) -> (serde_json::Value, String) {
        let marker = "var DATA = ";
        let start = html.find(marker).expect("DATA assignment") + marker.len();
        let rest = &html[start..];
        let end = rest.find(";\n").expect("DATA statement end");
        let data = serde_json::from_str(&rest[..end]).expect("valid scene JSON");

        let bin_marker = "var BIN_B64 = \"";
        let bin_start = html.find(bin_marker).expect("BIN_B64 assignment") + bin_marker.len();
        let bin_rest = &html[bin_start..];
        let bin_end = bin_rest.find("\";\n").expect("BIN_B64 statement end");
        (data, bin_rest[..bin_end].to_owned())
    }

    #[test]
    fn empty_parts_are_refused() {
        let err = Viewer::new("empty", vec![]).render().unwrap_err();
        assert_eq!(err, SheetError::NoParts);
    }

    #[test]
    fn single_and_multi_part_viewers_are_self_contained_and_deterministic() {
        let rgb = |red, green, blue| Color { red, green, blue };
        let base = cube_part("base", 20.0, v3(0.0, 0.0, 0.0)).with_color(rgb(40, 120, 200));
        let lid = cube_part("lid", 20.0, v3(0.0, 0.0, 0.0))
            .with_color(rgb(220, 80, 40))
            .with_face_color(0, 2, rgb(255, 255, 255));
        let parts = vec![
            ViewerPart::assembled(base).with_plate(1, Affine::shift(v3(20.0, 20.0, 0.0))),
            ViewerPart::assembled(lid)
                .with_assembled(Affine::shift(v3(0.0, 0.0, 20.0)))
                .with_plate(2, Affine::shift(v3(40.0, 30.0, 0.0))),
        ];
        let bed = Bed::new(256.0, 256.0).unwrap();
        let first = Viewer::new("box", parts.clone())
            .with_bed(bed)
            .render()
            .unwrap();
        let second = Viewer::new("box", parts).with_bed(bed).render().unwrap();
        assert_eq!(first, second);
        assert!(first.starts_with("<!DOCTYPE html>"));
        assert!(!first.contains("http://") && !first.contains("https://"));

        let (scene, b64) = extract_scene_json(&first);
        assert_eq!(scene["title"], "box");
        assert_eq!(scene["bed"], serde_json::json!([256.0, 256.0]));
        let plates = scene["plates"].as_array().unwrap();
        assert_eq!(plates.len(), 2);
        assert_eq!(plates[0]["number"], 1);
        assert_eq!(plates[1]["number"], 2);
        let parts = scene["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["name"], "base");
        assert_eq!(parts[0]["color"], "#2878c8");
        assert_eq!(parts[0]["size"], serde_json::json!([20.0, 20.0, 20.0]));
        assert_eq!(
            parts[0]["assembledBounds"],
            serde_json::json!([0.0, 0.0, 0.0, 20.0, 20.0, 20.0])
        );
        assert_eq!(parts[1]["name"], "lid");
        assert_eq!(parts[1]["plate"], 2);
        // lid has two distinct face colors so it emits two color chunks
        assert_eq!(parts[1]["chunks"].as_array().unwrap().len(), 2);

        // base64 buffers are valid and match every chunk range
        assert!(!b64.is_empty() && b64.len() % 4 == 0);
        let pad = b64.bytes().rev().take_while(|&b| b == b'=').count();
        let decoded_len = (b64.len() / 4) * 3 - pad;
        for part in parts {
            for ch in part["chunks"].as_array().unwrap() {
                let po = ch["po"].as_u64().unwrap() as usize;
                let vc = ch["vc"].as_u64().unwrap() as usize;
                let io = ch["io"].as_u64().unwrap() as usize;
                let ic = ch["ic"].as_u64().unwrap() as usize;
                let no = ch["no"].as_u64().unwrap() as usize;
                assert!(po + vc * 12 <= decoded_len);
                assert!(io + ic * 2 <= decoded_len);
                assert!(no + vc * 3 <= decoded_len);
            }
        }
    }

    #[test]
    fn reference_hardware_is_tagged_and_has_a_switch_of_its_own() {
        let housing = cube_part("housing", 20.0, v3(0.0, 0.0, 0.0));
        let motor = cube_part("motor", 10.0, v3(0.0, 0.0, 20.0));
        let parts = vec![
            ViewerPart::assembled(housing).with_plate(1, Affine::IDENTITY),
            ViewerPart::assembled(motor).as_reference(),
        ];
        let html = Viewer::new("drive", parts).render().unwrap();
        let (scene, _) = extract_scene_json(&html);
        let told = |i: usize| (&scene["parts"][i]["role"], &scene["parts"][i]["plate"]);
        let (role, plate) = told(0);
        assert_eq!((role.as_str(), plate.as_u64()), (Some("printed"), Some(1)));
        let (role, plate) = told(1);
        assert_eq!((role.as_str(), plate.is_null()), (Some("reference"), true));
        assert!(html.contains("id=\"btnHardware\""));
        assert!(html.contains("Reference hardware"));
    }

    #[test]
    fn reference_hardware_is_on_no_plate_whatever_came_before() {
        let motor = || ViewerPart::assembled(cube_part("motor", 5.0, v3(0.0, 0.0, 0.0)));
        let base = || ViewerPart::assembled(cube_part("base", 5.0, v3(0.0, 0.0, 0.0)));
        let parts = vec![
            base().with_plate(1, Affine::IDENTITY),
            motor().with_plate(2, Affine::IDENTITY).as_reference(),
        ];
        let (scene, _) = extract_scene_json(&Viewer::new("rig", parts).render().unwrap());
        let own = &scene["parts"][1];
        assert_eq!(own["role"], "reference");
        assert!(own["plate"].is_null() && own["plateMat"].is_null(), "{own}");
        assert_eq!(scene["plates"].as_array().unwrap().len(), 1);
        // one that is laid on a plate prints
        let parts = vec![motor().as_reference().with_plate(2, Affine::IDENTITY)];
        let (scene, _) = extract_scene_json(&Viewer::new("rig", parts).render().unwrap());
        let own = &scene["parts"][0];
        assert_eq!(
            (&own["role"], &own["plate"]),
            (&"printed".into(), &2.into())
        );
    }

    #[test]
    fn sparse_and_huge_plate_numbers_keep_only_existing_plates() {
        let a = cube_part("a", 10.0, v3(0.0, 0.0, 0.0));
        let b = cube_part("b", 10.0, v3(20.0, 0.0, 0.0));
        let parts = vec![
            ViewerPart::assembled(a).with_plate(3, Affine::IDENTITY),
            ViewerPart::assembled(b).with_plate(1_000_000_000, Affine::IDENTITY),
        ];
        let html = Viewer::new("sparse", parts).render().unwrap();
        let (scene, _) = extract_scene_json(&html);
        let plates = scene["plates"].as_array().unwrap();
        assert_eq!(plates.len(), 2);
        assert_eq!(plates[0]["number"], 3);
        assert_eq!(plates[1]["number"], 1_000_000_000);
    }

    #[test]
    fn multi_body_parts_sharing_an_owner_stay_grouped_as_one_part() {
        let rgb = |red, green, blue| Color { red, green, blue };
        let plate = cube_part("sign.plate", 20.0, v3(0.0, 0.0, 0.0))
            .with_owner("sign")
            .with_color(rgb(255, 255, 255));
        let bar = cube_part("sign.bar", 10.0, v3(20.0, 0.0, 0.0))
            .with_owner("sign")
            .with_color(rgb(200, 0, 0));
        let parts = vec![
            ViewerPart::assembled(plate).with_plate(1, Affine::IDENTITY),
            ViewerPart::assembled(bar).with_plate(1, Affine::IDENTITY),
        ];
        let html = Viewer::new("grouped", parts).render().unwrap();
        let (scene, _) = extract_scene_json(&html);
        let parts = scene["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0]["name"], "sign");
        assert_eq!(parts[0]["color"], "#ffffff");
        assert_eq!(parts[0]["size"], serde_json::json!([30.0, 20.0, 20.0]));
        let chunks = parts[0]["chunks"].as_array().unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0]["c"], serde_json::json!([255, 255, 255]));
        assert_eq!(chunks[1]["c"], serde_json::json!([200, 0, 0]));
    }

    #[test]
    fn a_motion_is_in_the_page_as_data_for_the_parts_that_it_shows() {
        // two bodies of one part are one part in the page, so the arm is its second one
        let body = |name, at| {
            let part = cube_part(name, 10.0, at).with_owner("base");
            ViewerPart::assembled(part).with_plate(1, Affine::IDENTITY)
        };
        let parts = vec![
            body("base.a", v3(0.0, 0.0, 0.0)),
            body("base.b", v3(20.0, 0.0, 0.0)),
            ViewerPart::assembled(cube_part("arm", 10.0, v3(0.0, 0.0, 20.0))),
        ];
        let through = v3(1.0, 2.0, 3.0);
        let turn = PartMove::Turn {
            around: Axis {
                through,
                direction: Direction::Z,
            },
            ratio: -0.5,
        };
        let slide = PartMove::Slide {
            along: Direction::X.reversed(),
            ratio: 0.25,
        };
        let size = Bounds {
            low: v3(0.0, 0.0, 0.0),
            high: v3(10.0, 10.0, 10.0),
        };
        let way = |at: f64| Affine::shift(v3(at * at / 100.0, 0.0, 0.0));
        let path = PartPath::new(0.0, 100.0, size, way).unwrap();
        let motion = Track::Motion {
            name: "arm".into(),
            unit: DriveUnit::Degrees,
            range: [0.0, 100.0],
            movers: vec![
                Mover {
                    parts: vec![2],
                    track: PartTrack::Moves(vec![turn, slide]),
                },
                Mover {
                    parts: vec![0, 1],
                    track: PartTrack::Path(path),
                },
            ],
        };
        let html = Viewer::new("moving", parts)
            .with_tracks(vec![motion])
            .render()
            .unwrap();
        let (scene, _) = extract_scene_json(&html);
        let track = &scene["tracks"][0];
        assert_eq!(track["kind"], "motion");
        assert_eq!(track["name"], "arm");
        assert_eq!(track["unit"], "deg");
        assert_eq!([&track["from"], &track["to"]], [0.0, 100.0]);
        assert_eq!(
            track["movers"][0],
            serde_json::json!({"parts": [1], "moves": [
                {"turn": {"through": [1.0, 2.0, 3.0], "axis": [0.0, 0.0, 1.0], "ratio": -0.5}},
                {"slide": {"along": [-1.0, 0.0, 0.0], "ratio": 0.25}},
            ]})
        );
        let base = &track["movers"][1];
        assert_eq!(base["parts"], serde_json::json!([0]));
        let places = base["path"]["places"].as_array().unwrap();
        assert!((2..=MOST_PLACES).contains(&places.len()));
        let last = places.last().unwrap();
        assert_eq!(last["at"], 100.0);
        assert_eq!(last["mat"][12], 100.0);
    }

    /// A page with one cube, and a motion that takes it along a path
    fn along_a_path([from, to]: [f64; 2], way: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
        let size = Bounds {
            low: v3(0.0, 0.0, 0.0),
            high: v3(10.0, 10.0, 10.0),
        };
        let way = |at: f64| Affine::shift(v3(way(at), 0.0, 0.0));
        let path = PartPath::new(from, to, size, way).unwrap();
        let motion = Track::Motion {
            name: "arm".into(),
            unit: DriveUnit::Millimeters,
            range: [from, to],
            movers: vec![Mover {
                parts: vec![0],
                track: PartTrack::Path(path),
            }],
        };
        let cube = ViewerPart::assembled(cube_part("arm", 10.0, v3(0.0, 0.0, 0.0)));
        let page = Viewer::new("moving", vec![cube]).with_tracks(vec![motion]);
        let (scene, _) = extract_scene_json(&page.render().unwrap());
        let places = scene["tracks"][0]["movers"][0]["path"]["places"].clone();
        let number = |value: &serde_json::Value| value.as_f64().unwrap();
        let places = places.as_array().unwrap().iter();
        places
            .map(|own| (number(&own["at"]), number(&own["mat"][12])))
            .collect()
    }

    #[test]
    fn a_path_in_the_page_has_one_place_for_each_value_of_the_drive() {
        // the jerk in the middle is cut into pieces that are shorter than what the page tells apart
        let jerk = |at: f64| {
            let near = (at - 0.025) / 8e-6;
            10.0 * near / (1.0 + near * near).sqrt()
        };
        for range in [[0.0, 0.05], [0.05, 0.0]] {
            let places = along_a_path(range, jerk);
            let is_onward = |w: &[(f64, f64)]| (w[1].0 - w[0].0) * (range[1] - range[0]) > 0.0;
            assert!(places.windows(2).all(is_onward), "{places:?}");
            let ends = [places[0], places[places.len() - 1]];
            assert_eq!(ends.map(|end| end.0), range);
            for (at, x) in ends {
                assert!((x - jerk(at)).abs() < 1e-6, "{x} at {at}");
            }
        }
    }

    #[test]
    fn a_path_over_the_shortest_range_keeps_both_of_its_ends() {
        let places = along_a_path([0.0, 1e-7], |at| at * 1e7);
        assert_eq!(places, [(0.0, 0.0), (0.0, 1.0)]);
    }

    #[test]
    fn a_turn_about_an_axis_out_of_reach_is_refused() {
        for x in [f64::NAN, f64::INFINITY, feruscad_kernel::REACH + 1.0] {
            let around = Axis {
                through: v3(x, 0.0, 0.0),
                direction: Direction::Z,
            };
            let motion = Track::Motion {
                name: "arm".into(),
                unit: DriveUnit::Degrees,
                range: [0.0, 90.0],
                movers: vec![Mover {
                    parts: vec![0],
                    track: PartTrack::Moves(vec![PartMove::Turn { around, ratio: 1.0 }]),
                }],
            };
            let cube = ViewerPart::assembled(cube_part("arm", 10.0, v3(0.0, 0.0, 0.0)));
            let page = Viewer::new("one", vec![cube]).with_tracks(vec![motion]);
            assert_eq!(
                page.render().map(drop),
                Err(SheetError::BadTrack(TrackError::BadAxis))
            );
        }
    }

    #[test]
    fn a_path_without_a_finite_middle_is_refused() {
        for bounds in [
            Bounds::NONE,
            Bounds {
                low: v3(0.0, 0.0, 0.0),
                high: v3(1.0, f64::INFINITY, 1.0),
            },
            Bounds {
                low: v3(f64::NAN, 0.0, 0.0),
                high: v3(1.0, 1.0, 1.0),
            },
        ] {
            let path = PartPath::new(0.0, 1.0, bounds, |_| Affine::IDENTITY).unwrap();
            let track = Track::Motion {
                name: "arm".into(),
                unit: DriveUnit::Millimeters,
                range: [0.0, 1.0],
                movers: vec![Mover {
                    parts: vec![0],
                    track: PartTrack::Path(path),
                }],
            };
            assert_eq!(track.check(1), Err(TrackError::BadPath));
        }
    }

    #[test]
    fn a_track_that_leaves_a_part_without_a_place_is_refused() {
        let motion = |range, parts: Vec<usize>, ratio| Track::Motion {
            name: "arm".into(),
            unit: DriveUnit::Millimeters,
            range,
            movers: vec![Mover {
                parts,
                track: PartTrack::Moves(vec![PartMove::Slide {
                    along: Direction::X,
                    ratio,
                }]),
            }],
        };
        let still = Track::Motion {
            name: "arm".into(),
            unit: DriveUnit::Degrees,
            range: [0.0, 1.0],
            movers: vec![],
        };
        let order = |steps| Track::Assembly {
            name: "Assembly order".into(),
            steps,
        };
        let step = |part, distance| Insertion {
            name: "arm".into(),
            parts: vec![part],
            toward: Direction::Z,
            distance,
        };
        let rendered = |track| {
            let cube = ViewerPart::assembled(cube_part("arm", 10.0, v3(0.0, 0.0, 0.0)));
            let page = Viewer::new("one", vec![cube]).with_tracks(vec![track]);
            page.render().map(drop)
        };
        for good in [
            motion([5.0, -5.0], vec![0], -2.0),
            order(vec![step(0, 1e6)]),
        ] {
            assert_eq!(rendered(good), Ok(()));
        }
        for (track, why) in [
            (still, TrackError::Empty),
            (order(vec![]), TrackError::Empty),
            (motion([0.0, 1.0], vec![], 1.0), TrackError::Empty),
            (
                order(vec![Insertion {
                    parts: vec![],
                    ..step(0, 1.0)
                }]),
                TrackError::Empty,
            ),
            (motion([3.0, 3.0], vec![0], 1.0), TrackError::BadRange),
            (motion([0.0, f64::NAN], vec![0], 1.0), TrackError::BadRange),
            (
                motion([f64::INFINITY, 0.0], vec![0], 1.0),
                TrackError::BadRange,
            ),
            (motion([0.0, 1.0], vec![0], f64::NAN), TrackError::BadRatio),
            (motion([0.0, 1.0], vec![0], 1e300), TrackError::BadRatio),
            (order(vec![step(0, 0.0)]), TrackError::BadDistance),
            (order(vec![step(0, f64::NAN)]), TrackError::BadDistance),
            (
                motion([0.0, 1.0], vec![0, 1], 1.0),
                TrackError::MissingPart { part: 1 },
            ),
            (
                order(vec![step(7, 1.0)]),
                TrackError::MissingPart { part: 7 },
            ),
        ] {
            assert_eq!(rendered(track), Err(SheetError::BadTrack(why)));
        }
    }

    #[test]
    fn an_assembly_order_is_in_the_page_as_steps() {
        let cube = |name, z| ViewerPart::assembled(cube_part(name, 10.0, v3(0.0, 0.0, z)));
        let step = |name: &str, part, distance| Insertion {
            name: name.into(),
            parts: vec![part],
            toward: Direction::Z.reversed(),
            distance,
        };
        let html = Viewer::new("stack", vec![cube("base", 0.0), cube("lid", 10.0)])
            .with_tracks(vec![Track::Assembly {
                name: "Assembly order".into(),
                steps: vec![step("lid", 1, 40.0)],
            }])
            .render()
            .unwrap();
        let (scene, _) = extract_scene_json(&html);
        assert_eq!(
            scene["tracks"],
            serde_json::json!([{"kind": "assembly", "name": "Assembly order", "steps": [
                {"name": "lid", "parts": [1], "toward": [0.0, 0.0, -1.0], "distance": 40.0},
            ]}])
        );
        let still = Viewer::new("stack", vec![cube("base", 0.0)]);
        let (scene, _) = extract_scene_json(&still.render().unwrap());
        assert_eq!(scene["tracks"], serde_json::json!([]));
    }

    #[test]
    fn a_page_fits_a_frame_of_any_size_and_has_its_controls() {
        let cube = ViewerPart::assembled(cube_part("base", 10.0, v3(0.0, 0.0, 0.0)));
        let html = Viewer::new("one", vec![cube]).render().unwrap();
        assert!(!html.contains("dvh") && !html.contains("100vh") && !html.contains("100vw"));
        assert!(!html.contains("__FCAD_"));
        for control in [
            "btnUp",
            "trackSelect",
            "btnPlay",
            "playRange",
            "btnSpeed",
            "btnRewind",
        ] {
            assert!(html.contains(&format!("id=\"{control}\"")), "{control}");
        }
        assert!(html.contains("ghost.textContent = \"Ghost\""));
        assert!(html.contains("function cameraBasis()"));
    }

    #[test]
    fn placeholder_tokens_in_title_or_part_names_are_never_expanded() {
        let sneaky = cube_part("__FCAD_TITLE__ __FCAD_BIN__", 10.0, v3(0.0, 0.0, 0.0));
        let html = Viewer::new(
            "__FCAD_DATA__ __FCAD_BIN__",
            vec![ViewerPart::assembled(sneaky)],
        )
        .render()
        .unwrap();
        assert!(html.contains("<title>__FCAD_DATA__ __FCAD_BIN__</title>"));
        let (scene, b64) = extract_scene_json(&html);
        assert_eq!(scene["title"], "__FCAD_DATA__ __FCAD_BIN__");
        assert_eq!(scene["parts"][0]["name"], "__FCAD_TITLE__ __FCAD_BIN__");
        assert_eq!(html.matches(&b64).count(), 1);
    }

    #[test]
    fn viewer_triangle_cap_stops_oversized_meshes() {
        assert!(check_triangle_limit(MOST_VIEWER_TRIANGLES).is_ok());
        assert_eq!(
            check_triangle_limit(MOST_VIEWER_TRIANGLES + 1),
            Err(SheetError::TooManyViewerTriangles)
        );
    }

    #[test]
    fn html_and_script_closing_sequences_are_escaped() {
        let danger = cube_part("</script><img onerror=1>", 10.0, v3(0.0, 0.0, 0.0));
        let html = Viewer::new(
            "a <b & \"c\"> </script>",
            vec![ViewerPart::assembled(danger)],
        )
        .render()
        .unwrap();
        assert!(html.contains("<title>a &lt;b &amp; &quot;c&quot;&gt; &lt;/script&gt;</title>"));
        assert_eq!(html.matches("</script>").count(), 1);
        let (scene, _) = extract_scene_json(&html);
        assert_eq!(scene["parts"][0]["name"], "</script><img onerror=1>");
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (input, want) in [
            (&b""[..], ""),
            (&b"f"[..], "Zg=="),
            (&b"fo"[..], "Zm8="),
            (&b"foo"[..], "Zm9v"),
            (&b"foob"[..], "Zm9vYg=="),
            (&b"fooba"[..], "Zm9vYmE="),
            (&b"foobar"[..], "Zm9vYmFy"),
        ] {
            assert_eq!(encode_base64(input), want);
        }
    }

    /// The part of the script that reads a link, which stands on its own
    fn hash_script(html: &str) -> &str {
        let (_, rest) = html.split_once("// <hash-state>").expect("its start");
        rest.split_once("// </hash-state>").expect("its end").0
    }

    #[test]
    fn a_viewer_follows_the_link_that_opens_it_and_each_change_of_it() {
        let part = ViewerPart::assembled(cube_part("lid", 10.0, v3(0.0, 0.0, 0.0)));
        let html = Viewer::new("box", vec![part]).render().unwrap();
        assert!(hash_script(&html).contains("function parseHash(hash)"));
        for once in [
            "parseHash(window.location.hash)",
            "  applyHash();\n",
            "window.addEventListener(\"hashchange\", applyHash)",
        ] {
            assert_eq!(html.matches(once).count(), 1, "{once}");
        }
        for view in ["iso", "front", "back", "left", "right", "top", "bottom"] {
            assert!(html.contains(&format!("    {view}: [")), "{view}");
        }
    }

    /// Runs the script itself where Node is there. Without it, the test before this one is all there is
    #[test]
    fn a_link_is_read_and_what_is_wrong_in_it_is_left_out() {
        let nothing = r#"{"known":false,"view":null,"cut":null,"explode":null,"hide":[]}"#;
        let huge_cut = format!("#cut=z:{}", "9".repeat(400));
        let cases = [
            (
                "#view=front&cut=z:12&explode=0.4&hide=lid",
                r#"{"known":true,"view":"front","cut":{"axis":2,"at":12},"explode":0.4,"hide":["lid"]}"#,
            ),
            (
                "#cut=X:-1.5mm&hide=lid,base%2Dplate&hide=pin&view=ISO",
                r#"{"known":true,"view":"iso","cut":{"axis":0,"at":-1.5},"explode":null,"hide":["lid","base-plate","pin"]}"#,
            ),
            (
                "#explode=7",
                r#"{"known":true,"view":null,"cut":null,"explode":1,"hide":[]}"#,
            ),
            (
                "#hide=part%2Cone,part2",
                r#"{"known":true,"view":null,"cut":null,"explode":null,"hide":["part,one","part2"]}"#,
            ),
            ("#hide=,", nothing),
            ("#hide=", nothing),
            (
                "#hide=lid,%E0%A4%A",
                r#"{"known":true,"view":null,"cut":null,"explode":null,"hide":["lid"]}"#,
            ),
            (huge_cut.as_str(), nothing),
            // one that is wrong takes nothing from the others
            (
                "#view=up&cut=z&explode=lots&color=red&hide=%E0%A4%A&=&&view=top",
                r#"{"known":true,"view":"top","cut":null,"explode":null,"hide":[]}"#,
            ),
            ("", nothing),
            ("#", nothing),
            ("#section-3", nothing),
            ("#view=constructor&__proto__=1", nothing),
            ("#cut=w:3&cut=z:&cut=z:1e9&cut=z:NaN&explode=-1", nothing),
        ];
        let part = ViewerPart::assembled(cube_part("lid", 10.0, v3(0.0, 0.0, 0.0)));
        let html = Viewer::new("box", vec![part]).render().unwrap();
        let links: Vec<&str> = cases.iter().map(|(link, _)| *link).collect();
        let script = format!(
            "{}\nfor (const link of {}) console.log(JSON.stringify(parseHash(link)));",
            hash_script(&html),
            serde_json::to_string(&links).unwrap()
        );
        let node = std::process::Command::new("node")
            .args(["-e", &script])
            .output();
        let Ok(output) = node else {
            eprintln!("there is no Node, so the script did not run");
            return;
        };
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), cases.len(), "{text}");
        for ((link, want), got) in cases.iter().zip(text.lines()) {
            assert_eq!(got, *want, "{link}");
        }
    }
}
