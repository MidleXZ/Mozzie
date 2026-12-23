use crate::{ffi, ProcessId};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::PathBuf;

pub type NativeResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerPlan {
    Balanced,
    HighPerformance,
    UltimatePerformance,
}

impl PowerPlan {
    pub const ALL: [Self; 3] = [
        Self::Balanced,
        Self::HighPerformance,
        Self::UltimatePerformance,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::HighPerformance => "High Performance",
            Self::UltimatePerformance => "Ultimate Performance",
        }
    }
    pub fn find(self, schemes: &[ffi::Scheme]) -> Option<&ffi::Scheme> {
        schemes
            .iter()
            .find(|s| s.name.trim().eq_ignore_ascii_case(self.name()))
    }
    fn resolve(self, schemes: &[ffi::Scheme], active: &str) -> Result<String, MissingPlan> {
        let current = schemes
            .iter()
            .find(|s| s.guid == active && s.name.trim().eq_ignore_ascii_case(self.name()));
        current
            .or_else(|| self.find(schemes))
            .map(|s| s.guid.clone())
            .ok_or(MissingPlan(self))
    }
}

#[derive(Debug)]
pub struct MissingPlan(pub PowerPlan);
impl std::fmt::Display for MissingPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is not installed on this PC.", self.0.name())
    }
}
impl std::error::Error for MissingPlan {}

fn valid_guid(id: &str) -> bool {
    id.len() == 38
        && id.bytes().enumerate().all(|(i, b)| match i {
            0 => b == b'{',
            37 => b == b'}',
            9 | 14 | 19 | 24 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

#[derive(Debug, Clone, Copy)]
#[repr(u32)]
pub enum Priority {
    Normal = 0x20,
    AboveNormal = 0x8000,
    High = 0x80,
}

/// The caller must show the concrete operation to the user before submission.
#[derive(Debug, Clone, Copy)]
pub enum ApprovedChange {
    Power(PowerPlan),
    Priority(ProcessId, Priority),
    PhysicalCores(ProcessId),
    GameMode(bool),
    Timer1ms,
    Monitor(ProcessId),
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "ProcessId")]
struct Identity {
    pid: u32,
    created: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change<T> {
    previous: T,
    requested: T,
}

impl<T: PartialEq> Change<T> {
    fn undo(
        &self,
        current: T,
        set: impl FnOnce(&T, &T) -> Result<(), cxx::Exception>,
    ) -> NativeResult<()> {
        if current == self.previous {
            return Ok(());
        }
        if current != self.requested {
            return Err(
                "Setting changed externally. Restore skipped to preserve the newer value.".into(),
            );
        }
        set(&self.requested, &self.previous)?;
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
enum Entry {
    Power(Change<String>),
    CreatedUltimate(String),
    Priority(#[serde(with = "Identity")] ProcessId, Change<u32>),
    Affinity(#[serde(with = "Identity")] ProcessId, Change<u64>),
    GameMode(Change<i32>),
    Timer(Change<bool>),
    Monitor(#[serde(with = "Identity")] ProcessId, String, Change<bool>),
}

impl Entry {
    fn label(&self) -> String {
        match self {
            Self::Power(_) => "Power plan".into(),
            Self::CreatedUltimate(_) => "Created Ultimate Performance plan".into(),
            Self::Priority(id, _) => format!("Process priority (PID {})", id.pid),
            Self::Affinity(id, _) => format!("CPU affinity (PID {})", id.pid),
            Self::GameMode(_) => "Windows Game Mode".into(),
            Self::Timer(_) => "1 ms timer request".into(),
            Self::Monitor(id, _, _) => format!("Frame monitor (PID {})", id.pid),
        }
    }
    fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Monitor(_, a, _), Self::Monitor(_, b, _)) => a == b,
            (Self::Priority(a, _), Self::Priority(b, _))
            | (Self::Affinity(a, _), Self::Affinity(b, _)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    fn validate(&self) -> NativeResult<()> {
        let valid = match self {
            Self::Priority(_, c) => {
                matches!(c.requested, 0x20 | 0x8000 | 0x80)
                    && matches!(c.previous, 0x20 | 0x40 | 0x80 | 0x4000 | 0x8000)
            }
            Self::Affinity(_, c) => c.requested != 0 && c.requested & c.previous == c.requested,
            Self::GameMode(c) => (-1..=1).contains(&c.previous) && (0..=1).contains(&c.requested),
            Self::Timer(c) | Self::Monitor(_, _, c) => !c.previous && c.requested,
            Self::Power(c) => {
                valid_guid(&c.previous) && valid_guid(&c.requested) && c.previous != c.requested
            }
            Self::CreatedUltimate(id) => valid_guid(id) && id.starts_with("{4D5A"),
        };
        if !valid {
            return Err("Invalid journal values. Recovery refused.".into());
        }
        Ok(())
    }

    fn snapshot(action: ApprovedChange, schemes: &[ffi::Scheme]) -> NativeResult<Option<Self>> {
        macro_rules! capture {
            ($old:expr, $new:expr) => {{
                let previous = $old;
                let requested = $new;
                if previous == requested {
                    return Ok(None);
                }
                Change {
                    previous,
                    requested,
                }
            }};
        }
        Ok(Some(match action {
            ApprovedChange::Power(plan) => {
                let active = ffi::active_scheme()?;
                let guid = plan.resolve(schemes, &active)?;
                Self::Power(capture!(active, guid))
            }
            ApprovedChange::Priority(id, level) => {
                let old = ffi::priority(id)?;
                if !matches!(old, 0x20 | 0x40 | 0x80 | 0x4000 | 0x8000) {
                    return Err(
                        "Cannot safely restore this priority. Realtime is forbidden.".into(),
                    );
                }
                Self::Priority(id, capture!(old, level as u32))
            }
            ApprovedChange::PhysicalCores(id) => {
                Self::Affinity(id, capture!(ffi::affinity(id)?, ffi::physical_mask(id)?))
            }
            ApprovedChange::GameMode(on) => {
                Self::GameMode(capture!(ffi::game_mode()?, i32::from(on)))
            }
            ApprovedChange::Timer1ms => Self::Timer(capture!(ffi::timer_active()?, true)),
            ApprovedChange::Monitor(id) => {
                if !ffi::same_process(id)? {
                    return Err("Process exited".into());
                }
                let name = ffi::trace_name()?;
                let change = capture!(ffi::trace_active(&name)?, true);
                Self::Monitor(id, name, change)
            }
        }))
    }

    fn apply(&self) -> Result<(), cxx::Exception> {
        match self {
            Self::CreatedUltimate(id) => ffi::duplicate_ultimate(id, false),
            Self::Power(c) => ffi::change_scheme(&c.previous, &c.requested),
            Self::Priority(id, c) => ffi::change_priority(*id, c.previous, c.requested),
            Self::Affinity(id, c) => ffi::change_affinity(*id, c.previous, c.requested),
            Self::GameMode(c) => ffi::change_game_mode(c.previous, c.requested),
            Self::Timer(c) => ffi::change_timer(c.previous, c.requested),
            Self::Monitor(id, name, _) => ffi::start_trace(*id, name),
        }
    }

    fn restore(&self) -> NativeResult<()> {
        self.validate()?;
        match self {
            Self::CreatedUltimate(id) => Ok(ffi::delete_created_scheme(id)?),
            Self::Power(c) => c.undo(ffi::active_scheme()?, |a, b| ffi::change_scheme(a, b)),
            Self::Priority(id, _) | Self::Affinity(id, _) if !ffi::same_process(*id)? => Ok(()),
            Self::Priority(id, c) => c.undo(ffi::priority(*id)?, |a, b| {
                ffi::change_priority(*id, *a, *b)
            }),
            Self::Affinity(id, c) => c.undo(ffi::affinity(*id)?, |a, b| {
                ffi::change_affinity(*id, *a, *b)
            }),
            Self::GameMode(c) => c.undo(ffi::game_mode()?, |a, b| ffi::change_game_mode(*a, *b)),
            Self::Timer(c) => c.undo(ffi::timer_active()?, |a, b| ffi::change_timer(*a, *b)),
            Self::Monitor(_, name, c) => {
                c.undo(ffi::trace_active(name)?, |_, _| ffi::stop_trace(name))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct RestoreFailure {
    pub id: u64,
    pub entry: String,
    pub reason: String,
    pub can_discard: bool,
    index: usize,
}

/// Exclusive write-ahead log. Only this module may call native setters.
pub struct Session {
    _lock: File,
    path: PathBuf,
    entries: Vec<Entry>,
    failures: Vec<RestoreFailure>,
    next_id: u64,
}

impl Session {
    /// Recover before allowing any new changes. Never requires elevation at startup.
    pub fn open() -> NativeResult<Self> {
        let root = std::env::var_os("APPDATA").ok_or("APPDATA is unavailable")?;
        Self::open_at(PathBuf::from(root).join("Mozzie"))
    }

    fn open_at(dir: PathBuf) -> NativeResult<Self> {
        fs::create_dir_all(&dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("journal.lock"))?;
        lock.try_lock()
            .map_err(|e| format!("Cannot lock the Mozzie journal: {e}"))?;
        let path = dir.join("journal.json");
        let entries = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        let mut session = Self {
            _lock: lock,
            path,
            entries,
            failures: Vec::new(),
            next_id: 0,
        };
        session.recover();
        Ok(session)
    }

    fn save(&self, entries: &[Entry]) -> NativeResult<()> {
        let temp = self.path.with_extension("json.new");
        let file = File::create(&temp)?;
        serde_json::to_writer_pretty(&file, entries)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp, &self.path)?;
        Ok(())
    }

    /// Returns false for a no-op. A failed write cannot reach the native setter.
    pub fn apply_approved(&mut self, action: ApprovedChange) -> NativeResult<bool> {
        let schemes = if matches!(action, ApprovedChange::Power(_)) {
            ffi::installed_schemes()?
        } else {
            vec![]
        };
        self.apply_with_catalog(action, &schemes)
    }

    fn apply_with_catalog(
        &mut self,
        action: ApprovedChange,
        schemes: &[ffi::Scheme],
    ) -> NativeResult<bool> {
        let Some(entry) = Entry::snapshot(action, schemes)? else {
            return Ok(false);
        };
        if self
            .failures
            .iter()
            .any(|f| self.entries[f.index].same_target(&entry))
        {
            return Err("Resolve the pending restore for this setting first.".into());
        }
        self.commit_entry(entry, Entry::apply)
    }

    /// Only called after confirmation of this specific creation and any UAC prompt.
    pub fn create_ultimate_approved(&mut self, elevate: bool) -> NativeResult<String> {
        let plan = PowerPlan::UltimatePerformance;
        let schemes = ffi::installed_schemes()?;
        if plan.find(&schemes).is_some() {
            return Err("Ultimate Performance is already installed.".into());
        }
        if !self.failures.is_empty() {
            return Err("Resolve pending restores first.".into());
        }
        if !elevate && !ffi::can_create_scheme()? {
            return Err("Creating this plan requires administrator approval.".into());
        }
        let mut id = ffi::fresh_guid()?;
        // Namespace newly allocated IDs so recovery never deletes a stock plan.
        id.replace_range(1..5, "4D5A");
        if schemes.iter().any(|s| s.guid == id) {
            return Err("Duplicate destination ID.".into());
        }
        self.commit_entry(Entry::CreatedUltimate(id.clone()), |_| {
            ffi::duplicate_ultimate(&id, elevate)
        })?;
        let installed = ffi::installed_schemes()?;
        let created = installed
            .iter()
            .find(|s| s.guid == id)
            .ok_or("Windows did not publish the new power plan.")?;
        Ok(format!("Added {} ({id}).", created.name))
    }

    fn commit_entry(
        &mut self,
        entry: Entry,
        apply: impl FnOnce(&Entry) -> Result<(), cxx::Exception>,
    ) -> NativeResult<bool> {
        self.entries.push(entry);
        if let Err(e) = self.save(&self.entries) {
            self.entries.pop();
            return Err(e);
        }
        let index = self.entries.len() - 1;
        if let Err(e) = apply(&self.entries[index]) {
            // Single Windows setters fail without committing a change. Never
            // overwrite a concurrent edit after a failed precondition check.
            let cleanup = if matches!(
                self.entries[index],
                Entry::Monitor(..) | Entry::CreatedUltimate(_)
            ) {
                self.restore_at(index)
            } else {
                self.discard(index)
            };
            if let Err(undo) = cleanup {
                self.record_failure(index, undo.to_string());
                return Err(format!("{e}. Recovery still pending: {undo}").into());
            }
            return Err(e.into());
        }
        Ok(true)
    }

    fn discard(&mut self, index: usize) -> NativeResult<()> {
        let removed = self.entries.remove(index);
        if let Err(error) = self.save(&self.entries) {
            self.entries.insert(index, removed);
            return Err(error);
        }
        self.failures.retain(|f| f.index != index);
        for f in &mut self.failures {
            if f.index > index {
                f.index -= 1;
            }
        }
        Ok(())
    }

    fn restore_at(&mut self, index: usize) -> NativeResult<()> {
        self.entries[index].restore()?;
        self.discard(index)
    }

    pub fn failures(&self) -> &[RestoreFailure] {
        &self.failures
    }

    /// Only failed heads can be discarded. Stop any surviving trace first.
    pub fn discard_failure(&mut self, id: u64) -> NativeResult<()> {
        let index = self
            .failures
            .iter()
            .find(|f| f.id == id && f.can_discard)
            .ok_or("Expired restore selection")?
            .index;
        if matches!(self.entries[index], Entry::Monitor(..)) {
            self.entries[index]
                .restore()
                .map_err(|e| format!("Trace may still be running. Journal entry retained. {e}"))?;
        }
        self.discard(index)
    }

    fn record_failure(&mut self, index: usize, reason: String) {
        self.next_id += 1;
        self.failures.push(RestoreFailure {
            id: self.next_id,
            index,
            reason,
            entry: self.entries[index].label(),
            can_discard: !self.entries[index + 1..]
                .iter()
                .any(|e| e.same_target(&self.entries[index])),
        });
    }

    pub fn apply_group(&mut self, actions: Vec<ApprovedChange>) -> NativeResult<usize> {
        let schemes = if actions
            .iter()
            .any(|a| matches!(a, ApprovedChange::Power(_)))
        {
            ffi::installed_schemes()?
        } else {
            vec![]
        };
        self.apply_group_with_catalog(actions, &schemes)
    }
    fn apply_group_with_catalog(
        &mut self,
        actions: Vec<ApprovedChange>,
        schemes: &[ffi::Scheme],
    ) -> NativeResult<usize> {
        let start = self.entries.len();
        for action in actions {
            if let Err(error) = self.apply_with_catalog(action, schemes) {
                self.recover_from(start, Entry::restore);
                if self.entries.len() > start {
                    return Err(
                        format!("{error}. Rollback incomplete. Review pending restores.").into(),
                    );
                }
                return Err(error);
            }
        }
        Ok(self.entries.len() - start)
    }

    fn recover(&mut self) {
        self.recover_from(0, Entry::restore);
    }

    fn recover_from(&mut self, start: usize, mut restore: impl FnMut(&Entry) -> NativeResult<()>) {
        self.failures.retain(|f| f.index < start);
        for i in (start..self.entries.len()).rev() {
            // If a newer change failed, preserve its dependency chain but
            // still restore unrelated settings, including the ETW session.
            if self.entries[i + 1..]
                .iter()
                .any(|e| e.same_target(&self.entries[i]))
            {
                self.record_failure(i, "Waiting for a newer change to this setting.".into());
                continue;
            }
            if let Err(e) = restore(&self.entries[i]).and_then(|()| self.discard(i)) {
                self.record_failure(i, e.to_string());
            }
        }
    }

    pub fn restore_all(&mut self) -> NativeResult<()> {
        self.recover();
        if self.failures.is_empty() {
            Ok(())
        } else {
            Err(self
                .failures
                .iter()
                .map(|f| format!("{}: {}", f.entry, f.reason))
                .collect::<Vec<_>>()
                .join(". ")
                .into())
        }
    }

    pub fn pending(&self) -> usize {
        self.entries.len()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // A failed restore stays in the journal for the next launch.
        self.recover();
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
