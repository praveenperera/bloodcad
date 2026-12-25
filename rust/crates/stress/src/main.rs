//! `stress`, which runs whole families of hard cases

use std::collections::BTreeMap;
use std::fs::{create_dir_all, read_to_string, write};
use std::io::{Write as _, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use eyre::{Result, bail};
use feruscad_kernel::{FileError, Solid};
use feruscad_stress::arrays::{Array, array_judge};
use feruscad_stress::broken::{BrokenVerdict, Damage, broken_judge};
use feruscad_stress::cases::{Case, Family};
use feruscad_stress::chains::{ChainVerdict, chain_judge, line_judge};
use feruscad_stress::cuts::{
    CutTimes, cut_judge, large_ball, large_lattice, part_of_off, time_cuts,
};
use feruscad_stress::digest::{
    digest_any_shells, digest_array, digest_broken, digest_chain, digest_edges, digest_edited,
    digest_features, digest_file, digest_flat, digest_found, digest_frame, digest_free,
    digest_grip, digest_grown, digest_inlay, digest_laid, digest_machined, digest_made,
    digest_mixed, digest_nozzle, digest_of, digest_pair, digest_parts, digest_picture,
    digest_printing, digest_repeated, digest_shells, digest_sizes, digest_skin, digest_steps,
    digest_stored, digest_stretched, digest_swept, digest_texture, digest_thinned, digest_trimmed,
    digest_walls, digest_wire,
};
use feruscad_stress::drawings::{Flat, FlatVerdict, flat_judge};
use feruscad_stress::edges::family::Edges;
use feruscad_stress::edges::verdict::EdgeVerdict;
use feruscad_stress::edited::{Edited, EditedVerdict, edited_judge};
use feruscad_stress::exact::{ExactVerdict, exact_judge, save_exact};
use feruscad_stress::frames::{FrameVerdict, Framed, frame_judge};
use feruscad_stress::free::{Free, FreeVerdict, free_judge};
use feruscad_stress::grown::{Grown, GrownVerdict, grown_judge};
use feruscad_stress::hostile::judge::HostileVerdict;
use feruscad_stress::hostile::recipes::{Hostile, Recipe};
use feruscad_stress::judge::{Verdict, judge};
use feruscad_stress::known::{Known, KnownVerdict, known_judge};
use feruscad_stress::laid::{LaidPart, LaidVerdict, laid_judge};
use feruscad_stress::machined::Machined;
use feruscad_stress::mechanisms::{Mechanism, MechanismVerdict};
use feruscad_stress::pictures::{PictureVerdict, Pictured, picture_judge};
use feruscad_stress::repeated::{RepeatVerdict, Repeated, repeat_judge};
use feruscad_stress::shells::family::Shells;
use feruscad_stress::shells::judge::{WallCalls, WallVerdict, shell_judge};
use feruscad_stress::shown::{ShownVerdict, shown_judge};
use feruscad_stress::skins::{Host, SkinRun, SkinVerdict, TextureRun};
use feruscad_stress::stops::{Task as LongTask, stop_early, tasks};
use feruscad_stress::stored::Digits;
use feruscad_stress::stretched::{StretchVerdict, Stretched, stretch_judge};
use feruscad_stress::swept::Swept;
use feruscad_stress::swept::judge::{SweptVerdict, swept_judge};
use feruscad_stress::swept::made::Made;
use feruscad_stress::thinned::{Thinned, ThinnedVerdict, thinned_judge};
use feruscad_stress::trimmed::{Trimmed, TrimmedVerdict, trimmed_judge};
use feruscad_stress::written::{FileVerdict, Written, file_judge};
use mimalloc::MiMalloc;
use rayon::prelude::*;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

const USAGE: &str = "usage: stress pairs FAMILY|all FIRST_SEED COUNT           the three Booleans of pairs of solids
       stress chains FAMILY|all FIRST_SEED COUNT          runs of Booleans, each with and without what the kernel leaves out
       stress hostile FAMILY|all FIRST_SEED COUNT         runs of Booleans on hostile shapes, judged with whole numbers of any length
       stress arrays FAMILY|all FIRST_SEED COUNT          parts of many steps with an exact volume, area and number of shells
       stress drawings FAMILY|all FIRST_SEED COUNT        Booleans, offsets and cut corners of flat drawings
       stress edges FAMILY|all FIRST_SEED COUNT           rounds and flats against their exact surfaces
       stress skins FAMILY|all FIRST_SEED COUNT           details on random round walls, drawings that fall onto balls, and lines on faces
       stress textures FAMILY|all FIRST_SEED COUNT        textures on random round walls, whole turned faces and free surfaces
       stress fields FAMILY|all FIRST_SEED COUNT          offsets, lattices, sweeps, repairs and blends from a grid
       stress free FAMILY|all FIRST_SEED COUNT            walls, blocks and filled solids from free surfaces, patches, lofts and sweeps
       stress trimmed FAMILY|all FIRST_SEED COUNT         bodies of exact surfaces that are cut out along edges
       stress repeated FAMILY|all FIRST_SEED COUNT        parts in rows, grids and circles, and with their mirror image
       stress stretched FAMILY|all FIRST_SEED COUNT       parts that get longer or shorter where they run straight
       stress frames FAMILY|all FIRST_SEED COUNT          round bars between random points, some of them trimmed
       stress laid FAMILY|all FIRST_SEED COUNT            parts laid on the bed in every way, and which way prints best
       stress features FAMILY|all FIRST_SEED COUNT        what the finder says about parts with known holes, slots and steps
       stress pictures FAMILY|all FIRST_SEED COUNT        pictures of two solids against rays through all of their triangles
       stress edits FAMILY|all FIRST_SEED COUNT           features and faces of parts that move or get another size, drills, pockets and roofs
       stress shells any|exact FAMILY|all FIRST_SEED COUNT walls and offsets, measured from the faces of the part
       stress sweeps FAMILY|all FIRST_SEED COUNT          sweeps, tubes, lofts, springs and pipes with a known shape and wall
       stress shown FAMILY|all FIRST_SEED COUNT           surfaces found in files against those the part was made with
       stress exact FAMILY|all FIRST_SEED COUNT           STEP files with exact round faces against the surfaces of the part
       stress save exact FAMILY|all FIRST_SEED COUNT FOLDER  those files, and what each has to hold in facts.txt
       stress broken DAMAGE|all FIRST_SEED COUNT          repairs of damaged parts against the sound ones
       stress simplify FAMILY|gaps|all FIRST_SEED COUNT   solids with fewer triangles against what they were
       stress files FORMAT|all FIRST_SEED COUNT           files of other programs, one in four whole and the others damaged
       stress mechanisms FAMILY|all FIRST_SEED COUNT      assemblies, mates, gears and movements against known places and shapes
       stress save FORMAT|all FIRST_SEED COUNT FOLDER     the files of these seeds, for another program to read
       stress cuts PART COUNT                             pits in a large part, each with and without what the kernel leaves out
       stress time cuts PART COUNT RUNS                   how long the same pits take one after the other and at once
       stress stops NAME|all TRIES                        how soon long work ends after another thread asks it to
       stress digest pairs|chains|parts|sizes|features|machined|edits|stored|found|broken|simplify|arrays|drawings|skins|wires|grips|inlays|textures|nozzles|fields|free|trimmed|stretched|repeated|frames|laid|printing|walls|edges|shells|any-shells|sweeps|made|steps|files|mechanisms|pictures FAMILY|all FIRST_SEED COUNT   a line for each seed that changes with any bit
A PART is `ball TRIANGLES`, `lattice TRIANGLES` or `file FILE.off`
The exit status is 0 when nothing is wrong, 1 when something is and 2 for a wrong command line";

/// How many faulty seeds of a family get a line of their own
const SHOWN: usize = 12;

/// How many random places a result is compared at
const HOSTILE_PLACES: usize = 400;

/// Cells of a grid along the longest side of a solid that gets fewer triangles
const THINNED_CELLS: u64 = 24;

/// The seeds of a run
#[derive(Clone, Copy)]
struct Seeds {
    first: u64,
    count: u64,
}

impl Seeds {
    fn parse(first: &str, count: &str) -> Option<Self> {
        Some(Self {
            first: first.parse().ok()?,
            count: count.parse().ok()?,
        })
    }

    /// Does one job for each seed on all threads. The answers are in the order of the seeds
    fn each<T: Send>(self, job: impl Fn(u64) -> T + Sync) -> Vec<(u64, T)> {
        let seeds: Vec<u64> = (self.first..self.first + self.count).collect();
        seeds
            .into_par_iter()
            .with_max_len(1)
            .map(|seed| (seed, job(seed)))
            .collect()
    }
}

/// The families of a name, or nothing for a name that no family has
fn families<F: Copy>(all: &[F], name: &str, name_of: impl Fn(F) -> &'static str) -> Option<Vec<F>> {
    let found: Vec<F> = all
        .iter()
        .copied()
        .filter(|&f| name == "all" || name_of(f) == name)
        .collect();
    (!found.is_empty()).then_some(found)
}

/// What to do
enum Command {
    Families(Task, Seeds),
    /// Writes the files of seeds into a folder
    Save {
        formats: Vec<Written>,
        seeds: Seeds,
        folder: PathBuf,
    },
    SaveExact {
        families: Vec<Machined>,
        seeds: Seeds,
        folder: PathBuf,
    },
    Cuts {
        part: LargePart,
        count: u32,
    },
    Time {
        part: LargePart,
        count: u32,
        runs: u32,
    },
    /// Of the tasks whose names hold a word
    Stops {
        name: String,
        tries: u32,
    },
}

/// What many small cuts go into
enum LargePart {
    /// With about so many triangles
    Ball(f64),
    /// With about so many triangles
    Lattice(f64),
    /// From an OFF file
    File(PathBuf),
}

impl LargePart {
    fn parse(kind: &str, what: &str) -> Option<Self> {
        let triangles = || what.parse::<u32>().ok().map(f64::from);
        Some(match kind {
            "ball" => Self::Ball(triangles()?),
            "lattice" => Self::Lattice(triangles()?),
            "file" => Self::File(what.into()),
            _ => return None,
        })
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Ball(_) => "ball",
            Self::Lattice(_) => "lattice",
            Self::File(_) => "part from a file",
        }
    }

    fn make(&self) -> Result<Solid> {
        Ok(match self {
            Self::Ball(triangles) => large_ball(*triangles)?,
            Self::Lattice(triangles) => large_lattice(*triangles)?,
            Self::File(path) => part_of_off(&read_to_string(path)?)?,
        })
    }
}

/// What to do with families of cases
enum Task {
    Pairs(Vec<Family>),
    Hostile(Vec<Hostile>),
    Chains(Vec<Family>),
    Arrays(Vec<Array>),
    Drawings(Vec<Flat>),
    Edges(Vec<Edges>),
    Skins(Vec<SkinRun>),
    Textures(Vec<TextureRun>),
    Fields(Vec<Grown>),
    Free(Vec<Free>),
    Pictures(Vec<Pictured>),
    Trimmed(Vec<Trimmed>),
    Stretched(Vec<Stretched>),
    Repeated(Vec<Repeated>),
    Frames(Vec<Framed>),
    Laid(Vec<LaidPart>),
    Features(Vec<Known>),
    Edited(Vec<Edited>),
    Shells(Vec<Shells>, WallCalls),
    Swept(Vec<Swept>),
    Shown(Vec<Machined>),
    Exact(Vec<Machined>),
    Broken(Vec<Damage>),
    Thinned(Vec<Thinned>),
    Files(Vec<Written>),
    Mechanisms(Vec<Mechanism>),
    DigestPairs(Vec<Family>),
    DigestChains(Vec<Family>),
    DigestParts(Vec<Family>),
    DigestSizes(Vec<Family>),
    DigestFeatures(Vec<Family>),
    DigestMachined(Vec<Machined>),
    DigestEdited(Vec<Edited>),
    DigestStored(Vec<Family>),
    DigestFound(Vec<Machined>),
    DigestBroken(Vec<Damage>),
    DigestThinned(Vec<Thinned>),
    DigestArrays(Vec<Array>),
    DigestDrawings(Vec<Flat>),
    DigestEdges(Vec<Edges>),
    DigestPrinting(Vec<Family>),
    DigestWalls(Vec<Family>),
    DigestSteps(Vec<Family>),
    DigestSkins(Vec<Host>),
    DigestGrips(Vec<Host>),
    DigestWires(Vec<Host>),
    DigestTextures(Vec<TextureRun>),
    DigestInlays,
    DigestNozzles(Vec<Flat>),
    DigestFields(Vec<Grown>),
    DigestShells(Vec<Shells>),
    DigestMixed,
    DigestSwept(Vec<Swept>),
    DigestMade(Vec<Made>),
    DigestAnyShells(Vec<Shells>),
    DigestFree(Vec<Free>),
    DigestPictures(Vec<Pictured>),
    DigestTrimmed(Vec<Trimmed>),
    DigestStretched(Vec<Stretched>),
    DigestRepeated(Vec<Repeated>),
    DigestFrames(Vec<Framed>),
    DigestLaid(Vec<LaidPart>),
    DigestFiles(Vec<Written>),
    DigestMechanisms(Vec<Mechanism>),
}

fn parse(args: &[String]) -> Option<Command> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let pairs = |name: &str| families(&Family::ALL, name, Family::name);
    let arrays = |name: &str| families(&Array::ALL, name, Array::name);
    let machined = |name: &str| families(&Machined::ALL, name, Machined::name);
    let flats = |name: &str| families(&Flat::ALL, name, Flat::name);
    let edges = |name: &str| families(&Edges::ALL, name, Edges::name);
    let skins = |name: &str| families(&SkinRun::ALL, name, SkinRun::name);
    let hosts = |name: &str| families(&Host::ALL, name, Host::name);
    let textures = |name: &str| families(&TextureRun::ALL, name, TextureRun::name);
    let grown = |name: &str| families(&Grown::ALL, name, Grown::name);
    let free = |name: &str| families(&Free::ALL, name, Free::name);
    let pictures = |name: &str| families(&Pictured::ALL, name, Pictured::name);
    let trimmed = |name: &str| families(&Trimmed::ALL, name, Trimmed::name);
    let stretched = |name: &str| families(&Stretched::ALL, name, Stretched::name);
    let repeated = |name: &str| families(&Repeated::ALL, name, Repeated::name);
    let framed = |name: &str| families(&Framed::ALL, name, Framed::name);
    let laid = |name: &str| families(&LaidPart::ALL, name, LaidPart::name);
    let formats = |name: &str| families(&Written::ALL, name, Written::name);
    let edited = |name: &str| families(&Edited::ALL, name, Edited::name);
    let known = |name: &str| families(&Known::ALL, name, Known::name);
    let damages = |name: &str| families(&Damage::ALL, name, Damage::name);
    let thinned = |name: &str| families(&Thinned::all(), name, Thinned::name);
    let mechanisms = |name: &str| families(&Mechanism::ALL, name, Mechanism::name);
    let shells = |name: &str| families(&Shells::ALL, name, Shells::name);
    let swept = |name: &str| families(&Swept::ALL, name, Swept::name);
    let made = |name: &str| families(&Made::ALL, name, Made::name);
    let (task, first, count) = match *words.as_slice() {
        ["pairs", name, first, count] => (Task::Pairs(pairs(name)?), first, count),
        ["hostile", name, first, count] => (
            Task::Hostile(families(&Hostile::ALL, name, Hostile::name)?),
            first,
            count,
        ),
        ["chains", name, first, count] => (Task::Chains(pairs(name)?), first, count),
        ["arrays", name, first, count] => (Task::Arrays(arrays(name)?), first, count),
        ["drawings", name, first, count] => (Task::Drawings(flats(name)?), first, count),
        ["edges", name, first, count] => (Task::Edges(edges(name)?), first, count),
        ["skins", name, first, count] => (Task::Skins(skins(name)?), first, count),
        ["textures", name, first, count] => (Task::Textures(textures(name)?), first, count),
        ["fields", name, first, count] => (Task::Fields(grown(name)?), first, count),
        ["free", name, first, count] => (Task::Free(free(name)?), first, count),
        ["pictures", name, first, count] => (Task::Pictures(pictures(name)?), first, count),
        ["trimmed", name, first, count] => (Task::Trimmed(trimmed(name)?), first, count),
        ["stretched", name, first, count] => (Task::Stretched(stretched(name)?), first, count),
        ["repeated", name, first, count] => (Task::Repeated(repeated(name)?), first, count),
        ["frames", name, first, count] => (Task::Frames(framed(name)?), first, count),
        ["digest", "frames", name, first, count] => {
            (Task::DigestFrames(framed(name)?), first, count)
        }
        ["laid", name, first, count] => (Task::Laid(laid(name)?), first, count),
        ["digest", "laid", name, first, count] => (Task::DigestLaid(laid(name)?), first, count),
        ["features", name, first, count] => (Task::Features(known(name)?), first, count),
        ["sweeps", name, first, count] => (Task::Swept(swept(name)?), first, count),
        ["edits", name, first, count] => (Task::Edited(edited(name)?), first, count),
        ["digest", "edits", name, first, count] => {
            (Task::DigestEdited(edited(name)?), first, count)
        }
        ["shells", calls, name, first, count] => (
            Task::Shells(shells(name)?, WallCalls::named(calls)?),
            first,
            count,
        ),
        ["shown", name, first, count] => (Task::Shown(machined(name)?), first, count),
        ["exact", name, first, count] => (Task::Exact(machined(name)?), first, count),
        ["save", "exact", name, first, count, folder] => {
            return Some(Command::SaveExact {
                families: machined(name)?,
                seeds: Seeds::parse(first, count)?,
                folder: folder.into(),
            });
        }
        ["broken", name, first, count] => (Task::Broken(damages(name)?), first, count),
        ["simplify", name, first, count] => (Task::Thinned(thinned(name)?), first, count),
        ["files", name, first, count] => (Task::Files(formats(name)?), first, count),
        ["mechanisms", name, first, count] => (Task::Mechanisms(mechanisms(name)?), first, count),
        ["digest", "mechanisms", name, first, count] => {
            (Task::DigestMechanisms(mechanisms(name)?), first, count)
        }
        ["digest", "files", name, first, count] => {
            (Task::DigestFiles(formats(name)?), first, count)
        }
        ["save", name, first, count, folder] => {
            return Some(Command::Save {
                formats: formats(name)?,
                seeds: Seeds::parse(first, count)?,
                folder: folder.into(),
            });
        }
        ["digest", "pairs", name, first, count] => (Task::DigestPairs(pairs(name)?), first, count),
        ["digest", "chains", name, first, count] => {
            (Task::DigestChains(pairs(name)?), first, count)
        }
        ["digest", "parts", name, first, count] => (Task::DigestParts(pairs(name)?), first, count),
        ["digest", "sizes", name, first, count] => (Task::DigestSizes(pairs(name)?), first, count),
        ["digest", "walls", name, first, count] => (Task::DigestWalls(pairs(name)?), first, count),
        ["digest", "steps", name, first, count] => (Task::DigestSteps(pairs(name)?), first, count),
        ["digest", "features", name, first, count] => {
            (Task::DigestFeatures(pairs(name)?), first, count)
        }
        ["digest", "machined", name, first, count] => {
            (Task::DigestMachined(machined(name)?), first, count)
        }
        ["digest", "stored", name, first, count] => {
            (Task::DigestStored(pairs(name)?), first, count)
        }
        ["digest", "found", name, first, count] => {
            (Task::DigestFound(machined(name)?), first, count)
        }
        ["digest", "broken", name, first, count] => {
            (Task::DigestBroken(damages(name)?), first, count)
        }
        ["digest", "simplify", name, first, count] => {
            (Task::DigestThinned(thinned(name)?), first, count)
        }
        ["digest", "arrays", name, first, count] => {
            (Task::DigestArrays(arrays(name)?), first, count)
        }
        ["digest", "drawings", name, first, count] => {
            (Task::DigestDrawings(flats(name)?), first, count)
        }
        ["digest", "edges", name, first, count] => (Task::DigestEdges(edges(name)?), first, count),
        ["digest", "printing", name, first, count] => {
            (Task::DigestPrinting(pairs(name)?), first, count)
        }
        ["digest", "skins", name, first, count] => (Task::DigestSkins(hosts(name)?), first, count),
        ["digest", "grips", name, first, count] => (Task::DigestGrips(hosts(name)?), first, count),
        ["digest", "wires", name, first, count] => (Task::DigestWires(hosts(name)?), first, count),
        ["digest", "textures", name, first, count] => {
            (Task::DigestTextures(textures(name)?), first, count)
        }
        ["digest", "inlays", "all", first, count] => (Task::DigestInlays, first, count),
        ["digest", "nozzles", name, first, count] => {
            (Task::DigestNozzles(flats(name)?), first, count)
        }
        ["digest", "fields", name, first, count] => {
            (Task::DigestFields(grown(name)?), first, count)
        }
        ["digest", "shells", "mixed", first, count] => (Task::DigestMixed, first, count),
        ["digest", "any-shells", name, first, count] => {
            (Task::DigestAnyShells(shells(name)?), first, count)
        }
        ["digest", "shells", name, first, count] => {
            (Task::DigestShells(shells(name)?), first, count)
        }
        ["digest", "made", name, first, count] => (Task::DigestMade(made(name)?), first, count),
        ["digest", "sweeps", name, first, count] => (Task::DigestSwept(swept(name)?), first, count),
        ["digest", "free", name, first, count] => (Task::DigestFree(free(name)?), first, count),
        ["digest", "pictures", name, first, count] => {
            (Task::DigestPictures(pictures(name)?), first, count)
        }
        ["digest", "trimmed", name, first, count] => {
            (Task::DigestTrimmed(trimmed(name)?), first, count)
        }
        ["digest", "stretched", name, first, count] => {
            (Task::DigestStretched(stretched(name)?), first, count)
        }
        ["digest", "repeated", name, first, count] => {
            (Task::DigestRepeated(repeated(name)?), first, count)
        }
        ["cuts", kind, part, count] => {
            return Some(Command::Cuts {
                part: LargePart::parse(kind, part)?,
                count: count.parse().ok()?,
            });
        }
        ["time", "cuts", kind, part, count, runs] => {
            return Some(Command::Time {
                part: LargePart::parse(kind, part)?,
                count: count.parse().ok()?,
                runs: runs.parse().ok()?,
            });
        }
        ["stops", name, tries] => {
            return Some(Command::Stops {
                name: name.to_owned(),
                tries: tries.parse().ok()?,
            });
        }
        _ => return None,
    };
    Some(Command::Families(task, Seeds::parse(first, count)?))
}

/// Judges the pairs of one family. Returns the number of faulty seeds
fn pair_campaign(family: Family, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let outcomes = seeds.each(|seed| Case::build(family, seed).ok().map(|c| judge(&c, seed)));
    let verdicts: Vec<(u64, &Verdict)> = outcomes
        .iter()
        .filter_map(|(seed, v)| Some((*seed, v.as_ref()?)))
        .collect();
    let sum = |of: fn(&Verdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let seeds_with = |is: fn(&Verdict) -> bool| verdicts.iter().filter(|(_, v)| is(v)).count();
    for (seed, _) in verdicts.iter().filter(|(_, v)| v.misnamed > 0).take(SHOWN) {
        writeln!(out, "  {name} {seed} wrong face number")?;
    }
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        write!(out, "  {name} {seed}")?;
        for (made, fault) in &v.faults {
            write!(out, " {made}:{fault:?}")?;
        }
        writeln!(out)?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} cases, {bad} faulty, {} refused, {} too thin for a file, {} not built, {} points checked, {} results touch themselves, {} with a wrong face number in {} spots, the others {:.6} mm off at most",
        seeds.count,
        seeds_with(|v| v.refused > 0),
        seeds_with(|v| v.too_thin > 0),
        outcomes.len() - verdicts.len(),
        sum(|v| v.samples),
        sum(|v| v.touching),
        seeds_with(|v| v.misnamed > 0),
        sum(|v| v.named),
        verdicts.iter().fold(0f64, |far, (_, v)| far.max(v.astray)),
    )?;
    Ok(bad)
}

fn hostile_campaign(family: Hostile, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let verdicts: Vec<(u64, Option<HostileVerdict>)> = seeds.each(|seed| {
        let recipe = Recipe::build(family, seed).ok()?;
        Some(recipe.judged(seed, HOSTILE_PLACES))
    });
    let made = || {
        verdicts
            .iter()
            .filter_map(|(seed, v)| Some((*seed, v.as_ref()?)))
    };
    let sum = |of: fn(&HostileVerdict) -> usize| made().map(|(_, v)| of(v)).sum::<usize>();
    let mut show = |what: &str, of: &dyn Fn(&HostileVerdict) -> f64| -> Result<()> {
        let mut rows: Vec<(f64, u64)> = made()
            .map(|(seed, v)| (of(v), seed))
            .filter(|r| r.0 > 0.0)
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        write!(out, "  {name} {what} in {}:", rows.len())?;
        for (x, seed) in rows.iter().take(SHOWN) {
            write!(out, " {x:.2e} ({seed})")?;
        }
        writeln!(out)?;
        Ok(())
    };
    show("astray", &HostileVerdict::astray_by)?;
    show("crossed", &HostileVerdict::crossed_by)?;
    show("crossing known", &|v| {
        f64::from(u8::from(v.is_crossing_known))
    })?;
    show("open", &|v| f64::from(u8::from(v.open)))?;
    show("zero edge", &|v| f64::from(u8::from(v.zero_edge)))?;
    show("refused", &|v| {
        v.refused.map_or(0.0, |(step, _)| 1.0 + step as f64)
    })?;
    show("volume", &|v| v.volume_off.map_or(0.0, f64::abs))?;
    show("misnamed", &|v| v.misnamed.map_or(0.0, |(off, _)| off))?;
    show("stray corner", &|v| v.stray_corner)?;
    show("touches in file", &|v| {
        f64::from(u8::from(v.unfiled == Some(FileError::TouchingSurfaces)))
    })?;
    show("too thin for a file", &|v| {
        f64::from(u8::from(v.is_too_thin()))
    })?;
    show("a STEP file alone", &|v| {
        f64::from(u8::from(v.is_step_alone))
    })?;
    show("faults in file", &|v| v.faults.len() as f64)?;
    show("file without solid", &|v| {
        f64::from(u8::from(v.unsolid.is_some()))
    })?;
    show("folded in file", &|v| v.folded_in_file)?;
    show("books", &|v| v.books_off)?;
    show("swapped", &|v| v.swapped_off)?;
    show("wrong", &|v| f64::from(u8::from(v.is_wrong())))?;
    show("unanswered", &|v| f64::from(u8::from(v.is_unanswered())))?;
    let bad = made()
        .filter(|(_, v)| v.is_wrong() || v.is_unanswered())
        .count();
    writeln!(
        out,
        "{name}: {} recipes, {} not built, {bad} wrong or unanswered, {} steps, {} places, {} triangles",
        seeds.count,
        verdicts.len() - made().count(),
        sum(|v| v.steps),
        sum(|v| v.places),
        sum(|v| v.named),
    )?;
    Ok(bad)
}

fn chain_campaign(family: Family, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let verdicts = seeds.each(|seed| {
        let mut v = chain_judge(family, seed);
        v.add(line_judge(family, seed));
        v
    });
    let sum = |of: fn(&ChainVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed} {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts in {} steps, {} kept, {} refused, {bad} different",
        seeds.count,
        sum(|v| v.steps),
        sum(|v| v.kept),
        sum(|v| v.refused),
    )?;
    Ok(bad)
}

fn array_campaign(family: Array, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let verdicts = seeds.each(|seed| array_judge(family, seed));
    let refused = || verdicts.iter().filter(|(_, v)| v.refused);
    for (seed, _) in refused().take(SHOWN) {
        writeln!(out, "  {name} {seed} refused")?;
    }
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed} {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts in {} steps, {bad} wrong, {} refused, shells counted on {}, {} with a face that moved, {:.6} mm at most",
        seeds.count,
        verdicts.iter().map(|(_, v)| v.steps).sum::<usize>(),
        refused().count(),
        verdicts.iter().filter(|(_, v)| v.counted).count(),
        // rounding alone stays far below this
        verdicts.iter().filter(|(_, v)| v.moved > 1e-7).count(),
        verdicts.iter().fold(0f64, |far, (_, v)| far.max(v.moved)),
    )?;
    Ok(bad)
}

fn drawing_campaign(family: Flat, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let verdicts = seeds.each(|seed| flat_judge(family, seed));
    let sum = |of: fn(&FlatVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let lines = verdicts
        .iter()
        .flat_map(|(seed, v)| v.faults.iter().map(move |f| (seed, f)));
    for (seed, fault) in lines.take(30) {
        writeln!(out, "  {name} {seed}: {fault}")?;
    }
    let bad = sum(|v| v.faults.len());
    writeln!(
        out,
        "{name}: {} cases, {bad} faults, {} results refused, {} points checked, {} solids",
        seeds.count,
        sum(|v| v.refused.len()),
        sum(|v| v.samples),
        sum(|v| v.solids),
    )?;
    Ok(bad)
}

fn edge_campaign(family: Edges, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let verdicts = seeds
        .each(|seed| family.judge(seed))
        .into_iter()
        .map(|(seed, v)| Ok((seed, v?)))
        .collect::<Result<Vec<(u64, EdgeVerdict)>>>()?;
    let lines = verdicts
        .iter()
        .flat_map(|(seed, v)| v.wrong.iter().map(move |fault| (seed, fault)));
    for (seed, fault) in lines.take(SHOWN) {
        writeln!(out, "  {name} {seed}: {fault}")?;
    }
    let sum = |of: fn(&EdgeVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let bad = sum(|v| v.wrong.len());
    writeln!(
        out,
        "{name}: {} right, {bad} wrong, {} refused, of which {} name a size that was tried, {} places looked for, {:.6} mm off at most",
        sum(|v| v.right),
        sum(|v| v.refused),
        sum(|v| v.named),
        sum(|v| v.places),
        verdicts.iter().fold(0f64, |far, (_, v)| far.max(v.off)),
    )?;
    Ok(bad)
}

fn skin_campaign(
    name: &str,
    judge: impl Fn(u64) -> SkinVerdict + Sync,
    seeds: Seeds,
) -> Result<usize> {
    let mut out = stdout().lock();
    let verdicts = seeds.each(judge);
    let count = |is: fn(&SkinVerdict) -> bool| verdicts.iter().filter(|(_, v)| is(v)).count();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} cases, {bad} faults, {} refused, {} solids",
        seeds.count,
        count(|v| v.refused.is_some()),
        count(|v| v.is_built),
    )?;
    Ok(bad)
}

fn field_campaign(family: Grown, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts: Vec<(u64, GrownVerdict)> = seeds
        .each(|seed| grown_judge(family, seed))
        .into_iter()
        .filter_map(|(seed, v)| Some((seed, v?)))
        .collect();
    let mut out = stdout().lock();
    let sum = |of: fn(&GrownVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed} {:?}", v.faults)?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} seeds, {} not built, {} parts, {bad} seeds wrong, {} too thin for the cells, {} with nothing left, {} refused, {} too thin for a file, {} points checked, {:.2} of the error used",
        seeds.count,
        seeds.count - verdicts.len() as u64,
        sum(|v| v.made),
        sum(|v| v.too_thin),
        sum(|v| v.nothing),
        sum(|v| v.refused),
        sum(|v| v.no_file),
        sum(|v| v.samples),
        verdicts.iter().fold(0f64, |far, (_, v)| far.max(v.worst)),
    )?;
    Ok(bad)
}

fn free_campaign(family: Free, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| free_judge(family, seed));
    let mut out = stdout().lock();
    let sum = |of: fn(&FreeVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} surfaces, {} not built, {bad} wrong, {} solids, {} of them too thin for a file, {} refused, {} places compared, {} without a side",
        seeds.count,
        sum(|v| usize::from(v.is_unbuilt)),
        sum(|v| v.solids),
        sum(|v| v.no_file),
        sum(|v| v.refused),
        sum(|v| v.samples),
        sum(|v| v.unclear),
    )?;
    Ok(bad)
}

fn picture_campaign(family: Pictured, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| picture_judge(family, seed));
    let mut out = stdout().lock();
    let sum = |of: fn(&PictureVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} pictures, {} not built, {} refused, {bad} wrong, {} pixels compared, {} without a solid, {} of a cut, {} at an edge",
        seeds.count,
        sum(|v| usize::from(v.is_unbuilt)),
        sum(|v| usize::from(v.is_refused)),
        sum(|v| v.pixels),
        sum(|v| v.empty),
        sum(|v| v.cut),
        sum(|v| v.unclear),
    )?;
    Ok(bad)
}

fn stretch_campaign(family: Stretched, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| stretch_judge(family, seed));
    let mut out = stdout().lock();
    let sum = |of: fn(&StretchVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts, {bad} wrong, {} solids, {} refused, {} that no file holds, {} places compared",
        seeds.count,
        sum(|v| v.solids),
        sum(|v| v.refused),
        sum(|v| v.no_file),
        sum(|v| v.samples),
    )?;
    Ok(bad)
}

fn repeat_campaign(family: Repeated, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| repeat_judge(family, seed));
    let mut out = stdout().lock();
    let count = |of: fn(&RepeatVerdict) -> bool| verdicts.iter().filter(|(_, v)| of(v)).count();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts, {bad} wrong, {} not built, {} refused, {} that no file holds, {} places compared",
        seeds.count,
        count(|v| v.is_unbuilt),
        count(|v| v.is_refused),
        count(|v| v.has_no_file),
        verdicts.iter().map(|(_, v)| v.samples).sum::<usize>(),
    )?;
    Ok(bad)
}

fn frame_campaign(family: Framed, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| frame_judge(family, seed));
    let mut out = stdout().lock();
    let count = |of: fn(&FrameVerdict) -> bool| verdicts.iter().filter(|(_, v)| of(v)).count();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} frames, {bad} wrong, {} solids, {} refused, {} that no file holds, {} places compared",
        seeds.count,
        count(|v| v.is_solid),
        count(|v| v.is_refused),
        count(|v| v.has_no_file),
        verdicts.iter().map(|(_, v)| v.samples).sum::<usize>(),
    )?;
    Ok(bad)
}

fn laid_campaign(family: LaidPart, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| laid_judge(family, seed));
    let mut out = stdout().lock();
    let count = |of: fn(&LaidVerdict) -> bool| verdicts.iter().filter(|(_, v)| of(v)).count();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts, {bad} wrong, {} not made, {} better another way up, {} ways compared",
        seeds.count,
        count(|v| v.is_refused),
        count(|v| v.gain.is_some()),
        verdicts.iter().map(|(_, v)| v.ways).sum::<usize>(),
    )?;
    Ok(bad)
}

fn trimmed_campaign(family: Trimmed, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| trimmed_judge(family, seed));
    let mut out = stdout().lock();
    let sum = |of: fn(&TrimmedVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} bodies, {} not built, {bad} wrong, {} solids, {} refused, {} places compared",
        seeds.count,
        sum(|v| usize::from(v.is_unbuilt)),
        sum(|v| usize::from(v.is_solid)),
        sum(|v| usize::from(v.is_refused)),
        sum(|v| v.samples),
    )?;
    Ok(bad)
}

fn feature_campaign(family: Known, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts: Vec<(u64, KnownVerdict)> = seeds
        .each(|seed| {
            known_judge(family, seed)
                .inspect_err(|e| eprintln!("{seed} {e}"))
                .ok()
        })
        .into_iter()
        .filter_map(|(seed, v)| Some((seed, v?)))
        .collect();
    let mut out = stdout().lock();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed} {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    writeln!(
        out,
        "{name}: {} parts, {} not built, {} features, {bad} parts wrong",
        seeds.count,
        seeds.count - verdicts.len() as u64,
        verdicts.iter().map(|(_, v)| v.features).sum::<usize>(),
    )?;
    Ok(bad)
}

fn edit_campaign(family: Edited, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| edited_judge(family, seed));
    let mut out = stdout().lock();
    let (mut unbuilt, mut samples, mut one_way, mut bad) = (0, 0, 0, 0);
    // the reasons without their numbers, the most frequent first
    let mut reasons: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for (seed, verdict) in &verdicts {
        match verdict {
            EditedVerdict::Unbuilt => unbuilt += 1,
            EditedVerdict::Refused(why) => {
                let said = why.rsplit(": ").next().unwrap_or(why);
                let text = said.split(", near").next().unwrap_or(said).to_owned();
                reasons.entry(text).or_insert((0, *seed)).0 += 1;
            }
            EditedVerdict::Judged(found) => {
                samples += found.samples;
                one_way += usize::from(found.is_one_way);
                if !found.faults.is_empty() {
                    bad += 1;
                    if bad <= SHOWN {
                        writeln!(out, "  {name} {seed} wrong: {}", found.faults.join(", "))?;
                    }
                }
            }
        }
    }
    let refused: usize = reasons.values().map(|(count, _)| count).sum();
    let mut reasons: Vec<_> = reasons.into_iter().collect();
    reasons.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for (why, (count, seed)) in reasons.iter().take(SHOWN) {
        writeln!(out, "  {name} {seed} and {} more refused: {why}", count - 1)?;
    }
    writeln!(
        out,
        "{name}: {} edits, {unbuilt} not built, {refused} refused, {bad} wrong, {samples} points compared, {one_way} with no way back",
        seeds.count,
    )?;
    Ok(bad)
}

fn shell_campaign(family: Shells, calls: WallCalls, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| shell_judge(family, calls, seed));
    let mut out = stdout().lock();
    let lines = |of: fn(&WallVerdict) -> &[String]| {
        verdicts
            .iter()
            .flat_map(move |(seed, v)| of(v).iter().map(move |line| (seed, line)))
            .take(SHOWN)
    };
    for (seed, fault) in lines(|v| &v.wrong) {
        writeln!(out, "  {name} {seed} wrong: {fault}")?;
    }
    for (seed, why) in lines(|v| &v.refused) {
        writeln!(out, "  {name} {seed} refused: {why}")?;
    }
    let sum = |of: fn(&WallVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let bad = sum(|v| v.wrong.len());
    writeln!(
        out,
        "{name}: {} right, {bad} wrong, {} refused, {} from a grid, {} seeds without a shape, {} places looked at, {:.2} of the error used",
        sum(|v| v.right),
        sum(|v| v.refused.len()),
        sum(|v| v.on_grid),
        verdicts.iter().filter(|(_, v)| v.is_empty()).count(),
        sum(|v| v.spots),
        verdicts.iter().fold(0f64, |far, (_, v)| far.max(v.share)),
    )?;
    Ok(bad)
}

fn swept_campaign(family: Swept, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| swept_judge(family, seed));
    let mut out = stdout().lock();
    let (mut right, mut refused, mut bad) = (0, 0, 0);
    for (seed, verdict) in &verdicts {
        let (count, how, why) = match verdict {
            SweptVerdict::Right => {
                right += 1;
                continue;
            }
            SweptVerdict::Refused(why) => (&mut refused, "refused", why),
            SweptVerdict::Wrong(why) => (&mut bad, "wrong", why),
        };
        *count += 1;
        if *count <= SHOWN {
            writeln!(out, "  {name} {seed} {how}: {why}")?;
        }
    }
    writeln!(out, "{name}: {right} right, {bad} wrong, {refused} refused")?;
    Ok(bad)
}

fn shown_campaign(family: Machined, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let mut out = stdout().lock();
    let mut bad = 0;
    let kinds = [
        ("binary", Digits::Binary),
        ("4 decimals", Digits::Decimal(4)),
        ("3 decimals", Digits::Decimal(3)),
    ];
    for (file, digits) in kinds {
        let verdicts: Vec<(u64, ShownVerdict)> = seeds
            .each(|seed| shown_judge(family, seed, digits).ok())
            .into_iter()
            .filter_map(|(seed, v)| Some((seed, v?)))
            .collect();
        let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
        for (seed, v) in faulty().take(SHOWN) {
            writeln!(out, "  {name} {seed} {file} {}", v.faults.join(", "))?;
        }
        for (seed, v) in verdicts
            .iter()
            .filter(|(_, v)| !v.missed.is_empty())
            .take(SHOWN)
        {
            writeln!(out, "  {name} {seed} {file} missed {}", v.missed.join(", "))?;
        }
        let sum =
            |of: fn(&ShownVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
        writeln!(
            out,
            "{name}, {file}: {} parts, {} are no solids, {} round faces, {} missed, {} alike, {} parts wrong",
            seeds.count,
            seeds.count - verdicts.len() as u64,
            sum(|v| v.faces),
            sum(|v| v.missed.len()),
            sum(|v| v.alike),
            faulty().count(),
        )?;
        bad += faulty().count();
    }
    Ok(bad)
}

fn exact_campaign(family: Machined, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts: Vec<(u64, ExactVerdict)> = seeds
        .each(|seed| exact_judge(family, seed).ok())
        .into_iter()
        .filter_map(|(seed, v)| Some((seed, v?)))
        .collect();
    let mut out = stdout().lock();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed} {}", v.faults.join(", "))?;
    }
    let plain = || verdicts.iter().filter(|(_, v)| v.facets > 0);
    for (seed, v) in plain().take(SHOWN) {
        let all = v.facets + v.exact;
        writeln!(
            out,
            "  {name} {seed} {} of {all} round faces are facets",
            v.facets
        )?;
    }
    let sum = |of: fn(&ExactVerdict) -> usize| verdicts.iter().map(|(_, v)| of(v)).sum::<usize>();
    let most =
        |of: fn(&ExactVerdict) -> f64| verdicts.iter().map(|(_, v)| of(v)).fold(0.0, f64::max);
    writeln!(
        out,
        "{name}: {} parts, {} not built, {} too thin for a file, {} not read again, {} exact round faces, {} as facets in {} parts, {} faces over drawn curves, {:.1e} mm off their surface at most, {:.4} mm between the solids at most, {} parts wrong",
        seeds.count,
        seeds.count - verdicts.len() as u64,
        sum(|v| usize::from(v.too_thin)),
        sum(|v| usize::from(v.unread)),
        sum(|v| v.exact),
        sum(|v| v.facets),
        plain().count(),
        sum(|v| v.drawn),
        most(|v| v.off),
        most(|v| v.away),
        faulty().count(),
    )?;
    Ok(faulty().count())
}

fn broken_campaign(damage: Damage, seeds: Seeds) -> Result<usize> {
    let name = damage.name();
    let mut out = stdout().lock();
    let (mut right, mut doubted, mut untold, mut bad, mut built) = (0, 0, 0, 0, 0);
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    for (seed, v) in seeds.each(|seed| broken_judge(damage, seed).ok()) {
        built += usize::from(v.is_some());
        match v {
            None => {}
            Some(BrokenVerdict::Right) => right += 1,
            Some(BrokenVerdict::Doubted) => doubted += 1,
            Some(BrokenVerdict::Untold) => untold += 1,
            Some(BrokenVerdict::Refused(kind)) => {
                let word = format!("{kind:?}");
                let word = word.split([' ', '(']).next().unwrap_or_default();
                *refused.entry(word.into()).or_default() += 1;
            }
            Some(BrokenVerdict::Wrong(fault)) => {
                bad += 1;
                if bad <= SHOWN {
                    writeln!(out, "  {name} {seed} {fault}")?;
                }
            }
        }
    }
    let reasons = refused.iter().map(|(word, n)| format!(" {word} {n}"));
    writeln!(
        out,
        "{name}: {built} parts, {right} right, {doubted} within their doubt, {untold} that nothing tells, {bad} wrong, {} refused{}",
        refused.values().sum::<usize>(),
        reasons.collect::<String>(),
    )?;
    Ok(bad)
}

fn thinned_campaign(kind: Thinned, seeds: Seeds) -> Result<usize> {
    let name = kind.name();
    let mut out = stdout().lock();
    let (mut solids, mut before, mut gone, mut refused, mut bad) = (0, 0, 0, 0, 0);
    let judged = seeds.each(|seed| {
        let parts = kind.solids(seed, THINNED_CELLS);
        let judged = parts.iter().map(|p| {
            let heading = format!("{} within {}", p.label, p.within);
            (heading, p.solid.triangle_count(), thinned_judge(p))
        });
        judged.collect::<Vec<_>>()
    });
    for (seed, parts) in &judged {
        for (heading, triangles, verdict) in parts {
            solids += 1;
            before += triangles;
            let fault = match verdict {
                ThinnedVerdict::Right { gone: n } => {
                    gone += n;
                    continue;
                }
                ThinnedVerdict::Refused(kind) => {
                    refused += 1;
                    format!("refused: {kind}")
                }
                ThinnedVerdict::Wrong(fault) => {
                    bad += 1;
                    fault.clone()
                }
            };
            if bad + refused <= SHOWN {
                writeln!(out, "  {name} {seed} {heading}: {fault}")?;
            }
        }
    }
    writeln!(
        out,
        "{name}: {solids} solids, {gone} of {before} triangles gone, {bad} wrong, {refused} refused",
    )?;
    Ok(bad)
}

fn file_campaign(format: Written, seeds: Seeds) -> Result<usize> {
    let name = format.name();
    let verdicts = seeds.each(|seed| file_judge(format, seed));
    let count = |is: fn(&FileVerdict) -> bool| verdicts.iter().filter(|(_, v)| is(v)).count();
    let mut out = stdout().lock();
    let faults = verdicts
        .iter()
        .filter_map(|(seed, v)| Some((seed, v.fault.as_ref()?)));
    for (seed, fault) in faults.take(SHOWN) {
        writeln!(out, "  {name} {seed} {fault}")?;
    }
    let bad = count(|v| v.fault.is_some());
    writeln!(
        out,
        "{name}: {} files, {bad} wrong, {} refused",
        seeds.count,
        count(|v| v.is_refused),
    )?;
    Ok(bad)
}

fn mechanism_campaign(family: Mechanism, seeds: Seeds) -> Result<usize> {
    let name = family.name();
    let verdicts = seeds.each(|seed| family.judge(seed));
    let mut out = stdout().lock();
    let faulty = || verdicts.iter().filter(|(_, v)| !v.faults.is_empty());
    for (seed, v) in faulty().take(SHOWN) {
        writeln!(out, "  {name} {seed}: {}", v.faults.join(", "))?;
    }
    let bad = faulty().count();
    let is_refused = |v: &MechanismVerdict| v.refused.is_some();
    writeln!(
        out,
        "{name}: {} cases, {bad} wrong, {} refused, {} things compared",
        seeds.count,
        verdicts.iter().filter(|(_, v)| is_refused(v)).count(),
        verdicts.iter().map(|(_, v)| v.compared).sum::<usize>(),
    )?;
    Ok(bad)
}

fn save(formats: &[Written], seeds: Seeds, folder: &Path) -> Result<()> {
    create_dir_all(folder)?;
    for &format in formats {
        for (seed, bytes) in seeds.each(|seed| format.sample(seed).bytes) {
            write(folder.join(format!("{}-{seed}", format.name())), bytes)?;
        }
    }
    Ok(())
}

fn save_exact_files(families: &[Machined], seeds: Seeds, folder: &Path) -> Result<()> {
    create_dir_all(folder)?;
    let mut facts = String::new();
    for &family in families {
        for (_, line) in seeds.each(|seed| save_exact(family, seed, folder)) {
            if let Some(line) = line? {
                facts.push_str(&line);
                facts.push('\n');
            }
        }
    }
    Ok(write(folder.join("facts.txt"), facts)?)
}

fn digests<F: Copy + Sync>(
    families: &[F],
    name_of: impl Fn(F) -> &'static str,
    seeds: Seeds,
    digest: impl Fn(F, u64) -> String + Sync,
) -> Result<usize> {
    let mut out = stdout().lock();
    for &f in families {
        for (seed, line) in seeds.each(|seed| digest(f, seed)) {
            writeln!(out, "{} {seed} {line}", name_of(f))?;
        }
    }
    Ok(0)
}

fn cut_campaign(part: &LargePart, count: u32) -> Result<usize> {
    let whole = part.make()?;
    let v = cut_judge(&whole, count)?;
    let mut out = stdout().lock();
    for f in &v.faults {
        writeln!(out, "  {f}")?;
    }
    writeln!(
        out,
        "{} of {} triangles: {} cuts, {} refused, {} different",
        part.name(),
        whole.triangle_count(),
        v.steps,
        v.refused,
        v.faults.len(),
    )?;
    Ok(v.faults.len())
}

fn time_campaign(part: &LargePart, count: u32, runs: u32) -> Result<()> {
    let whole = part.make()?;
    let mut out = stdout().lock();
    for _ in 0..runs {
        let CutTimes { steps, at_once } = time_cuts(&whole, count)?;
        writeln!(
            out,
            "{} triangles, {count} cuts: {} us in steps, {} us at once, {} {}",
            whole.triangle_count(),
            steps.0.as_micros(),
            at_once.0.as_micros(),
            digest_of(&steps.1),
            digest_of(&at_once.1),
        )?;
    }
    Ok(())
}

/// Tells for every task how long it takes, and how long it goes on at most after a question to stop
fn stop_campaign(name: &str, tries: u32) -> Result<()> {
    let is_wanted = |t: &&LongTask| name == "all" || t.name.contains(name);
    for task in tasks().filter(is_wanted) {
        let stops = stop_early(task, tries)?;
        println!(
            "{}: {} ms, stopped {} times of {tries}, at most {:.1} ms late, after {:.0} % of the work",
            task.name,
            stops.whole.as_millis(),
            stops.met,
            stops.latest.as_secs_f64() * 1e3,
            stops.asked * 100.0,
        );
    }
    Ok(())
}

fn main() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bad = match parse(&args) {
        None => {
            eprintln!("{USAGE}");
            return Ok(ExitCode::from(2));
        }
        Some(Command::Cuts { part, count }) => cut_campaign(&part, count)?,
        Some(Command::Time { part, count, runs }) => {
            time_campaign(&part, count, runs)?;
            0
        }
        Some(Command::SaveExact {
            families,
            seeds,
            folder,
        }) => {
            save_exact_files(&families, seeds, &folder)?;
            0
        }
        Some(Command::Stops { name, tries }) => {
            stop_campaign(&name, tries)?;
            0
        }
        Some(Command::Save {
            formats,
            seeds,
            folder,
        }) => {
            save(&formats, seeds, &folder)?;
            0
        }
        Some(Command::Families(task, seeds)) => run(task, seeds)?,
    };
    Ok(ExitCode::from(u8::from(bad > 0)))
}

/// Runs families of cases. Returns the number of faulty seeds
fn run(task: Task, seeds: Seeds) -> Result<usize> {
    if seeds.first.checked_add(seeds.count).is_none() {
        bail!("the last seed is beyond 64 bits");
    }
    let total = |counts: Vec<usize>| counts.iter().sum::<usize>();
    Ok(match task {
        Task::Pairs(f) => total(
            f.into_iter()
                .map(|f| pair_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Hostile(f) => total(
            f.into_iter()
                .map(|f| hostile_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Chains(f) => total(
            f.into_iter()
                .map(|f| chain_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Arrays(f) => total(
            f.into_iter()
                .map(|f| array_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Drawings(f) => total(
            f.into_iter()
                .map(|f| drawing_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Edges(f) => total(
            f.into_iter()
                .map(|f| edge_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Skins(f) => total(
            f.into_iter()
                .map(|f| skin_campaign(f.name(), |seed| f.judge(seed), seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Textures(f) => total(
            f.into_iter()
                .map(|f| skin_campaign(f.name(), |seed| f.judge(seed), seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Fields(f) => total(
            f.into_iter()
                .map(|f| field_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Swept(f) => total(
            f.into_iter()
                .map(|f| swept_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Pictures(f) => total(
            f.into_iter()
                .map(|f| picture_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Free(f) => total(
            f.into_iter()
                .map(|f| free_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Trimmed(f) => total(
            f.into_iter()
                .map(|f| trimmed_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Stretched(f) => total(
            f.into_iter()
                .map(|f| stretch_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Repeated(f) => total(
            f.into_iter()
                .map(|f| repeat_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Frames(f) => total(
            f.into_iter()
                .map(|f| frame_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Laid(f) => total(
            f.into_iter()
                .map(|f| laid_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Features(f) => total(
            f.into_iter()
                .map(|f| feature_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Edited(f) => total(
            f.into_iter()
                .map(|f| edit_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Shells(f, calls) => total(
            f.into_iter()
                .map(|f| shell_campaign(f, calls, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Shown(f) => total(
            f.into_iter()
                .map(|f| shown_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Exact(f) => total(
            f.into_iter()
                .map(|f| exact_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Broken(f) => total(
            f.into_iter()
                .map(|f| broken_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Thinned(f) => total(
            f.into_iter()
                .map(|f| thinned_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Files(f) => total(
            f.into_iter()
                .map(|f| file_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::Mechanisms(f) => total(
            f.into_iter()
                .map(|f| mechanism_campaign(f, seeds))
                .collect::<Result<_>>()?,
        ),
        Task::DigestMechanisms(f) => digests(&f, Mechanism::name, seeds, Mechanism::digest)?,
        Task::DigestFiles(f) => digests(&f, Written::name, seeds, digest_file)?,
        Task::DigestPairs(f) => digests(&f, Family::name, seeds, digest_pair)?,
        Task::DigestChains(f) => digests(&f, Family::name, seeds, digest_chain)?,
        Task::DigestParts(f) => digests(&f, Family::name, seeds, digest_parts)?,
        Task::DigestSizes(f) => digests(&f, Family::name, seeds, digest_sizes)?,
        Task::DigestFeatures(f) => digests(&f, Family::name, seeds, digest_features)?,
        Task::DigestMachined(f) => digests(&f, Machined::name, seeds, digest_machined)?,
        Task::DigestEdited(f) => digests(&f, Edited::name, seeds, digest_edited)?,
        Task::DigestStored(f) => digests(&f, Family::name, seeds, digest_stored)?,
        Task::DigestFound(f) => digests(&f, Machined::name, seeds, digest_found)?,
        Task::DigestBroken(f) => digests(&f, Damage::name, seeds, digest_broken)?,
        Task::DigestThinned(f) => digests(&f, Thinned::name, seeds, digest_thinned)?,
        Task::DigestArrays(f) => digests(&f, Array::name, seeds, digest_array)?,
        Task::DigestDrawings(f) => digests(&f, Flat::name, seeds, digest_flat)?,
        Task::DigestEdges(f) => digests(&f, Edges::name, seeds, digest_edges)?,
        Task::DigestPrinting(f) => digests(&f, Family::name, seeds, digest_printing)?,
        Task::DigestWalls(f) => digests(&f, Family::name, seeds, digest_walls)?,
        Task::DigestSteps(f) => digests(&f, Family::name, seeds, digest_steps)?,
        Task::DigestSkins(f) => digests(&f, Host::name, seeds, digest_skin)?,
        Task::DigestGrips(f) => digests(&f, Host::name, seeds, digest_grip)?,
        Task::DigestWires(f) => digests(&f, Host::name, seeds, digest_wire)?,
        Task::DigestTextures(f) => digests(&f, TextureRun::name, seeds, digest_texture)?,
        Task::DigestInlays => digests(&[()], |()| "inlay", seeds, |(), seed| digest_inlay(seed))?,
        Task::DigestNozzles(f) => digests(&f, Flat::name, seeds, digest_nozzle)?,
        Task::DigestFields(f) => digests(&f, Grown::name, seeds, digest_grown)?,
        Task::DigestShells(f) => digests(&f, Shells::name, seeds, digest_shells)?,
        Task::DigestSwept(f) => digests(&f, Swept::name, seeds, digest_swept)?,
        Task::DigestMade(f) => digests(&f, Made::name, seeds, digest_made)?,
        Task::DigestAnyShells(f) => digests(&f, Shells::name, seeds, digest_any_shells)?,
        Task::DigestMixed => digests(&[()], |()| "mixed", seeds, |(), seed| digest_mixed(seed))?,
        Task::DigestFree(f) => digests(&f, Free::name, seeds, digest_free)?,
        Task::DigestPictures(f) => digests(&f, Pictured::name, seeds, digest_picture)?,
        Task::DigestTrimmed(f) => digests(&f, Trimmed::name, seeds, digest_trimmed)?,
        Task::DigestStretched(f) => digests(&f, Stretched::name, seeds, digest_stretched)?,
        Task::DigestRepeated(f) => digests(&f, Repeated::name, seeds, digest_repeated)?,
        Task::DigestFrames(f) => digests(&f, Framed::name, seeds, digest_frame)?,
        Task::DigestLaid(f) => digests(&f, LaidPart::name, seeds, digest_laid)?,
    })
}
