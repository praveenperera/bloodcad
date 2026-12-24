//! `filaments-update`: makes and checks the two datasets about filaments

use std::fs;
use std::path::{Path, PathBuf};

use bloodcad_filaments::{Catalog, Filament, Layers, Pin, Totals, UsersFile, layers};
use bloodcad_filaments_update::{Changes, Made, compared, comparisons, make, seal};
use clap::{Parser, Subcommand};
use color_eyre::Result;
use color_eyre::eyre::{WrapErr, bail, ensure};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// The folder of the engineering supplement in this repository
const SUPPLEMENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../filaments/data/supplement");

/// The folder of the snapshot in this repository
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../filaments/data/ofd");

/// Makes and checks the two datasets about filaments. It never uses the network: get the archive first
#[derive(Parser)]
#[command(version)]
struct Args {
    #[command(subcommand)]
    command: Command,
    /// The folder with catalog.ndjson, pin.json and LICENSE
    #[arg(long, global = true, default_value = DATA)]
    data: PathBuf,
}

#[derive(Subcommand)]
enum Command {
    /// Makes the snapshot again from the pinned archive, and fails if a byte differs
    Check {
        /// The packed archive
        archive: PathBuf,
    },
    /// Says what the snapshot of another archive would change, and writes nothing
    Changes {
        /// The packed archive
        archive: PathBuf,
    },
    /// Takes the snapshot of another archive, and says what it changed
    Take {
        /// The packed archive
        archive: PathBuf,
        /// Also when values of products change or go. Read them with `changes` first
        #[arg(long)]
        accept_changed_values: bool,
    },
    /// Says what is known about a product, what is missing, and where sources disagree. Without a product it counts
    /// all of them
    Coverage {
        /// The exact id, such as `polylite/PLA/pla_pro`
        product: Option<String>,
        /// The id of a color or variant
        variant: Option<String>,
        /// The edition of the data sheet that belongs to the spool, such as `Version 5.2`, where editions give other
        /// averages
        #[arg(long, requires = "product")]
        edition: Option<String>,
        /// A file with own measurements
        #[arg(long)]
        own: Vec<PathBuf>,
    },
    /// Lists the values of the catalog that nobody has compared with their documents, by address. They are evidence for
    /// nothing until somebody has
    Unread {
        /// The folder with confirmed.json
        #[arg(long, default_value = SUPPLEMENT)]
        supplement: PathBuf,
    },
    /// Notes that you compared every value from these addresses with the documents there. Seal the supplement afterwards
    Compared {
        /// The addresses, as `unread` lists them
        #[arg(required = true)]
        addresses: Vec<String>,
        /// The day, such as `2026-12-24`
        #[arg(long)]
        on: String,
        /// A value that you saw there, though the text does not give the words of the catalog, in the words of `unread`
        #[arg(long)]
        by_eye: Vec<String>,
        /// A value that is not there, in the words of `unread`, then `=` and why
        #[arg(long, value_parser = not_found)]
        not_found: Vec<(String, String)>,
        /// The folder with confirmed.json
        #[arg(long, default_value = SUPPLEMENT)]
        supplement: PathBuf,
    },
    /// Lists every plastic that somebody pulled both along its layers and across them, the closest ones first
    Layers,
    /// Puts the files of the engineering supplement under a new version, and says what changed
    Seal {
        /// Such as `1.1.0`. The change list has to have it
        version: String,
        /// Also when records change or go. Read them first
        #[arg(long)]
        accept_changed_values: bool,
        /// The folder with sources, files.in, index.json and CHANGES.md
        #[arg(long, default_value = SUPPLEMENT)]
        supplement: PathBuf,
    },
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let Args { command, data } = Args::parse();
    match command {
        Command::Check { archive } => check(&data, &archive),
        Command::Changes { archive } => {
            print!("{}", Changes::between(&old(&data)?, &new(&archive)?.1));
            Ok(())
        }
        Command::Take {
            archive,
            accept_changed_values,
        } => take(&data, &archive, accept_changed_values),
        Command::Coverage {
            product,
            variant,
            edition,
            own,
        } => coverage(
            product.as_deref(),
            variant.as_deref(),
            edition.as_deref(),
            &own,
        ),
        Command::Layers => {
            let mut all = layers()?;
            let part = |l: &Layers| l.across.1 / l.along.1;
            all.sort_by(|a, b| part(b).total_cmp(&part(a)));
            all.iter().for_each(|layers| println!("{layers}"));
            Ok(())
        }
        Command::Unread { supplement } => unread(&supplement),
        Command::Compared {
            addresses,
            on,
            by_eye,
            not_found,
            supplement,
        } => {
            let by_eye = by_eye.into_iter().collect();
            let not_found = not_found.into_iter().collect();
            let count = compared(&supplement, &addresses, &on, &by_eye, &not_found)?;
            println!(
                "{count} values compared on {on}, {} not found",
                not_found.len()
            );
            Ok(())
        }
        Command::Seal {
            version,
            accept_changed_values,
            supplement,
        } => {
            print!("{}", seal(&supplement, &version, accept_changed_values)?);
            println!("sealed as {version}");
            Ok(())
        }
    }
}

fn not_found(text: &str) -> Result<(String, String), String> {
    let (value, why) = text.split_once('=').ok_or("it needs = and why")?;
    Ok((value.trim().into(), why.trim().into()))
}

fn unread(supplement: &Path) -> Result<()> {
    let open = comparisons(supplement)?.open(Catalog::bundled()?);
    println!("{} documents to open", open.len());
    for (address, values) in &open {
        println!("{address}");
        for value in values {
            println!("  {value}");
        }
    }
    Ok(())
}

fn coverage(
    product: Option<&str>,
    variant: Option<&str>,
    edition: Option<&str>,
    own: &[PathBuf],
) -> Result<()> {
    let Some(product) = product else {
        ensure!(own.is_empty(), "own measurements need a product");
        print!("{}", Totals::count()?);
        return Ok(());
    };
    let mut files = Vec::with_capacity(own.len());
    for path in own {
        let text = fs::read_to_string(path).wrap_err_with(|| path.display().to_string())?;
        files.push(UsersFile::read(&path.display().to_string(), &text)?);
    }
    let filament = match edition {
        Some(edition) => Filament::choose_edition(product, variant, edition, &files)?,
        None => Filament::choose(product, variant, &files)?,
    };
    print!("{}", filament.report());
    Ok(())
}

fn check(data: &Path, archive: &Path) -> Result<()> {
    let made = make(&fs::read(archive)?)?;
    let pin: Pin = serde_json::from_str(&read(data, "pin.json")?)?;
    ensure!(
        made.pin == pin,
        "the archive is not the pinned one: {:?}, and the pin says {pin:?}",
        made.pin
    );
    for (name, bytes) in [
        ("catalog.ndjson", &made.snapshot),
        ("LICENSE", &made.licence),
    ] {
        ensure!(
            read(data, name)? == *bytes,
            "{name} differs from what the archive gives"
        );
    }
    println!("same bytes, sha256 {}", pin.snapshot_sha256);
    Ok(())
}

fn take(data: &Path, archive: &Path, accept_changed_values: bool) -> Result<()> {
    let (made, new) = new(archive)?;
    if data.join("catalog.ndjson").exists() {
        let changes = Changes::between(&old(data)?, &new);
        print!("{changes}");
        if !changes.changed_values.is_empty() && !accept_changed_values {
            bail!(
                "nothing was written: {} values of products would change. Read them above, then add --accept-changed-values",
                changes.changed_values.len()
            );
        }
    }
    fs::create_dir_all(data)?;
    let pin = serde_json::to_string_pretty(&made.pin)? + "\n";
    fs::write(data.join("catalog.ndjson"), &made.snapshot)?;
    fs::write(data.join("LICENSE"), &made.licence)?;
    fs::write(data.join("pin.json"), pin)?;
    println!("written, sha256 {}", made.pin.snapshot_sha256);
    Ok(())
}

fn new(archive: &Path) -> Result<(Made, Catalog)> {
    let bytes = fs::read(archive).wrap_err_with(|| archive.display().to_string())?;
    let made = make(&bytes)?;
    let catalog = Catalog::read(&made.snapshot)?;
    Ok((made, catalog))
}

fn old(data: &Path) -> Result<Catalog> {
    Ok(Catalog::read(&read(data, "catalog.ndjson")?)?)
}

fn read(data: &Path, name: &str) -> Result<String> {
    let path = data.join(name);
    fs::read_to_string(&path).wrap_err_with(|| path.display().to_string())
}
