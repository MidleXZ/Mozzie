# Mozzie

Target Windows 10/11 x64. Keep the egui shell in mozzie-app, policy and data in
mozzie-core, and C++17 interop behind typed cxx results in mozzie-native.
Follow [DESIGN.md](DESIGN.md) and run the checks in [BUILD.md](BUILD.md).

Report measured changes only. Use ETW for presents. Never inject, hook, access
game memory, modify game files, install drivers or interfere with anti-cheat.
Require consent and durable undo data before mutations. Restore in reverse
on exit, recovery and manual request. Never automatically close or suspend apps.
Keep elevation action-specific. No telemetry or automatic code downloads.
