# Mozzie

Mozzie is a Windows 10/11 x64 project for measuring game performance and
applying reversible, user-approved tuning.

## Current status

Mozzie checks the foreground window every two seconds, even with Auto boost
off. A window covering its monitor for at least five seconds qualifies.
Fullscreen apps can also qualify. Use Not a game on Dashboard or Games to
exclude one, or edit the executable names in Settings. Games shows this
session's history. Switching windows keeps the same game tracked until exit.

Turn on Auto boost on Dashboard to review current values and choose global
settings. All changes start disabled. Approval applies to future detected
games until the profile changes. Stop boost restores changes and prevents
another automatic boost for that process. Turning the switch off restores
active tuning. Manual application asks about each change separately.

Detection and boost do not need ETW. For FPS, start frame monitoring on
Dashboard with administrator access. Benchmark records a 60-second baseline and
a second run after approval. Repeat the same scene for both captures.

Pending restores appear on the dashboard and in Journal. Retry all attempts
recovery in reverse order. Discard forgets a failed change after confirmation.
Older changes to that setting stay protected until the newer one is resolved.
Retry after discarding to process any remaining entries.

The dashboard shows no bottleneck verdict without matched CPU and GPU work
timings. The current live capture does not yet provide those paired timings.

## Build

Install Rust with rustup, Visual Studio 2022 Build Tools with the C++ desktop
workload and Windows SDK, and CMake 3.20 or newer. In PowerShell run

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
cargo +stable-x86_64-pc-windows-msvc build --release
```

See [BUILD.md](BUILD.md) for checks and the live ETW integration test.

## What Mozzie can and cannot do

The backend captures DXGI and Direct3D 9 Present events through ETW without
injecting code or accessing game memory. These events measure application
submissions. They cannot establish when a frame appeared on screen or how
long the GPU spent rendering it.

Tuning requests record previous values before applying changes. Mozzie
never requests Realtime priority or automatically closes applications.
Windows permissions can limit monitoring and tuning. Missing vendor
libraries can leave temperature and clock readings unavailable.

Performance depends on the hardware, game and workload. A setting can help,
have no effect or reduce performance. Only a measured comparison can show
what changed on a particular system.

Released under the [MIT license](LICENSE).
