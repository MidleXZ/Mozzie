use crate::NativeResult;
use mozzie_native::{ApprovedChange, PowerPlan, Priority, ProcessId, ProcessInfo};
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
    pub executable: PathBuf,
    pub power: Option<Plan>,
    pub priority: Option<Level>,
    pub physical_cores: bool,
    pub game_mode: Option<bool>,
    pub timer_1ms: bool,
    /// Suggestions only. Always require a separate confirmation.
    pub close_suggestions: Vec<String>,
}

impl Profile {
    pub fn matches(&self, name: &str) -> bool {
        self.executable
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }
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

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    #[serde(default)]
    pub games: Vec<Profile>,
}

impl Library {
    pub fn path() -> NativeResult<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA unavailable")?)
                .join("Mozzie/profiles.toml"),
        )
    }
    pub fn running<'a>(
        &'a self,
        processes: &'a [ProcessInfo],
    ) -> impl Iterator<Item = (&'a Profile, &'a ProcessInfo)> {
        processes.iter().filter_map(|p| {
            self.games
                .iter()
                .find(|g| g.matches(&p.name))
                .map(|g| (g, p))
        })
    }
    fn validate(&self) -> NativeResult<()> {
        for (i, g) in self.games.iter().enumerate() {
            let name = g
                .executable
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Missing executable name")?;
            if !g
                .executable
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
            {
                return Err("Choose an .exe file".into());
            }
            if self.games[..i].iter().any(|other| other.matches(name)) {
                return Err(format!("Duplicate executable name: {name}").into());
            }
        }
        Ok(())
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
        let library: Self = toml::from_str(&text)?;
        library.validate()?;
        Ok(library)
    }
    fn write(&self, path: &Path) -> NativeResult<()> {
        self.validate()?;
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
    let path = std::env::temp_dir().join(format!("mozzie-profiles-{}.toml", std::process::id()));
    let mut lib = Library {
        games: vec![Profile {
            executable: "Games/Space Run.exe".into(),
            power: Some(Plan::HighPerformance),
            priority: Some(Level::AboveNormal),
            physical_cores: true,
            game_mode: Some(false),
            timer_1ms: true,
            close_suggestions: vec!["Editor.exe".into()],
        }],
    };
    lib.write(&path)?;
    assert_eq!(lib, Library::read(&path)?);
    assert!(lib.games[0].matches("SPACE RUN.EXE"));
    lib.games.push(lib.games[0].clone());
    assert!(lib.write(&path).is_err());
    assert_eq!(Library::read(&path)?.games.len(), 1);
    assert!(toml::from_str::<Profile>("priority = 'Realtime'").is_err());
    fs::remove_file(path)?;
    Ok(())
}
