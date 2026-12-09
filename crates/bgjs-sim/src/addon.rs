//! The addon the full client carries: a few slash commands for a GM character on a server of
//! one's own (`addon/BgJumpSim`). benilla loads addons from the `AddOns` folder of its state
//! folder, so the launcher writes this one there before the client looks.

use std::io;
use std::path::Path;

/// The addon's folder name, which is also its `.toc`'s.
pub const NAME: &str = "BgJumpSim";

/// The addon's files, by name.
pub const FILES: [(&str, &str); 2] = [
    (
        "BgJumpSim.toc",
        include_str!("../addon/BgJumpSim/BgJumpSim.toc"),
    ),
    (
        "BgJumpSim.lua",
        include_str!("../addon/BgJumpSim/BgJumpSim.lua"),
    ),
];

/// Writes the addon into `addons`, the client's `AddOns` folder, replacing an older copy of it
/// and touching nothing else there.
pub fn install(addons: &Path) -> io::Result<()> {
    let dir = addons.join(NAME);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in FILES {
        let path = dir.join(name);
        // A copy that already says the same is left as it is.
        if std::fs::read_to_string(&path).is_ok_and(|have| have == text) {
            continue;
        }
        std::fs::write(path, text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bgjs-addon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_addon_is_written_where_the_client_looks() {
        let addons = scratch("fresh").join("AddOns");
        install(&addons).unwrap();
        for (name, text) in FILES {
            let written = std::fs::read_to_string(addons.join(NAME).join(name)).unwrap();
            assert_eq!(written, text, "{name}");
        }
        std::fs::remove_dir_all(addons.parent().unwrap()).unwrap();
    }

    #[test]
    fn an_older_copy_is_replaced_and_other_addons_are_left_alone() {
        let addons = scratch("stale").join("AddOns");
        std::fs::create_dir_all(addons.join(NAME)).unwrap();
        std::fs::write(addons.join(NAME).join("BgJumpSim.lua"), "-- an older copy").unwrap();
        std::fs::create_dir_all(addons.join("Another")).unwrap();
        std::fs::write(addons.join("Another").join("Another.lua"), "-- theirs").unwrap();

        install(&addons).unwrap();
        let lua = std::fs::read_to_string(addons.join(NAME).join("BgJumpSim.lua")).unwrap();
        assert_eq!(lua, FILES[1].1);
        let theirs = std::fs::read_to_string(addons.join("Another").join("Another.lua")).unwrap();
        assert_eq!(theirs, "-- theirs");
        std::fs::remove_dir_all(addons.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_toc_names_the_one_script_and_the_1_12_interface() {
        let toc = FILES[0].1;
        assert!(toc.lines().any(|l| l.trim() == "## Interface: 11200"));
        let scripts: Vec<&str> = toc
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        assert_eq!(scripts, ["BgJumpSim.lua"]);
    }

    /// The realm answers the solo-match lever in the client's language, and the addon must read
    /// the answer in each language the game data on this machine has been in.
    #[test]
    fn the_addon_reads_the_lever_in_english_and_in_german() {
        let lua = FILES[1].1;
        for word in [
            "debugging",
            "Debuggen",
            "normal playercount",
            "normale Spielerzahl",
        ] {
            assert!(lua.contains(word), "{word}");
        }
    }
}
