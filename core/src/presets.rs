//! **The patches** — twenty factory settings, and the player's own.
//!
//! A patch is the panel state it sets, plus the finish the plate was wearing when it
//! was made: the owner asked for the day/night choice to travel with the patch, and
//! it does. Selecting a patch never touches the engine directly — the page writes the
//! values through the bridge, exactly as a hand on a knob would, so the host records
//! them and automation sees them. Cancel is the same path backwards.
//!
//! ## Why the presets live here and not in the page
//!
//! The page is drawn by two shells, and a list of twenty settings compiled into both
//! would be two lists. It also has to be *saved* somewhere, and the plugin's editor
//! cannot write files: only the shell can. So the list, the file and the validation
//! are one module, tested without a window.
//!
//! ## Where the user's patches go
//!
//! One JSON document under the same per-user folder the editor's webview profile
//! uses, so a patch made in the plugin is in the list when the standalone app opens
//! — they are the same instrument. `VMU_PRESETS_DIR` overrides it, which is what the
//! tests use.
//!
//! Names are data, not paths: a patch is stored *inside* one file, so a name with a
//! slash or a `..` in it is a string that will not match anything, never a path that
//! escapes the folder.

use std::path::{Path, PathBuf};

use crate::values::Values;

/// The most patches a player can keep. A list longer than this is a list nobody
/// scrolls, and the page draws it in one column.
pub const MAX_USER_PATCHES: usize = 128;

/// The most characters a patch name may carry.
pub const MAX_NAME: usize = 40;

/// Which finish the plate wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Bright,
    Dark,
}

impl Finish {
    pub fn as_str(self) -> &'static str {
        match self {
            Finish::Bright => "bright",
            Finish::Dark => "dark",
        }
    }

    /// Anything that is not "dark" is bright: the default finish, and what an old
    /// patch that predates the field gets.
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("dark") {
            Finish::Dark
        } else {
            Finish::Bright
        }
    }
}

/// One patch: what it is called, what the plate wears, and the values it sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub finish: Finish,
    pub factory: bool,
    /// The panel state, in the panel's own shape (the ids `set` takes).
    pub params: serde_json::Value,
}

impl Patch {
    fn new(name: &str, finish: Finish, factory: bool, params: Values) -> Self {
        Self {
            name: name.to_string(),
            finish,
            factory,
            params: params.to_json(),
        }
    }

    /// As the page receives it.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name,
            "finish": self.finish.as_str(),
            "factory": self.factory,
            "params": self.params,
        })
    }

    /// Read back from the shape [`Patch::to_json`] writes. A patch that cannot be
    /// read is skipped rather than crashing the list: a hand-edited file must not be
    /// able to stop the instrument drawing.
    fn from_json(v: &serde_json::Value, factory: bool) -> Option<Self> {
        let name = v.get("name")?.as_str()?.to_string();
        let params = v.get("params")?.clone();
        // A patch without the panel's own ids is not a patch this panel can apply.
        params.get("thresh")?;
        Some(Self {
            name,
            finish: Finish::parse(v.get("finish").and_then(|f| f.as_str()).unwrap_or("")),
            factory,
            params,
        })
    }
}

// ---------------------------------------------------------------------------
// The twenty factory patches
// ---------------------------------------------------------------------------

/// A patch under construction, so the table below reads as settings rather than as a
/// struct literal with eleven fields in positional order.
struct Build(Values);

impl Build {
    fn input(mut self, db: f32) -> Self {
        self.0.input = db;
        self
    }
    fn comp(mut self, pct: f32) -> Self {
        self.0.threshold = pct;
        self
    }
    fn attack(mut self, ms: f32) -> Self {
        self.0.attack = ms;
        self
    }
    /// The recovery position, 0…4: 0.2, 0.4, 0.6, 4 and 8 seconds.
    fn rec(mut self, step: i32) -> Self {
        self.0.recovery = step;
        self
    }
    fn out(mut self, db: f32) -> Self {
        self.0.output = db;
        self
    }
    fn tube(mut self, index: i32) -> Self {
        self.0.tube = index;
        self
    }
    fn drive(mut self, pct: f32) -> Self {
        self.0.valve_drive = pct;
        self
    }
    fn limit(mut self, on: bool) -> Self {
        self.0.limit = on;
        self
    }
    fn hp(mut self, on: bool) -> Self {
        self.0.sc_hp = on;
        self
    }
    fn link(mut self, pct: f32) -> Self {
        self.0.link = pct;
        self
    }
}

fn p() -> Build {
    Build(Values::default())
}

/// The patches that ship with the instrument.
///
/// Ordered as a player reaches for them: the clean starting point, the bus settings,
/// then voices for particular sources, then the driven ends. The Output of each is
/// set so the patch is roughly level with its bypass, which is what makes a patch
/// audition mean something — a patch that is simply louder always wins.
pub fn factory() -> Vec<Patch> {
    use Finish::{Bright, Dark};
    vec![
        Patch::new("Init — Flat", Bright, true, p().done()),
        Patch::new(
            "Bus Glue",
            Bright,
            true,
            p().input(3.0)
                .comp(35.0)
                .attack(40.0)
                .rec(2)
                .out(-2.5)
                .done(),
        ),
        Patch::new(
            "Gentle Glue",
            Bright,
            true,
            p().input(2.0)
                .comp(25.0)
                .attack(50.0)
                .rec(3)
                .out(-1.5)
                .done(),
        ),
        Patch::new(
            "Master Bus",
            Bright,
            true,
            p().input(6.0)
                .comp(40.0)
                .attack(30.0)
                .rec(3)
                .out(-4.0)
                .done(),
        ),
        Patch::new(
            "Peak Guard",
            Bright,
            true,
            p().input(4.0)
                .comp(55.0)
                .attack(10.0)
                .rec(0)
                .out(-3.0)
                .limit(true)
                .done(),
        ),
        Patch::new(
            "Broadcast",
            Bright,
            true,
            p().input(9.0)
                .comp(70.0)
                .attack(5.0)
                .rec(0)
                .out(-7.0)
                .limit(true)
                .done(),
        ),
        Patch::new(
            "Vocal Level",
            Bright,
            true,
            p().input(5.0)
                .comp(45.0)
                .attack(25.0)
                .rec(1)
                .out(-3.5)
                .tube(1)
                .done(),
        ),
        Patch::new(
            "Vocal Warm",
            Bright,
            true,
            p().input(3.0)
                .comp(30.0)
                .attack(45.0)
                .rec(2)
                .out(-1.0)
                .tube(2)
                .drive(35.0)
                .done(),
        ),
        Patch::new(
            "Drum Punch",
            Bright,
            true,
            p().input(7.0)
                .comp(50.0)
                .attack(15.0)
                .rec(0)
                .out(-4.5)
                .tube(4)
                .done(),
        ),
        Patch::new(
            "Drum Crush",
            Bright,
            true,
            p().input(12.0)
                .comp(85.0)
                .attack(5.0)
                .rec(0)
                .out(-12.0)
                .tube(4)
                .drive(20.0)
                .limit(true)
                .done(),
        ),
        Patch::new(
            "Bass Tamer",
            Bright,
            true,
            p().input(4.0)
                .comp(40.0)
                .attack(35.0)
                .rec(1)
                .out(-2.0)
                .tube(1)
                .hp(false)
                .done(),
        ),
        Patch::new(
            "Guitar Bed",
            Bright,
            true,
            p().input(3.0)
                .comp(35.0)
                .attack(30.0)
                .rec(2)
                .out(-2.0)
                .tube(3)
                .drive(25.0)
                .done(),
        ),
        Patch::new(
            "Piano Body",
            Bright,
            true,
            p().input(2.0)
                .comp(30.0)
                .attack(45.0)
                .rec(3)
                .out(-1.5)
                .tube(0)
                .done(),
        ),
        Patch::new(
            "Orchestra Ride",
            Bright,
            true,
            p().input(2.0)
                .comp(22.0)
                .attack(60.0)
                .rec(4)
                .out(-1.0)
                .tube(4)
                .done(),
        ),
        Patch::new(
            "Slow Vintage",
            Bright,
            true,
            p().input(4.0)
                .comp(38.0)
                .attack(65.0)
                .rec(4)
                .out(-2.5)
                .tube(3)
                .done(),
        ),
        Patch::new(
            "Fast Catch",
            Bright,
            true,
            p().input(5.0)
                .comp(45.0)
                .attack(6.0)
                .rec(1)
                .out(-3.0)
                .tube(4)
                .done(),
        ),
        Patch::new(
            "Air Clean",
            Bright,
            true,
            p().input(1.5)
                .comp(18.0)
                .attack(55.0)
                .rec(3)
                .out(-0.5)
                .tube(1)
                .drive(0.0)
                .done(),
        ),
        Patch::new(
            "Two Sides",
            Bright,
            true,
            p().input(4.0)
                .comp(34.0)
                .attack(35.0)
                .rec(2)
                .out(-2.0)
                .tube(1)
                .link(0.0)
                .done(),
        ),
        Patch::new(
            "Tube Colour",
            Bright,
            true,
            p().input(4.0)
                .comp(20.0)
                .attack(40.0)
                .rec(2)
                .out(-2.0)
                .tube(2)
                .drive(70.0)
                .done(),
        ),
        Patch::new(
            "Night Drive",
            Dark,
            true,
            p().input(8.0)
                .comp(55.0)
                .attack(25.0)
                .rec(1)
                .out(-5.0)
                .tube(2)
                .drive(100.0)
                .done(),
        ),
    ]
}

impl Build {
    fn done(self) -> Values {
        self.0
    }
}

// ---------------------------------------------------------------------------
// The player's patches
// ---------------------------------------------------------------------------

/// Where the saved patches live.
pub fn dir() -> PathBuf {
    if let Some(custom) = std::env::var_os("VMU_PRESETS_DIR") {
        return PathBuf::from(custom);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let mut p = PathBuf::from(h);
                p.push(".local/share");
                p.into_os_string()
            })
        })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("VariableMU").join("presets")
}

fn file_in(dir: &Path) -> PathBuf {
    dir.join("patches.json")
}

/// The player's own patches, in the order they were saved. A missing or unreadable
/// file is an empty list: the factory ones still ship, and the instrument still
/// draws.
pub fn load_user_from(dir: &Path) -> Vec<Patch> {
    let Ok(text) = std::fs::read_to_string(file_in(dir)) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| Patch::from_json(p, false))
                .collect()
        })
        .unwrap_or_default()
}

fn write_user_to(dir: &Path, patches: &[Patch]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let list: Vec<serde_json::Value> = patches.iter().map(Patch::to_json).collect();
    let text = serde_json::to_string_pretty(&serde_json::Value::Array(list))
        .map_err(|e| format!("could not write the patch list: {e}"))?;
    // Written beside and renamed, so a half-written list is never what is read back.
    let tmp = dir.join("patches.json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("could not save: {e}"))?;
    std::fs::rename(&tmp, file_in(dir)).map_err(|e| format!("could not save: {e}"))
}

/// A name as it is stored: trimmed, without control characters, and short enough to
/// read on the plate.
fn clean_name(name: &str) -> Result<String, String> {
    let trimmed: String = name.trim().chars().filter(|c| !c.is_control()).collect();
    if trimmed.is_empty() {
        return Err("Give the patch a name.".into());
    }
    if trimmed.chars().count() > MAX_NAME {
        return Err(format!("A patch name is at most {MAX_NAME} characters."));
    }
    Ok(trimmed)
}

/// Save (or replace) a patch of the player's, from the panel state it currently has.
pub fn save_to(
    dir: &Path,
    name: &str,
    finish: &str,
    params: serde_json::Value,
) -> Result<Vec<Patch>, String> {
    let name = clean_name(name)?;
    if factory().iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
        return Err(format!(
            "“{name}” is one of the factory patches. Choose another name."
        ));
    }
    if params.get("thresh").is_none() {
        return Err("The panel state could not be read.".into());
    }
    let mut list = load_user_from(dir);
    let patch = Patch {
        name: name.clone(),
        finish: Finish::parse(finish),
        factory: false,
        params,
    };
    match list.iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
        Some(i) => list[i] = patch,
        None => {
            if list.len() >= MAX_USER_PATCHES {
                return Err(format!(
                    "There are already {MAX_USER_PATCHES} patches of your own."
                ));
            }
            list.push(patch);
        }
    }
    write_user_to(dir, &list)?;
    Ok(list)
}

/// Delete one of the player's patches by name. A factory name is not theirs to
/// delete, and deleting a name that is not there is not an error.
pub fn delete_to(dir: &Path, name: &str) -> Result<Vec<Patch>, String> {
    let mut list = load_user_from(dir);
    let before = list.len();
    list.retain(|p| !p.name.eq_ignore_ascii_case(name.trim()));
    if list.len() != before {
        write_user_to(dir, &list)?;
    }
    Ok(list)
}

/// The whole list the page draws: the factory patches first, then the player's.
pub fn all() -> serde_json::Value {
    all_in(&dir())
}

pub fn all_in(dir: &Path) -> serde_json::Value {
    let mut list = factory();
    list.extend(load_user_from(dir));
    serde_json::Value::Array(list.iter().map(Patch::to_json).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vmu-presets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn there_are_twenty_factory_patches() {
        let f = factory();
        assert_eq!(f.len(), 20, "the owner asked for twenty");
        let mut names: Vec<&str> = f.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 20, "every factory patch has its own name");
        assert!(f.iter().all(|p| p.factory));
    }

    #[test]
    fn every_factory_patch_is_a_usable_state() {
        for patch in factory() {
            // Every id the panel writes must be present, or applying the patch would
            // leave a knob where the last one left it.
            for id in [
                "input", "thresh", "attack", "recovery", "limit", "link", "schp", "output", "tube",
                "valve", "power",
            ] {
                assert!(
                    patch.params.get(id).is_some(),
                    "{} is missing {id}",
                    patch.name
                );
            }
            // And every value is inside the range the engine can act on.
            let input = patch.params["input"].as_f64().unwrap();
            let comp = patch.params["thresh"].as_f64().unwrap();
            let attack = patch.params["attack"].as_f64().unwrap();
            let output = patch.params["output"].as_f64().unwrap();
            let rec = patch.params["recovery"].as_i64().unwrap();
            let tube = patch.params["tube"].as_i64().unwrap();
            let drive = patch.params["valve"].as_f64().unwrap();
            assert!((-12.0..=12.0).contains(&input), "{} input", patch.name);
            assert!((0.0..=100.0).contains(&comp), "{} compression", patch.name);
            assert!((5.0..=70.0).contains(&attack), "{} attack", patch.name);
            assert!((-12.0..=24.0).contains(&output), "{} output", patch.name);
            assert!((0..=4).contains(&rec), "{} recovery", patch.name);
            assert!((0..=4).contains(&tube), "{} tube", patch.name);
            assert!((0.0..=100.0).contains(&drive), "{} valve drive", patch.name);
        }
    }

    #[test]
    fn a_patch_saves_and_comes_back() {
        let dir = scratch("roundtrip");
        let params = factory()[3].params.clone();
        let saved = save_to(&dir, "  My Patch  ", "dark", params).expect("save");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "My Patch");
        assert_eq!(saved[0].finish, Finish::Dark);
        assert!(!saved[0].factory);

        let again = load_user_from(&dir);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].name, "My Patch");

        // The same name replaces rather than duplicates.
        let saved = save_to(&dir, "My Patch", "bright", factory()[0].params.clone()).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].finish, Finish::Bright);
        assert_eq!(saved[0].params["input"], 0.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_factory_name_cannot_be_taken_over() {
        let dir = scratch("factoryname");
        let err = save_to(&dir, "bus glue", "bright", factory()[0].params.clone()).unwrap_err();
        assert!(err.contains("factory"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_or_silly_name_is_refused() {
        let dir = scratch("names");
        assert!(save_to(&dir, "   ", "bright", factory()[0].params.clone()).is_err());
        let long = "x".repeat(MAX_NAME + 1);
        assert!(save_to(&dir, &long, "bright", factory()[0].params.clone()).is_err());
        // Control characters are dropped rather than stored.
        let saved = save_to(&dir, "a\u{0}\u{7}b", "bright", factory()[0].params.clone()).unwrap();
        assert_eq!(saved[0].name, "ab");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_that_looks_like_a_path_stays_a_name() {
        let dir = scratch("paths");
        let saved = save_to(
            &dir,
            "../../etc/passwd",
            "bright",
            factory()[0].params.clone(),
        )
        .unwrap();
        assert_eq!(saved[0].name, "../../etc/passwd");
        // It was written inside the one file, not beside it.
        assert!(file_in(&dir).is_file());
        assert_eq!(load_user_from(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_works_and_a_missing_name_is_not_an_error() {
        let dir = scratch("delete");
        save_to(&dir, "One", "bright", factory()[0].params.clone()).unwrap();
        save_to(&dir, "Two", "bright", factory()[0].params.clone()).unwrap();
        let left = delete_to(&dir, "one").unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "Two");
        assert_eq!(delete_to(&dir, "nothing").unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_file_is_an_empty_list_not_a_crash() {
        let dir = scratch("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(file_in(&dir), "{not json").unwrap();
        assert!(load_user_from(&dir).is_empty());
        assert_eq!(all_in(&dir).as_array().map(|a| a.len()), Some(20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_the_page_gets_is_factories_then_mine() {
        let dir = scratch("list");
        save_to(&dir, "Mine", "dark", factory()[0].params.clone()).unwrap();
        let all = all_in(&dir);
        let arr = all.as_array().unwrap();
        assert_eq!(arr.len(), 21);
        assert_eq!(arr[0]["factory"], true);
        assert_eq!(arr[20]["name"], "Mine");
        assert_eq!(arr[20]["finish"], "dark");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
