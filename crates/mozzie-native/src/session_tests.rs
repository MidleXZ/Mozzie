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

#[test]
fn external_power_change_opens_with_discardable_failure() -> NativeResult<()> {
    let dir = sandbox();
    let active = ffi::active_scheme()?;
    let mut other = [ffi::fresh_guid()?, ffi::fresh_guid()?].into_iter();
    let s = Session::open_at(dir.clone())?;
    s.save(&[Entry::Power(Change {
        previous: other.next().unwrap(),
        requested: other.next().unwrap(),
    })])?;
    drop(s);
    let mut s = Session::open_at(dir.clone())?;
    assert_eq!(s.failures().len(), 1);
    assert!(s.failures()[0].reason.contains("externally"));
    let stale = s.failures()[0].id;
    assert!(s.restore_all().is_err());
    assert!(s.discard_failure(stale).is_err());
    s.discard_failure(s.failures()[0].id)?;
    assert!(s.failures().is_empty());
    assert_eq!(fs::read_to_string(&s.path)?, "[]");
    assert_eq!(ffi::active_scheme()?, active);
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn traces_are_independent_by_name() {
    let trace = |name: &str| {
        Entry::Monitor(
            ProcessId { pid: 1, created: 1 },
            name.into(),
            Change {
                previous: false,
                requested: true,
            },
        )
    };
    assert!(!trace("a").same_target(&trace("b")));
    assert!(trace("a").same_target(&trace("a")));
}

#[test]
fn writes_before_apply_and_undoes_in_reverse() -> NativeResult<()> {
    let dir = sandbox();
    let mut s = Session::open_at(dir.clone())?;
    let path = s.path.clone();
    for (i, entry) in [
        Entry::GameMode(Change {
            previous: -1,
            requested: 1,
        }),
        Entry::Timer(Change {
            previous: false,
            requested: true,
        }),
    ]
    .into_iter()
    .enumerate()
    {
        s.commit_entry(entry, |entry| {
            let saved: Vec<Entry> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(saved.len(), i + 1);
            assert_eq!(
                serde_json::to_value(&saved[i]).unwrap(),
                serde_json::to_value(entry).unwrap()
            );
            Ok(())
        })?;
    }
    let mut order = Vec::new();
    s.recover_from(0, |entry| {
        order.push(matches!(entry, Entry::Timer(_)));
        Ok(())
    });
    assert_eq!(order, [true, false]);
    assert_eq!(fs::read_to_string(path)?, "[]");
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn blocked_original_is_not_discardable() -> NativeResult<()> {
    let dir = sandbox();
    let mut s = Session::open_at(dir.clone())?;
    for _ in 0..2 {
        s.entries.push(Entry::Timer(Change {
            previous: false,
            requested: true,
        }));
    }
    s.save(&s.entries)?;
    s.recover_from(0, |_| Err("failed".into()));
    let older = s.failures()[1].id;
    assert!(!s.failures()[1].can_discard);
    assert!(s.discard_failure(older).is_err());
    s.discard_failure(s.failures()[0].id)?;
    assert_eq!(s.pending(), 1);
    s.restore_all()?;
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn trace_discard_retains_unverified_trace() -> NativeResult<()> {
    let dir = sandbox();
    let mut s = Session::open_at(dir.clone())?;
    s.entries.push(Entry::Monitor(
        ProcessId { pid: 1, created: 1 },
        "invalid".into(),
        Change {
            previous: false,
            requested: true,
        },
    ));
    s.save(&s.entries)?;
    s.recover();
    assert!(s
        .discard_failure(s.failures()[0].id)
        .unwrap_err()
        .to_string()
        .contains("still be running"));
    assert_eq!(s.pending(), 1);
    drop(s);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn readable_labels() {
    let id = ProcessId {
        pid: 45,
        created: 1,
    };
    let flag = || Change {
        previous: false,
        requested: true,
    };
    let entries = [
        Entry::Power(Change {
            previous: String::new(),
            requested: String::new(),
        }),
        Entry::Priority(
            id,
            Change {
                previous: 32,
                requested: 128,
            },
        ),
        Entry::Affinity(
            id,
            Change {
                previous: 3,
                requested: 1,
            },
        ),
        Entry::GameMode(Change {
            previous: 0,
            requested: 1,
        }),
        Entry::Timer(flag()),
        Entry::Monitor(id, String::new(), flag()),
    ];
    assert_eq!(
        entries.map(|e| e.label()),
        [
            "Power plan",
            "Process priority (PID 45)",
            "CPU affinity (PID 45)",
            "Windows Game Mode",
            "1 ms timer request",
            "Frame monitor (PID 45)"
        ]
    );
}

#[test]
fn duplicated_plan_resolves_by_friendly_name() -> NativeResult<()> {
    let guid = ffi::fresh_guid()?;
    let plan = PowerPlan::UltimatePerformance;
    let schemes = [ffi::Scheme {
        guid: guid.clone(),
        name: "Ultimate performance".into(),
    }];
    assert_eq!(plan.resolve(&schemes, "")?, guid);
    Entry::Power(Change {
        previous: ffi::fresh_guid()?,
        requested: guid,
    })
    .validate()?;
    Ok(())
}

#[test]
fn missing_plan_leaves_no_changes() -> NativeResult<()> {
    let dir = sandbox();
    let mut session = Session::open_at(dir.clone())?;
    let before = (ffi::active_scheme()?, ffi::timer_active()?);
    let err = session
        .apply_group_with_catalog(
            vec![
                ApprovedChange::Power(PowerPlan::UltimatePerformance),
                ApprovedChange::Timer1ms,
            ],
            &[],
        )
        .unwrap_err();
    assert!(err.is::<MissingPlan>());
    assert!(err.to_string().contains("Ultimate Performance"));
    assert_eq!(session.pending(), 0);
    assert_eq!(before, (ffi::active_scheme()?, ffi::timer_active()?));
    drop(session);
    fs::remove_dir_all(dir)?;
    Ok(())
}
