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

The PowerShell session selects MSVC. The Phase 4 executable opens the egui
dashboard after attempting recovery. Profiles require explicit approval.

## Core behavior

The global settings, accepted settings, Auto boost switch and editable
ignore list live in %APPDATA%\Mozzie\profiles.toml. Old per-game settings
are never treated as consent. Unset options leave settings alone. Automatic
application requires an exact match with the saved approval. Manual edits
and manual application require explicit confirmation. Frame monitoring is
a separate action and is available only with an elevated Windows token.

Journal::open returns a usable session after individual restore failures.
Inspect failures() after opening or retrying. Present each reason to the
player. Discard only a selected failure ID with discard_failure after explicit
confirmation. Waiting entries cannot be discarded. A monitor must stop before
its record is removed. Failure to verify that leaves the record intact. Refresh the
list after retrying because IDs expire. An unreadable or malformed journal
or a lock conflict still prevents opening.

The rolling window covers 60 seconds on one swap chain. Its lows use 1000
divided by the mean milliseconds of the slowest 1% or 0.1% of intervals,
rounding the sample count up. Benchmark captures count submissions in a
60-second interval and reject loss. Start a separate capture after approval
and successful application. The comparison reports signed FPS differences.

Diagnosis uses a 15% timing margin, at least 95% utilization for a GPU
classification and below 90% for a CPU classification. These are heuristics.
With no matched CPU work and GPU busy samples, report an inconclusive result.

## Native boundary

Only Session::apply_approved can request tuning. Use the approved global profile
for automatic boost or obtain approval for each manual operation. The session holds an exclusive lock, snapshots
the previous value and syncs a replacement journal before each native write.
The pending stack lives at %APPDATA%\Mozzie\journal.json. Normal exit, an
explicit restore_all call and the next Session::open replay it in reverse.
Unresolved errors stay on disk. External edits are preserved. Process identity
includes the creation time. Missing or reused PIDs need no process rollback.
Profiles can request Normal, Above Normal and High. A previous Idle or Below
Normal class can be restored. Realtime is rejected in both directions.

Installed plans are matched by friendly name, ignoring ASCII case. Boost
records the actual source and destination GUIDs. A missing plan can be
skipped for one run after approval. Creating Ultimate Performance checks
Windows creation access, asks before running powercfg, and journals the
destination before duplication. Restore removes only the inactive copy
with its original name. Affinity is unavailable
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

## Fullscreen detection integration test

Build the fixtures above. Run on an interactive desktop and leave the
fixture in front until it hides. Click it immediately if Windows denies focus. This test only requests Mozzie's own 1 ms
timer after identifying the fixture. It checks detection with boost off,
automatic application, continued boost after focus loss, journal cleanup and restoration on exit.

```powershell
$previous = $env:APPDATA
try {
    $env:APPDATA = Join-Path $env:TEMP ("Mozzie-" + [guid]::NewGuid() + "\mozzie-auto-test")
    $env:MOZZIE_FULLSCREEN_FIXTURE = (Resolve-Path target/fixture/Release/fullscreen.exe).Path
    cargo test -p mozzie-app fullscreen_exit_restores -- --ignored --nocapture
} finally {
    $env:APPDATA = $previous
}
```
