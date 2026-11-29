//! Match an installed game folder to its entry in the catalog index.
//!
//! Search cards come from the index, which carries each game's Steam appId, so
//! they always have art. A Library folder often has no appId: `installed::game_in`
//! takes the title from the folder name and leaves the id unset. Folder names come
//! from whoever made them, so they are not spelled like the index title. Steam's
//! own rule applies to folders it made: lowercase, and punctuation that is not
//! `.` or `-` becomes `_`. The decorations repackers add, `-SteamRIP` or
//! `v1.2.3`, then sit between the folder name and the title.
//!
//! Two keys are tried, most specific first: the name as it stands, then the name
//! with its decorations dropped. A folder that matches neither gets nothing.
//! Nothing is guessed at, so a wrong game's art cannot be shown.

use std::collections::{HashMap, HashSet};

/// One catalog entry, as far as a folder name is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub app_id: u64,
    pub catalog_id: String,
}

/// What an installed folder turned out to be, from `Titles::resolve_folder`.
/// Either half can be absent: a bare folder name may match a title while no
/// sidecar id backs it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub app_id: Option<u64>,
    pub catalog_id: Option<String>,
}

/// Drop balanced `()`/`[]`/`{}` groups, however nested or left unclosed.
fn strip_groups(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            other if depth == 0 => out.push(other),
            _ => {}
        }
    }
    out
}

/// Lowercase, every run of other punctuation collapsed to one `_`, bracketed
/// groups gone. So `Portal: Mega Decoupling` and `Portal_Mega_Decoupling` both
/// become `portal_mega_decoupling`, and `R.E.P.O. (Multiplayer Beta)` becomes
/// `r_e_p_o_multiplayer_beta`.
///
/// Returns `None` when nothing letter- or digit-shaped is left.
pub fn fold(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut pending = false;
    for ch in strip_groups(raw).chars() {
        if ch.is_alphanumeric() {
            if pending && !out.is_empty() {
                out.push('_');
            }
            pending = false;
            out.extend(ch.to_lowercase());
        } else {
            pending = true;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Words that name the packer, not the game. Kept short on purpose: an
/// unrecognised tag leaves the folder unmatched, which costs one picture and
/// never the wrong one.
const GROUPS: &[&str] = &[
    "steamrip",
    "reloaded",
    "codex",
    "rune",
    "empress",
    "flt",
    "skidrow",
    "congame",
    "hoodlum",
    "platinum",
    "cpv",
    "dogplayer",
    "tinyisus",
    "malta",
    "elamigo",
    "gamesrib",
    "3xpl",
    "postapka",
    "dradothon",
    "playnomore",
    "onlinefix",
    "fitgirl",
    "repack",
    "repacked",
    "repacks",
    "multilanguage",
];

/// Tokens that state which build of the game this is, not which game.
const BUILD_WORDS: &[&str] = &["build", "update", "patch", "hotfix", "version", "ver"];

/// True for `123`, `1_2_3` or `1_0`: digits and separators only, at least one
/// digit. A token that still holds a letter, `v1` or `beta2`, is not this.
fn is_numbered(token: &str) -> bool {
    let mut digits = 0;
    for ch in token.chars() {
        match ch {
            '0'..='9' => digits += 1,
            '_' => {}
            _ => return false,
        }
    }
    digits > 0
}

/// True for `v1.2.3`, `v12`, `mult7`, `multi8`: a short word welded to digits.
fn is_version(token: &str) -> bool {
    for prefix in ["v", "mult", "multi", "ver"] {
        if let Some(rest) = token.strip_prefix(prefix) {
            if !rest.is_empty() && is_numbered(rest) {
                return true;
            }
        }
    }
    false
}

/// True for `0`, `1` or `01`: the numbers a version starts with. A sequel is
/// numbered 2 or higher, so a run that starts this way is a version alone.
fn starts_a_version(token: &str) -> bool {
    token.parse::<u64>().is_ok_and(|n| n <= 1)
}

/// The same key as `fold`, with packer and build tokens dropped. Only ever
/// tried after the exact key misses, so a title that legitimately carries one
/// of these words keeps matching on its full name first.
pub fn fold_bare(raw: &str) -> Option<String> {
    let folded = fold(raw)?;
    let tokens: Vec<&str> = folded.split('_').filter(|t| !t.is_empty()).collect();
    let mut kept: Vec<&str> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    // Set when a token is dropped as a version marker, so the plain numbers
    // that continue it survive: `v1.0` folds to `v1_0`.
    let mut trailing = false;
    while i < tokens.len() {
        let token = tokens[i];
        if GROUPS.contains(&token) {
            i += 1;
            continue;
        }
        if is_version(token) {
            trailing = true;
            i += 1;
            continue;
        }
        if BUILD_WORDS.contains(&token) {
            // `build 123` as two tokens, or `build123` welded into one. A build
            // word on its own is part of a title and stays.
            if let Some(next) = tokens.get(i + 1) {
                if is_numbered(next) {
                    trailing = true;
                    i += 2;
                    continue;
                }
            }
            if let Some(digits) = token.strip_prefix("build") {
                if !digits.is_empty() && is_numbered(digits) {
                    trailing = true;
                    i += 1;
                    continue;
                }
            }
        }
        // Folding turns a dotted version `1.2.3` into three separate tokens, and
        // it welds an instalment number to the version after it: `Portal 2
        // 1.0.2` becomes `portal 2 1 0 2`. A lone number names the instalment
        // and stays, so `Portal 2` never falls back to `Portal`.
        //
        // In a run of two or more, the first number is the instalment unless
        // it is 0 or 1, which is how versions start and sequels do not. So
        // `Some Game 1.2.3` drops the whole run, while `Portal 2 1.0.2` keeps
        // `2` and `Cyberpunk 2077 2.1` keeps `2077`. A run that opens the
        // title is part of the name (`1-2-Switch`) and stays whole.
        if is_numbered(token) {
            let mut run = 1;
            while tokens.get(i + run).is_some_and(|t| is_numbered(t)) {
                run += 1;
            }
            if trailing {
                i += run;
                continue;
            }
            if run >= 2 && !kept.is_empty() {
                if !starts_a_version(token) {
                    kept.push(token);
                }
                i += run;
                continue;
            }
        }
        kept.push(token);
        // A version marker only swallows the numbers right after it. Once a
        // word comes back, a later number is part of the title again.
        trailing = false;
        i += 1;
    }
    (!kept.is_empty()).then(|| kept.join("_"))
}

/// Index titles keyed on both spellings: exact and decoration-free.
#[derive(Default)]
pub struct Titles {
    /// Index titles as spelled, folded.
    exact: HashMap<String, Hit>,
    /// The same entries keyed on the title with its decorations dropped. This
    /// is what a decorated folder name matches against, and a plain title
    /// belongs here too: the folder carries the decoration, not the index.
    bare: HashMap<String, Hit>,
    /// Entries by their catalog gameID, for a sidecar that has one.
    by_id: HashMap<String, Hit>,
    /// Keys two different games share in each map, so neither can be answered.
    clash_exact: HashSet<String>,
    clash_bare: HashSet<String>,
}

/// File one key, retiring it if a different game already holds it.
fn file(map: &mut HashMap<String, Hit>, clash: &mut HashSet<String>, key: String, hit: Hit) {
    if clash.contains(&key) {
        return;
    }
    match map.get(&key) {
        Some(prev) if prev.app_id != hit.app_id => {
            map.remove(&key);
            clash.insert(key);
        }
        Some(_) => {}
        None => {
            map.insert(key, hit);
        }
    }
}

impl Titles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.exact.len()
    }

    /// True when no title is loaded, so a scan can skip the whole lookup.
    pub fn is_empty(&self) -> bool {
        self.exact.is_empty()
    }

    /// File one index title under both keys. The same app under two spellings
    /// is fine; two different apps under one spelling is not, and both lose it.
    pub fn insert(&mut self, title: &str, app_id: u64, catalog_id: &str) {
        if catalog_id.is_empty() {
            return;
        }
        let hit = Hit {
            app_id,
            catalog_id: catalog_id.to_string(),
        };
        self.by_id
            .entry(catalog_id.to_string())
            .or_insert_with(|| hit.clone());
        if let Some(key) = fold(title) {
            file(&mut self.exact, &mut self.clash_exact, key, hit.clone());
        }
        if let Some(key) = fold_bare(title) {
            file(&mut self.bare, &mut self.clash_bare, key, hit);
        }
    }

    /// The entry whose index title folds to exactly this, ignoring packer and
    /// version words. Used to tell a real title match from a decorated one.
    pub fn by_title(&self, name: &str) -> Option<&Hit> {
        let key = fold(name)?;
        if self.clash_exact.contains(&key) {
            return None;
        }
        self.exact.get(&key)
    }

    /// The entry a catalog gameID names. A sidecar's id is trustworthy, so this
    /// skips the name matching entirely.
    pub fn by_catalog_id(&self, catalog_id: &str) -> Option<&Hit> {
        if catalog_id.is_empty() {
            return None;
        }
        self.by_id.get(catalog_id)
    }

    /// Resolve one installed folder against the index.
    ///
    /// `folder` is the install path, `title` the display name from its sidecar
    /// (or the folder name, for a folder Reka did not download), and
    /// `known_catalog_id` whatever the sidecar already carries.
    ///
    /// The app id may come from either matching tier, so a decorated folder
    /// name still gets art. The catalog id only comes from a sidecar id or an
    /// exact title match, so decorations never invent a link to the wrong game
    /// page. A title two games share answers nothing.
    pub fn resolve_folder(&self, folder: &str, title: &str, known_catalog_id: &str) -> Resolution {
        let mut out = Resolution::default();
        if let Some(hit) = self.by_catalog_id(known_catalog_id) {
            out.catalog_id = Some(hit.catalog_id.clone());
            out.app_id = Some(hit.app_id);
            return out;
        }
        // Steam writes folders with its own rule: lowercased, every run of
        // other punctuation collapsed to one `_`. Our fold does the same, so
        // the folder name is a title like any other.
        let name = folder
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(folder);
        let Some(hit) = self.lookup(name).or_else(|| self.lookup(title)) else {
            return out;
        };
        out.app_id = Some(hit.app_id);
        let exact = self
            .by_title(name)
            .or_else(|| self.by_title(title))
            .filter(|found| found.app_id == hit.app_id);
        if let Some(hit) = exact {
            out.catalog_id = Some(hit.catalog_id.clone());
        }
        out
    }

    /// The entry a folder name means, or None when it names nothing or several.
    /// The spelling as it stands is tried first, so a decorated index title
    /// cannot steal a plain folder's match.
    pub fn lookup(&self, folder: &str) -> Option<&Hit> {
        let exact = fold(folder)?;
        if !self.clash_exact.contains(&exact) {
            if let Some(hit) = self.exact.get(&exact) {
                return Some(hit);
            }
        }
        let bare = fold_bare(folder)?;
        if bare == exact || self.clash_bare.contains(&bare) {
            return None;
        }
        self.bare.get(&bare)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &[(&str, u64)] = &[
        ("Some Game", 1),
        ("Portal", 2),
        ("Portal 2", 3),
        ("Grand Theft Auto V", 4),
        ("PAYDAY 2", 5),
        ("Karrmot Full-Face Skin Pack", 6),
        ("Counter-3a -Starter-Accessory-Pack", 7),
        ("Some Game 2", 8),
        ("R.E.P.O.", 9),
        ("14 Days", 10),
    ];

    fn titles() -> Titles {
        let mut t = Titles::new();
        for (title, id) in FIXTURES {
            t.insert(title, *id, &format!("cat{id}"));
        }
        t
    }

    fn id_of(folder: &str) -> Option<u64> {
        titles().lookup(folder).map(|h| h.app_id)
    }

    #[test]
    fn a_steam_folder_name_matches_its_title() {
        assert_eq!(id_of("Portal_Mega"), None);
        assert_eq!(id_of("portal_2"), Some(3));
        assert_eq!(id_of("PAYDAY_2"), Some(5));
        assert_eq!(id_of("karrmot_full_face_skin_pack"), Some(6));
        assert_eq!(id_of("r_e_p_o"), Some(9));
    }

    #[test]
    fn a_packer_tag_is_dropped_when_the_plain_name_is_not_in_the_index() {
        // The shape reported in issue #15.
        assert_eq!(id_of("Some Game-SteamRIP"), Some(1));
        assert_eq!(id_of("some_game_steamrip"), Some(1));
        assert_eq!(id_of("Some Game [FitGirl Repack]"), Some(1));
        assert_eq!(id_of("Some Game - CODEX"), Some(1));
        assert_eq!(id_of("Portal_2_Codex"), Some(3));
    }

    #[test]
    fn a_version_or_build_suffix_is_dropped() {
        assert_eq!(id_of("Some Game v1.2.3"), Some(1));
        assert_eq!(id_of("some_game_v1_2_3"), Some(1));
        assert_eq!(id_of("Some Game (Build 123)"), Some(1));
        assert_eq!(id_of("Some Game Build 123"), Some(1));
        assert_eq!(id_of("Some Game 1.2.3"), Some(1));
    }

    #[test]
    fn a_number_that_names_the_game_is_kept() {
        // Dropping `2` would point `Portal_2` at `Portal`.
        assert_eq!(id_of("Portal_2"), Some(3));
        assert_eq!(id_of("portal_2_v1.0"), Some(3));
        assert_eq!(id_of("grand_theft_auto_v"), Some(4));
    }

    #[test]
    fn a_sequel_with_a_bare_version_keeps_its_number() {
        // `2 1.0.2` folds to one run of numbers. Dropping all of it pointed
        // the sequel at the first game.
        assert_eq!(id_of("Portal 2 1.0.2"), Some(3));
        assert_eq!(id_of("portal_2_1_0_2"), Some(3));
        assert_eq!(id_of("Some Game 2 1.0.5"), Some(8));
        // A sequel the index does not have must not borrow the first game.
        assert_eq!(id_of("Some Game 3 1.0"), None);
        assert_eq!(id_of("Portal 4 2.0"), None);
        // A version starting at 0 or 1 is a version, with nothing to keep.
        assert_eq!(id_of("Some Game 0.9"), Some(1));
        assert_eq!(id_of("Some Game 1.0.0.4"), Some(1));
    }

    #[test]
    fn a_version_marker_swallows_only_the_numbers_after_it() {
        // `v1` drops the `0` that follows it, not a number after a later word.
        assert_eq!(
            fold_bare("some_game_v1_0_part_2").unwrap(),
            "some_game_part_2"
        );
    }

    #[test]
    fn numbers_that_open_a_title_stay() {
        assert_eq!(fold_bare("1-2-Switch").unwrap(), "1_2_switch");
        assert_eq!(fold_bare("Cyberpunk 2077 2.1").unwrap(), "cyberpunk_2077");
    }

    #[test]
    fn the_plain_folder_matches_the_plain_title() {
        assert_eq!(id_of("Some Game"), Some(1));
        assert_eq!(id_of("some_game"), Some(1));
        assert_eq!(id_of("SOME GAME"), Some(1));
        assert_eq!(id_of("Some-Game"), Some(1));
        assert_eq!(id_of("Some.Game"), Some(1));
    }

    #[test]
    fn a_folder_naming_a_different_game_matches_nothing() {
        assert_eq!(id_of("Some Game 3"), None);
        assert_eq!(id_of("some_game_2"), Some(8));
        assert_eq!(id_of("Not A Game At All"), None);
        assert_eq!(id_of(""), None);
        assert_eq!(id_of("!!!"), None);
        assert_eq!(id_of("repeats_rifrs_update_v1.1.1"), None);
    }

    #[test]
    fn two_titles_folding_alike_answer_neither() {
        let mut t = Titles::new();
        t.insert("Portal 2", 3, "a");
        t.insert("Portal 2", 4, "b");
        assert_eq!(t.lookup("Portal_2").map(|h| h.app_id), None);
    }

    #[test]
    fn the_same_title_filed_twice_is_not_a_collision() {
        let mut t = Titles::new();
        t.insert("Portal 2", 3, "a");
        t.insert("Portal 2", 3, "a");
        assert_eq!(t.len(), 1);
        assert_eq!(
            t.lookup("Portal_2").map(|h| h.catalog_id.as_str()),
            Some("a")
        );
    }

    #[test]
    fn the_hit_carries_the_catalog_id() {
        let t = titles();
        let hit = t.lookup("Some_Game-SteamRIP").unwrap();
        assert_eq!(hit.catalog_id, "cat1");
    }

    #[test]
    fn a_catalog_id_resolves_without_matching_names() {
        let t = titles();
        assert_eq!(t.by_catalog_id("cat7").map(|h| h.app_id), Some(7));
        assert_eq!(t.by_catalog_id(""), None);
        assert_eq!(t.by_catalog_id("nope"), None);
    }

    #[test]
    fn a_sidecar_catalog_id_is_used_before_any_name_match() {
        let t = titles();
        // A decorated folder name still resolves, because the id is tried first.
        let hit = t.resolve_folder("/lib/Some Game-SteamRIP", "Some Game", "cat1");
        assert_eq!(hit.app_id, Some(1));
        assert_eq!(hit.catalog_id.as_deref(), Some("cat1"));
    }

    #[test]
    fn a_decorated_folder_gets_art_but_no_link_to_a_game_page() {
        // The tiered rule from issue #15: art may come from a stripped match,
        // but a link to the catalog page only from an exact title, so a packer
        // name can never open the wrong game.
        let hit = titles().resolve_folder("/lib/Some Game-SteamRIP", "Some Game-SteamRIP", "");
        assert_eq!(hit.app_id, Some(1));
        assert_eq!(hit.catalog_id, None);
    }

    #[test]
    fn an_exact_folder_name_gets_both() {
        let hit = titles().resolve_folder("/lib/some_game", "Some Game", "");
        assert_eq!(hit.app_id, Some(1));
        assert_eq!(hit.catalog_id.as_deref(), Some("cat1"));
    }

    #[test]
    fn a_folder_naming_nothing_resolves_to_nothing() {
        let hit = titles().resolve_folder("/lib/Whatever", "Whatever", "");
        assert_eq!(hit, Resolution::default());
    }

    #[test]
    fn only_the_last_path_component_is_matched() {
        // The library root must not answer as a game.
        let hit = titles().resolve_folder("/lib/Some Game/Downloads", "Downloads", "");
        assert_eq!(hit.app_id, None);
    }

    #[test]
    fn fold_folds_punctuation_and_drops_groups() {
        assert_eq!(
            fold("Portal: Mega Decoupling").unwrap(),
            "portal_mega_decoupling"
        );
        assert_eq!(fold("R.E.P.O. (Beta)").unwrap(), "r_e_p_o");
        assert_eq!(fold("Unclosed (Beta").unwrap(), "unclosed");
        assert_eq!(fold("  Some   Game  ").unwrap(), "some_game");
        assert_eq!(fold("!!!"), None);
    }

    #[test]
    fn fold_bare_leaves_a_plain_title_alone() {
        assert_eq!(fold_bare("Portal_2").unwrap(), "portal_2");
        assert_eq!(fold_bare("some_game_steamrip").unwrap(), "some_game");
        assert_eq!(fold_bare("14_days").unwrap(), "14_days");
    }
}
