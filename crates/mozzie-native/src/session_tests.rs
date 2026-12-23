use super::*;

fn sandbox() -> PathBuf {
    std::env::temp_dir().join(ffi::trace_name().unwrap())
}

#[test]
fn unavailable_journal_blocks_the_setter() -> NativeResult<()> {
    let dir = sandbox();
    let mut session = Session::open_at(dir.clone())?;
    assert!(Session::open_at(dir.clone()).is_err());
    fs::create_dir(dir.join("journal.json.new"))?;
    assert!(session.apply_approved(ApprovedChange::Timer1ms).is_err());
    assert_eq!(session.pending(), 0);
    assert!(!ffi::timer_active()?);
    drop(session);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn stale_process_and_expired_timer_recover_idempotently() -> NativeResult<()> {
    let dir = sandbox();
    let s = Session::open_at(dir.clone())?;
    let mut id = ffi::identify(std::process::id())?;
    id.created ^= 1;
    s.save(&[
        Entry::Priority(
            id,
            Change {
                previous: 32,
                requested: 128,
            },
        ),
        Entry::Timer(Change {
            previous: false,
            requested: true,
        }),
    ])?;
    drop(s);
    let s = Session::open_at(dir.clone())?;
    assert_eq!(s.pending(), 0);
    assert_eq!(fs::read_to_string(&s.path)?, "[]");
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn invalid_priority_does_not_block_unrelated_recovery() -> NativeResult<()> {
    let dir = sandbox();
    let mut s = Session::open_at(dir.clone())?;
    let id = ffi::identify(std::process::id())?;
    s.entries = vec![
        Entry::Timer(Change {
            previous: false,
            requested: true,
        }),
        Entry::Priority(
            id,
            Change {
                previous: 0x100,
                requested: 0x80,
            },
        ),
    ];
    s.save(&s.entries)?;
    assert!(s.restore_all().is_err());
    let remaining: Vec<Entry> = serde_json::from_slice(&fs::read(&s.path)?)?;
    assert!(matches!(remaining.as_slice(), [Entry::Priority(_, _)]));
    s.entries.clear();
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn preserves_external_edits() {
    let delta = Change {
        previous: 10,
        requested: 20,
    };
    assert!(delta
        .undo(30, |_, _| panic!("external edit overwritten"))
        .is_err());
}

#[test]
#[ignore = "Starts a journaled ETW session for the local DXGI fixture"]
fn live_trace() -> NativeResult<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let dir = sandbox();
    let mut s = Session::open_at(dir.clone())?;
    let mut fixture =
        Command::new(std::env::var_os("MOZZIE_FIXTURE").ok_or("Missing DXGI fixture")?)
            .stdin(Stdio::piped())
            .spawn()?;
    let id = ffi::identify(fixture.id())?;
    s.apply_approved(ApprovedChange::Monitor(id))?;
    let log: Vec<Entry> = serde_json::from_slice(&fs::read(&s.path)?)?;
    let Entry::Monitor(_, name, delta) = &log[0] else {
        panic!("missing trace")
    };
    assert!(!delta.previous && delta.requested);
    fixture.stdin.as_mut().unwrap().write_all(b"g")?;
    let mut count = 0;
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let batch = ffi::poll_frames()?;
        assert_eq!(batch.dropped, 0);
        assert!(batch.frequency > 0);
        for frame in &batch.frames {
            assert!(frame.start_ticks > 0 && frame.end_ticks >= frame.start_ticks);
            assert_ne!(frame.swap_chain, 0);
        }
        count += batch.frames.len();
        if count >= 30 {
            break;
        }
    }
    s.restore_all()?;
    assert!(!ffi::trace_active(name)?);
    assert_eq!(fs::read_to_string(&s.path)?, "[]");
    drop(fixture.stdin.take());
    assert!(fixture.wait()?.success());
    assert_eq!(count, 30);
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}
