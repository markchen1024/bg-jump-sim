//! Writes what a map's collision needs out of today's client's storage, into a folder the
//! simulator reads in place of the 1.12.1 buildings and props (`BGJS_TODAY`).
//!
//! The game's folder is only read, and only while the game is not running; nothing in it is
//! run. What is written is the game's own files, so the folder may not be in a repository nor
//! on a drive that is synced elsewhere. No network is used: the storage is read with a list of
//! names of one's own, or with none.

mod export;

use std::collections::BTreeSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context};
use casc_lib::extract::{CascStorage, OpenConfig};
use casc_lib::root::flags::LocaleFlags;

const USAGE: &str = "\
bgjs-today --game <folder> --out <folder> --map <name> (--names <file> | --wdt <file id>)

  --game <folder>   the game's folder, the one that holds .build.info; it is only read
  --out <folder>    where the maps' folders are kept (BGJS_TODAY); this map's is <out>/<name>
  --map <name>      the map's folder name under world/maps, such as pvpzone03
  --names <file>    a list of names, `file id;path` a line (the community listfile): it finds
                    the map's table of tiles, and gives the files their names
  --wdt <file id>   the file id of the map's table of tiles, when no list of names finds it
  --product <code>  which product of .build.info, when the folder holds several";

/// What was asked for.
#[derive(Debug, Default, PartialEq)]
struct Asked {
    game: PathBuf,
    out: PathBuf,
    /// The map's folder name under `world/maps`, in lower case.
    map: String,
    names: Option<PathBuf>,
    wdt: Option<u32>,
    product: Option<String>,
}

impl Asked {
    /// The map's own folder: under the one given, by the map's name.
    fn folder(&self) -> PathBuf {
        self.out.join(&self.map)
    }
}

fn asked(args: &[String]) -> anyhow::Result<Asked> {
    let mut asked = Asked::default();
    let mut args = args.iter();
    while let Some(key) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| anyhow!("{key} is given nothing"))?;
        match key.as_str() {
            "--game" => asked.game = value.into(),
            "--out" => asked.out = value.into(),
            "--map" => asked.map = value.to_ascii_lowercase(),
            "--names" => asked.names = Some(value.into()),
            "--wdt" => {
                asked.wdt = Some(value.parse().with_context(|| format!("--wdt {value}"))?);
            }
            "--product" => asked.product = Some(value.clone()),
            _ => bail!("{key} is not something this tool takes"),
        }
    }
    if asked.game.as_os_str().is_empty() || asked.out.as_os_str().is_empty() {
        bail!("--game and --out are both needed");
    }
    let one_name = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    if !one_name(&asked.map) {
        bail!("--map <name> is needed: the map's folder name under world/maps, such as pvpzone03");
    }
    if asked.wdt.is_none() && asked.names.is_none() {
        bail!("the map's table of tiles is found by --names <file>, or given by --wdt <file id>");
    }
    Ok(asked)
}

/// Why a folder may not be written to, when it may not: it is in the game's folder, in a
/// repository, or on a drive that is synced elsewhere.
fn refused(out: &Path, game: &Path) -> Option<String> {
    // A folder that is not there yet is judged by the nearest one above it that is.
    let whole = |path: &Path| {
        let mut rest = Vec::new();
        let mut at = path.to_path_buf();
        loop {
            if let Ok(real) = at.canonicalize() {
                return rest.iter().rev().fold(real, |p, part| p.join(part));
            }
            match (at.parent(), at.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_os_string());
                    at = parent.to_path_buf();
                }
                _ => return path.to_path_buf(),
            }
        }
    };
    let (out, game) = (whole(out), whole(game));
    if out.starts_with(&game) {
        return Some("it is inside the game's folder, which is only read".to_string());
    }
    for above in out.ancestors() {
        if above.join(".git").exists() {
            return Some(format!("{} is a repository", above.display()));
        }
        let name = above
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase());
        let synced = ["onedrive", "dropbox", "google drive", "icloud"];
        if let Some(name) = name.filter(|n| synced.iter().any(|s| n.starts_with(s))) {
            return Some(format!("{name} is synced elsewhere"));
        }
    }
    None
}

/// The lines of the system's list of running programs that are the game.
fn games(task_list: &str) -> Vec<String> {
    task_list
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"')?.split('"').next())
        .filter(|image| image.to_ascii_lowercase().starts_with("wow"))
        .map(str::to_string)
        .collect()
}

/// The game's programs that are running. The folder of a running game is left alone.
fn running() -> anyhow::Result<Vec<String>> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let listed = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH", "/FI", "IMAGENAME eq Wow*"])
        .output()
        .context("asking the system which programs are running")?;
    Ok(games(&String::from_utf8_lossy(&listed.stdout)))
}

fn run(args: &[String]) -> anyhow::Result<()> {
    let asked = asked(args)?;
    let folder = asked.folder();
    if let Some(why) = refused(&folder, &asked.game) {
        bail!("{} is not written to: {why}", folder.display());
    }
    let games = running()?;
    if !games.is_empty() {
        bail!("the game is running ({}): close it first", games.join(", "));
    }
    let list = |path: &PathBuf| {
        File::open(path)
            .map(BufReader::new)
            .with_context(|| format!("opening {}", path.display()))
    };
    let wdt = match (asked.wdt, &asked.names) {
        (Some(id), _) => id,
        (None, Some(names)) => {
            let table = format!("world/maps/{0}/{0}.wdt", asked.map);
            export::id_of(list(names)?, &table)?
                .ok_or_else(|| anyhow!("{} has no {table}", names.display()))?
        }
        (None, None) => unreachable!("asked() lets nothing else through"),
    };

    // The storage is opened with an empty list of names: given none, the crate that reads it
    // would fetch one from the network.
    let none = std::env::temp_dir().join("bgjs-today-no-names.csv");
    std::fs::write(&none, "").with_context(|| format!("writing {}", none.display()))?;
    let storage = CascStorage::open(&OpenConfig {
        install_dir: asked.game.clone(),
        product: asked.product.clone(),
        keyfile: None,
        listfile: Some(none),
        output_dir: None,
    })
    .map_err(|e| anyhow!("opening the storage of {}: {e}", asked.game.display()))?;
    let info = storage.info();
    let note = format!("{} {}", info.product, info.version);
    println!("reading {note} from {}", asked.game.display());

    let read = |id: u32| {
        storage
            .read_by_fdid(id, LocaleFlags::ALL)
            .or_else(|_| storage.read_by_fdid(id, LocaleFlags::EN_US))
            .map_err(|e| anyhow!("{e}"))
    };
    let names = |ids: &BTreeSet<u32>| match &asked.names {
        Some(names) => export::names_of(list(names)?, ids),
        None => Ok(Default::default()),
    };
    let wrote = export::export(&read, wdt, &names, &folder, &note)?;
    println!(
        "wrote {}: {} tiles, {} buildings in {} group files, {} models ({} files by name)",
        folder.display(),
        wrote.tiles,
        wrote.buildings,
        wrote.groups,
        wrote.models,
        wrote.named
    );
    for unread in &wrote.unread {
        println!("  not read: {unread}");
    }
    println!("to play on it: BGJS_TODAY={}", asked.out.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return;
    }
    if let Err(why) = run(&args) {
        eprintln!("bgjs-today: {why:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn a_map_is_asked_for_by_name_with_a_list_of_names_or_by_file_id() {
        let by_name = asked(&args("--game G --out O --map PVPZone03 --names N")).unwrap();
        assert_eq!(by_name.map, "pvpzone03");
        assert_eq!((by_name.wdt, &by_name.names), (None, &Some("N".into())));
        let by_id = asked(&args("--out O --game G --map m --wdt 77 --product wowf")).unwrap();
        assert_eq!(
            (by_id.wdt, by_id.product.as_deref()),
            (Some(77), Some("wowf"))
        );
        // With both, the file id is the table and the list only gives names.
        let both = asked(&args("--game G --out O --map m --names N --wdt 7")).unwrap();
        assert_eq!((both.wdt, both.names), (Some(7), Some("N".into())));
        // The map's folder is under the one given, by the map's name.
        assert_eq!(by_name.folder(), PathBuf::from("O").join("pvpzone03"));
        for wrong in [
            "--game G --out O",
            "--game G --out O --map m",
            "--game G --out O --wdt 7",
            "--game G --map m --wdt 7",
            "--out O --map m --wdt 7",
            "--game G --out O --map m --wdt seven",
            "--game G --out O --map m --wdt 7 --fast yes",
            "--game G --out O --map m --wdt",
            // A name that is not one folder's.
            "--game G --out O --map a/b --wdt 7",
            "--game G --out O --map .. --wdt 7",
        ] {
            assert!(asked(&args(wrong)).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_games_folder_a_repository_and_a_synced_drive_are_not_written_to() {
        let root = std::env::temp_dir().join(format!("bgjs-today-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [
            "game/Data",
            "repo/.git",
            "repo/deep",
            "OneDrive - Someone/x",
            "free",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let game = root.join("game");
        let why = |out: &str| refused(&root.join(out), &game);
        assert!(why("free").is_none(), "{:?}", why("free"));
        // A folder that is not there yet is judged by where it would be.
        assert!(why("free/new/deeper").is_none());
        assert!(why("game/out").unwrap().contains("only read"));
        assert!(why("game").is_some());
        assert!(why("repo/deep/out").unwrap().contains("repository"));
        assert!(why("OneDrive - Someone/x/out").unwrap().contains("synced"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_game_is_found_among_the_running_programs() {
        let listed = "\"Wow.exe\",\"1234\",\"Console\",\"1\",\"2,000,000 K\"\r\n\
                      \"WowClassic.exe\",\"99\",\"Console\",\"1\",\"1 K\"\r\n";
        assert_eq!(games(listed), vec!["Wow.exe", "WowClassic.exe"]);
        assert!(
            games("INFO: No tasks are running which match the specified criteria.\r\n").is_empty()
        );
        assert!(games("\"explorer.exe\",\"1\",\"Console\",\"1\",\"1 K\"\r\n").is_empty());
    }
}
