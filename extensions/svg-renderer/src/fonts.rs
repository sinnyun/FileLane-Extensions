//! Let DirectWrite find a requested, installed face instead of asking fontdb
//! to open every installed font for each thumbnail. Markup never supplies paths.
use dwrote::{FontCollection, FontStretch as S, FontStyle as T, FontWeight};
use resvg::usvg::{self, fontdb};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

fn install_face(
    name: &str,
    font: &usvg::Font,
    db: &mut Arc<fontdb::Database>,
    seen: &Mutex<HashSet<PathBuf>>,
) -> bool {
    let Ok(Some(family)) = FontCollection::system().font_family_by_name(name) else {
        return false;
    };
    let style = match font.style() {
        usvg::FontStyle::Normal => T::Normal,
        usvg::FontStyle::Italic => T::Italic,
        usvg::FontStyle::Oblique => T::Oblique,
    };
    let stretch = match font.stretch() {
        usvg::FontStretch::UltraCondensed => S::UltraCondensed,
        usvg::FontStretch::ExtraCondensed => S::ExtraCondensed,
        usvg::FontStretch::Condensed => S::Condensed,
        usvg::FontStretch::SemiCondensed => S::SemiCondensed,
        usvg::FontStretch::Normal => S::Normal,
        usvg::FontStretch::SemiExpanded => S::SemiExpanded,
        usvg::FontStretch::Expanded => S::Expanded,
        usvg::FontStretch::ExtraExpanded => S::ExtraExpanded,
        usvg::FontStretch::UltraExpanded => S::UltraExpanded,
    };
    let Ok(matched) =
        family.first_matching_font(FontWeight::from_u32(font.weight().into()), stretch, style)
    else {
        return false;
    };
    let Ok(files) = matched.create_font_face().files() else {
        return false;
    };
    let Ok(mut paths) = seen.lock() else {
        return false;
    };
    let mut loaded = false;
    for file in files {
        let Ok(path) = file.font_file_path() else {
            continue;
        };
        if paths.contains(&path) {
            loaded = true;
            continue;
        }
        if Arc::make_mut(db).load_font_file(&path).is_ok() {
            paths.insert(path);
            loaded = true;
        }
    }
    loaded
}

pub fn configure(options: &mut usvg::Options<'_>) {
    let seen = Mutex::new(HashSet::new());
    let default_select = usvg::FontResolver::default_font_selector();
    options.font_resolver.select_font = Box::new(move |font, db| {
        let mut found = false;
        for family in font.families() {
            let generic = match family {
                usvg::FontFamily::Named(s) => fontdb::Family::Name(s),
                usvg::FontFamily::Serif => fontdb::Family::Serif,
                usvg::FontFamily::SansSerif => fontdb::Family::SansSerif,
                usvg::FontFamily::Monospace => fontdb::Family::Monospace,
                usvg::FontFamily::Cursive => fontdb::Family::Cursive,
                usvg::FontFamily::Fantasy => fontdb::Family::Fantasy,
            };
            let name = db.family_name(&generic).to_owned();
            if install_face(&name, font, db, &seen) {
                found = true;
                break;
            }
        }
        if !found {
            let name = db.family_name(&fontdb::Family::Serif).to_owned();
            install_face(&name, font, db, &seen);
        }
        default_select(font, db)
    });
    // Preserve fontdb's original missing-glyph fallback. It is needed only if
    // a font actually lacks a character, never for geometry-only SVGs.
    let scanned = AtomicBool::new(false);
    let fallback = usvg::FontResolver::default_fallback_selector();
    options.font_resolver.select_fallback = Box::new(move |ch, excluded, db| {
        if excluded.is_empty() {
            return None;
        }
        if let Some(id) = fallback(ch, excluded, db) {
            return Some(id);
        }
        if !scanned.swap(true, Ordering::Relaxed) {
            Arc::make_mut(db).load_system_fonts();
        }
        fallback(ch, excluded, db)
    });
}
