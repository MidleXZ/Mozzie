# Windows x64 build

Install Rust through rustup, Visual Studio 2022 Build Tools with Desktop
development with C++ and the Windows SDK, and CMake 3.20 or newer on PATH.
From the workspace root run

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc --component rustfmt --component clippy
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo build --release
.\target\release\mozzie.exe
```

The PowerShell session selects MSVC. The Phase 2 executable recovers pending
changes, reports the bridge version and exits. It does not apply a profile.

## Native boundary

Only Session::apply_approved can request tuning. Obtain approval for each
operation before calling it. The session holds an exclusive lock, snapshots
the previous value and syncs a replacement journal before each native write.
The pending stack lives at %APPDATA%\Mozzie\journal.json. Normal exit, an
explicit restore_all call and the next Session::open replay it in reverse.
Unresolved errors stay on disk. External edits are preserved. Process identity
includes the creation time. Missing or reused PIDs need no process rollback.
Profiles can request Normal, Above Normal and High. A previous Idle or Below
Normal class can be restored. Realtime is rejected in both directions.

Only installed scheme GUIDs are selectable. A duplicated Ultimate plan with
a custom GUID is not inferred from its display name. Affinity is unavailable
on multi-group systems. Game Mode uses the existing current-user GameBar key
and restores an absent value by deleting only that value. Windows may ignore
this preference. The timer flag tracks Mozzie's own 1 ms request, not global
timer precision. Windows releases that request on process exit.

No startup elevation or automatic retry occurs. An access failure names the
operation and Windows error. ETW may require Performance Log Users membership
or administrator permission. Protected processes and policy can still deny
access. Leave the affected feature unavailable on denial. No process is
closed or suspended. The shell has no elevation prompt in this phase.

DXGI and D3D9 Present calls produce QPC timestamps grouped by swap chain.
Only successful calls are counted. Test Presents are excluded. These events
describe application submissions, not confirmed display times or GPU render
durations. Treat any increase in the cumulative loss counter as a gap.
Use kernel plus user time for total CPU ticks and subtract idle for busy time.
GPU engine counters are cumulative 100 ns values per instance. Compare the
same instance across samples. Concurrent engines can overlap. Do not add
their durations to infer per-frame GPU work.

NVIDIA NVML and AMD ADL load only from System32 and use vendor-specific
indices, independent of DXGI enumeration order. A sensor value of -1 means
unavailable. Use Windows GPU Engine counters for activity when vendor reads
fail and leave unsupported temperatures and clocks blank.

## Live ETW integration test

The opt-in fixture uses a hidden Direct3D 11 software swap chain. It emits
30 real and 30 test Presents. The test uses its own temporary journal and
checks session cleanup. Run from PowerShell in the workspace root.

```powershell
cmake -S tests -B target/fixture -G "Visual Studio 17 2022" -A x64
cmake --build target/fixture --config Release
$env:MOZZIE_FIXTURE = (Resolve-Path target/fixture/Release/present.exe).Path
cargo test -p mozzie-native live_trace -- --ignored --nocapture
```
