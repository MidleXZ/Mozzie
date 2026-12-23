use super::*;

#[test]
fn queries_current_process_and_hardware() -> NativeResult<()> {
    assert_eq!(bridge_version()?, 2);
    let id = identify(std::process::id())?;
    assert!(processes()?.iter().any(|p| p.id == id));
    assert!(cpu_sample()?.frequency > 0);
    let active = active_scheme()?;
    assert!(installed_schemes()?
        .iter()
        .any(|p| p.guid == active && !p.name.is_empty()));
    assert!(matches!(game_mode()?, -1..=1));
    assert_ne!(priority(id)?, 0);
    if let Ok(mask) = affinity(id) {
        let physical = physical_mask(id)?;
        assert_ne!(physical, 0);
        assert_eq!(physical & mask, physical);
    }
    for a in adapters()? {
        eprintln!("{} (DXGI)", a.name);
    }
    Ok(())
}

#[test]
fn refuses_realtime_and_reused_pids() -> NativeResult<()> {
    let mut id = identify(std::process::id())?;
    assert!(ffi::change_priority(id, 0, 0x100)
        .unwrap_err()
        .what()
        .contains("Unsupported"));
    id.created ^= 1;
    assert!(!ffi::same_process(id)?);
    assert!(priority(id).is_err());
    assert!(affinity(id).is_err());
    Ok(())
}

#[test]
fn optional_counters_do_not_require_vendor_sdks() {
    for result in [amd_readings(0), nvidia_readings(0)] {
        eprintln!("Vendor query: {result:?}");
        if let Ok(reading) = result {
            assert!((-1..=100).contains(&reading.utilization));
        }
    }
    eprintln!("Engine query: {:?}", gpu_engines(0).map(|v| v.len()));
}
