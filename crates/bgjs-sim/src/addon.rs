//! The addon the full client carries: a few slash commands for a GM character on a server of
//! one's own (`addon/BgJumpSim`). benilla loads addons from the `AddOns` folder of its state
//! folder, so the launcher writes this one there before the client looks.

use std::io;
use std::path::Path;

use crate::jumps::file::JumpFile;

/// The addon's folder name, which is also its `.toc`'s.
pub const NAME: &str = "BgJumpSim";

/// The addon's files, by name.
pub const FILES: [(&str, &str); 3] = [
    (
        "BgJumpSim.toc",
        include_str!("../addon/BgJumpSim/BgJumpSim.toc"),
    ),
    (
        "BgJumpSim.lua",
        include_str!("../addon/BgJumpSim/BgJumpSim.lua"),
    ),
    (JUMPS_FILE, include_str!("../addon/BgJumpSim/Jumps.lua")),
];

/// The file of the addon that lists the jump spots: the one file of it that is written from
/// what is on this machine ([`jumps_lua`]).
pub const JUMPS_FILE: &str = "Jumps.lua";

/// How far over a jump spot's start `/jump` puts the character, in yards: put at the ground's
/// own height, a character can fall through it.
pub const START_LIFT: f32 = 0.5;

/// The addon's list of jump spots, as Lua: for each its name, in letters the 1.12 client can
/// draw, and the server command that goes to where it starts. With no jump file, the list with
/// nothing in it, which is the copy the addon ships.
pub fn jumps_lua(file: Option<&JumpFile>) -> String {
    let Some(file) = file else {
        return FILES[2].1.to_string();
    };
    let mut lua = String::from(
        "-- The jump spots `/jump` goes to, written by the launcher from the jump file when the game\n\
         -- started. Points of a real map: this file stays where it is.\n\
         BgJumpSim.JUMPS = {\n",
    );
    for (i, jump) in file.jumps.iter().enumerate() {
        let name = jump.name(false);
        let drawable =
            !name.trim().is_empty() && name.chars().all(|c| c == ' ' || c.is_ascii_graphic());
        let name = if drawable {
            name.replace('\\', "\\\\").replace('"', "\\\"")
        } else {
            format!("jump {}", i + 1)
        };
        let [x, y, z] = jump.start;
        lua += &format!(
            "    {{ name = \"{name}\", go = \".go xyz {x:.2} {y:.2} {:.2}\" }},\n",
            z + START_LIFT
        );
    }
    lua + "}\n"
}

/// Writes the addon into `addons`, the client's `AddOns` folder, replacing an older copy of it
/// and touching nothing else there. `jumps` is its list of jump spots ([`jumps_lua`]).
pub fn install(addons: &Path, jumps: &str) -> io::Result<()> {
    let dir = addons.join(NAME);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in FILES {
        let text = if name == JUMPS_FILE { jumps } else { text };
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
        install(&addons, &jumps_lua(None)).unwrap();
        for (name, text) in FILES {
            let written = std::fs::read_to_string(addons.join(NAME).join(name)).unwrap();
            assert_eq!(written, text, "{name}");
        }
        // The list of jump spots is the one given, and a new one takes its place.
        for list in ["-- one list", "-- another"] {
            install(&addons, list).unwrap();
            let written = std::fs::read_to_string(addons.join(NAME).join(JUMPS_FILE)).unwrap();
            assert_eq!(written, list);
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

        install(&addons, &jumps_lua(None)).unwrap();
        let lua = std::fs::read_to_string(addons.join(NAME).join("BgJumpSim.lua")).unwrap();
        assert_eq!(lua, FILES[1].1);
        let theirs = std::fs::read_to_string(addons.join("Another").join("Another.lua")).unwrap();
        assert_eq!(theirs, "-- theirs");
        std::fs::remove_dir_all(addons.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_jump_list_names_each_jump_and_the_command_to_its_start() {
        let file = crate::jumps::file::tests::sample();
        let lua = jumps_lua(Some(&file));
        assert!(lua.starts_with("-- "), "{lua}");
        assert!(lua.contains("BgJumpSim.JUMPS = {\n"), "{lua}");
        // Half a yard over the start.
        assert!(
            lua.contains(r#"    { name = "The crate", go = ".go xyz 10.00 20.00 5.50" },"#),
            "{lua}"
        );
        // A name the 1.12 client has no letters for is a number.
        assert!(
            lua.contains(r#"    { name = "jump 2", go = ".go xyz 0.00 0.00 0.50" },"#),
            "{lua}"
        );
    }

    #[test]
    fn a_name_cannot_break_out_of_its_string() {
        let mut file = crate::jumps::file::tests::sample();
        file.jumps[0].name_en = r#"a "b" \c"#.into();
        let lua = jumps_lua(Some(&file));
        assert!(lua.contains(r#"name = "a \"b\" \\c","#), "{lua}");
    }

    #[test]
    fn with_no_jump_file_the_list_is_the_one_the_addon_ships() {
        assert_eq!(jumps_lua(None), FILES[2].1);
        assert!(jumps_lua(None).contains("BgJumpSim.JUMPS = {}"));
    }

    #[test]
    fn the_toc_names_the_scripts_in_order_and_the_1_12_interface() {
        let toc = FILES[0].1;
        assert!(toc.lines().any(|l| l.trim() == "## Interface: 11200"));
        let scripts: Vec<&str> = toc
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        // The list after the script: it fills a table the script makes.
        assert_eq!(scripts, ["BgJumpSim.lua", "Jumps.lua"]);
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
