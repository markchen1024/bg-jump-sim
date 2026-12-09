//! The font the screen's text is set in, and the choice between its two languages.

use std::path::{Path, PathBuf};

use bevy::prelude::*;

/// The fonts with Chinese in them that are looked for in Windows' font folder, in this order.
pub const FONT_FILES: [&str; 3] = ["simhei.ttf", "Deng.ttf", "msyh.ttc"];

/// The font of everything written on screen. Without one that has Chinese in it, the screen
/// speaks English in Bevy's built-in font, which holds ASCII alone.
#[derive(Resource, Clone, Debug)]
pub struct UiFont {
    pub handle: Handle<Font>,
    /// The font has Chinese in it.
    pub cjk: bool,
}

/// The Chinese or the English of a piece of text, by what the font can show.
pub fn t(cjk: bool, zh: &'static str, en: &'static str) -> &'static str {
    if cjk {
        zh
    } else {
        en
    }
}

/// Windows' font folder.
pub fn font_dir() -> Option<PathBuf> {
    let windows = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot"))?;
    Some(PathBuf::from(windows).join("Fonts"))
}

/// The first of [`FONT_FILES`] in `dir` that is there and is a font.
pub fn first_font(dir: &Path) -> Option<(&'static str, Font)> {
    FONT_FILES.iter().find_map(|name| {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        let font = Font::try_from_bytes(bytes).ok()?;
        Some((*name, font))
    })
}

/// Whether `BGJS_LANG` asks for the English screen: `en`, in either case.
pub fn wants_english(lang: Option<&str>) -> bool {
    lang.is_some_and(|l| l.trim().eq_ignore_ascii_case("en"))
}

/// Chooses the screen's font: a Chinese one of this machine's, unless `BGJS_LANG=en` or there
/// is none.
pub fn choose_font(fonts: Option<&mut Assets<Font>>) -> UiFont {
    let english = wants_english(std::env::var("BGJS_LANG").ok().as_deref());
    let found = if english {
        None
    } else {
        font_dir().and_then(|dir| first_font(&dir))
    };
    match (found, fonts) {
        (Some((name, font)), Some(fonts)) => {
            info!("bgjs: text is set in {name}");
            UiFont {
                handle: fonts.add(font),
                cjk: true,
            }
        }
        _ => {
            if !english {
                warn!("bgjs: no font with Chinese in it was found; the screen speaks English");
            }
            UiFont {
                handle: Handle::default(),
                cjk: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_follows_the_font() {
        assert_eq!(t(true, "地面", "ground"), "地面");
        assert_eq!(t(false, "地面", "ground"), "ground");
    }

    #[test]
    fn a_font_file_that_is_missing_or_broken_is_passed_over() {
        let dir = std::env::temp_dir().join(format!("bgjs-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The first name is there and is no font; the others are not there.
        std::fs::write(dir.join(FONT_FILES[0]), b"not a font at all").unwrap();
        assert!(first_font(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_font_of_this_machine_loads() {
        // On a machine with none of the fonts there is nothing to load, and the screen speaks
        // English in the built-in font.
        let Some(dir) = font_dir().filter(|d| FONT_FILES.iter().any(|f| d.join(f).is_file()))
        else {
            return;
        };
        let (name, _) = first_font(&dir).expect("one of the fonts that are there loads");
        assert!(FONT_FILES.contains(&name));
    }

    #[test]
    fn english_is_asked_for_by_name() {
        assert!(wants_english(Some("en")) && wants_english(Some(" EN ")));
        assert!(!wants_english(None) && !wants_english(Some("zh")) && !wants_english(Some("")));
    }
}
