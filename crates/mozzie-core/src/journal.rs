//! The native session owns the single durable journal. Never duplicate writes.
use crate::{profiles::Profile, NativeResult};
pub use mozzie_native::RestoreFailure;
use mozzie_native::{ApprovedChange, ForegroundGame, Session};

pub struct Journal(Session);
impl Journal {
    pub fn open() -> NativeResult<Self> {
        Ok(Self(Session::open()?))
    }
    pub fn failures(&self) -> &[RestoreFailure] {
        self.0.failures()
    }
    pub fn pending(&self) -> usize {
        self.0.pending()
    }
    pub fn discard_failure(&mut self, id: u64) -> NativeResult<()> {
        self.0.discard_failure(id)
    }
    pub fn restore_all(&mut self) -> NativeResult<()> {
        self.0.restore_all()
    }
    pub fn create_ultimate_approved(&mut self, elevate: bool) -> NativeResult<String> {
        self.0.create_ultimate_approved(elevate)
    }
    pub fn start_monitor(&mut self, game: &ForegroundGame) -> NativeResult<bool> {
        self.0.apply_approved(ApprovedChange::Monitor(game.id))
    }
    /// Call only after the player approves the displayed changes.
    pub fn apply_approved(
        &mut self,
        profile: &Profile,
        game: &ForegroundGame,
    ) -> NativeResult<usize> {
        if !mozzie_native::same_process(game.id)? {
            return Err("The detected game is no longer running.".into());
        }
        self.0.apply_group(profile.changes(game.id))
    }
}
