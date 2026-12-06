//! Liste der lokal installierten Schriftfamilien für Texte im Platzieren-Modus.
//! Es werden nur die Kopfdaten der Schriftdateien gelesen; gerendert wird der Text von der
//! WebView mit genau diesen Familiennamen.

use std::collections::BTreeMap;

pub fn list_system_font_families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut families: BTreeMap<String, String> = BTreeMap::new();
    for face in db.faces() {
        let name = face
            .families
            .iter()
            .find(|(_, lang)| *lang == fontdb::Language::English_UnitedStates)
            .or_else(|| face.families.first())
            .map(|(n, _)| n.trim().to_string());
        let Some(name) = name else { continue };
        if !is_usable_family(&name) {
            continue;
        }
        families.entry(name.to_lowercase()).or_insert(name);
    }
    families.into_values().collect()
}

/// Versteckte Systemschriften (macOS: ".SF NS") und kaputte Namen ausblenden.
fn is_usable_family(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && !name.starts_with('#')
        && !name.chars().any(|c| c.is_control() || c == '"' || c == '\\')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_usable_family_names() {
        assert!(is_usable_family("Segoe UI"));
        assert!(is_usable_family("Helvetica Neue"));
        assert!(!is_usable_family(".SF NS"));
        assert!(!is_usable_family(""));
        assert!(!is_usable_family("Bad\"Name"));
    }

    #[test]
    fn test_listing_is_sorted_and_unique() {
        let list = list_system_font_families();
        let mut lower: Vec<String> = list.iter().map(|s| s.to_lowercase()).collect();
        let before = lower.clone();
        lower.sort();
        lower.dedup();
        assert_eq!(before, lower);
    }
}
