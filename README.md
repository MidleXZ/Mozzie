# Mozzie

Mozzie is a Windows 10/11 x64 project for measuring game performance and
applying reversible, user-approved tuning.

## Current status

Phase 3 adds profile storage, background-app suggestions, frame statistics,
benchmark comparisons and diagnosis rules to the Windows backend. The
executable checks for pending changes, restores them when possible, prints
the native bridge version and exits. The desktop interface is planned for
Phase 4. No profile runs automatically.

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
