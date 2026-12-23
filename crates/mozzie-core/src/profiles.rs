use crate::NativeResult;
use mozzie_native::{ApprovedChange, PowerPlan, Priority, ProcessId};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    Balanced,
    HighPerformance,
    UltimatePerformance,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Normal,
    AboveNormal,
    High,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Profile {
    pub power: Option<Plan>,
    pub priority: Option<Level>,
    pub physical_cores: bool,
    pub game_mode: Option<bool>,
    pub timer_1ms: bool,
}

impl Profile {
    pub fn changes(&self, id: ProcessId) -> Vec<ApprovedChange> {
        let mut actions = Vec::new();
        if let Some(plan) = self.power {
            actions.push(ApprovedChange::Power(match plan {
                Plan::Balanced => PowerPlan::Balanced,
                Plan::HighPerformance => PowerPlan::HighPerformance,
                Plan::UltimatePerformance => PowerPlan::UltimatePerformance,
            }));
        }
        if let Some(level) = self.priority {
            actions.push(ApprovedChange::Priority(
                id,
                match level {
                    Level::Normal => Priority::Normal,
                    Level::AboveNormal => Priority::AboveNormal,
                    Level::High => Priority::High,
                },
            ));
        }
        if self.physical_cores {
            actions.push(ApprovedChange::PhysicalCores(id));
        }
        if let Some(on) = self.game_mode {
            actions.push(ApprovedChange::GameMode(on));
        }
        if self.timer_1ms {
            actions.push(ApprovedChange::Timer1ms);
        }
        actions
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub boost: Profile,
    pub accepted: Option<Profile>,
    pub auto_boost: bool,
    pub ignore: Vec<String>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            boost: Profile::default(),
            accepted: None,
            auto_boost: false,
            ignore: crate::detection::BUILTIN
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

impl Library {
    pub fn consent_valid(&self) -> bool {
        self.accepted.as_ref() == Some(&self.boost)
    }
    pub fn automatic_profile(&self) -> Option<&Profile> {
        (self.auto_boost && self.consent_valid() && self.boost != Profile::default())
            .then_some(&self.boost)
    }
    pub fn path() -> NativeResult<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA unavailable")?)
                .join("Mozzie/profiles.toml"),
        )
    }
    pub fn load() -> NativeResult<Self> {
        Self::read(&Self::path()?)
    }
    pub fn save(&self) -> NativeResult<()> {
        self.write(&Self::path()?)
    }
    fn read(path: &Path) -> NativeResult<Self> {
        let text = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut library: Self = toml::from_str(&text)?;
        if !library.consent_valid() {
            library.auto_boost = false;
            library.accepted = None;
        }

        Ok(library)
    }
    fn write(&self, path: &Path) -> NativeResult<()> {
        let data = toml::to_string_pretty(self)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("toml.new");
        let mut file = fs::File::create(&temp)?;
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, path)?;
        Ok(())
    }
}

#[test]
fn profile_round_trip() -> NativeResult<()> {
    let mut lib = Library::default();
    lib.boost.timer_1ms = true;
    lib.accepted = Some(lib.boost.clone());
    assert_eq!(lib, toml::from_str(&toml::to_string(&lib)?)?);
    assert!(toml::from_str::<Profile>("priority = 'Realtime'").is_err());
    Ok(())
}

#[test]
fn auto_requires_matching_nonempty_consent() {
    let mut lib = Library {
        auto_boost: true,
        ..Default::default()
    };
    assert!(lib.automatic_profile().is_none());
    lib.accepted = Some(lib.boost.clone());
    assert!(lib.automatic_profile().is_none());
    lib.boost.timer_1ms = true;
    assert!(lib.automatic_profile().is_none());
    lib.accepted = Some(lib.boost.clone());
    assert!(lib.automatic_profile().is_some());
    lib.boost.game_mode = Some(true);
    assert!(lib.automatic_profile().is_none());
}

#[test]
fn legacy_profiles_cannot_enable_boost() -> NativeResult<()> {
    let lib: Library = toml::from_str("[[games]]\nexecutable = 'game.exe'\ntimer_1ms = true")?;
    assert_eq!(lib, Library::default());
    assert!(!toml::to_string(&lib)?.contains("game.exe"));
    Ok(())
}
