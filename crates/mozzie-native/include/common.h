#pragma once
#include "mozzie-native/src/lib.rs.h"
#include <windows.h>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace mozzie {
using u32 = std::uint32_t;
using u64 = std::uint64_t;
using i32 = std::int32_t;
using Handle = std::unique_ptr<void, decltype(&CloseHandle)>;

[[noreturn]] inline void fail(const char *op, DWORD code = GetLastError()) {
    std::string msg = std::string(op) + " failed (Windows " + std::to_string(code) + ")";
    if (code == ERROR_ACCESS_DENIED || code == ERROR_PRIVILEGE_NOT_HELD)
        msg += ": access denied. This operation may require administrator rights or be blocked by "
               "policy or process protection.";
    throw std::runtime_error(msg);
}
inline void check(DWORD code, const char *op) {
    if (code != ERROR_SUCCESS)
        fail(op, code);
}
inline u64 ticks(FILETIME t) { return (u64(t.dwHighDateTime) << 32) | t.dwLowDateTime; }
inline rust::String utf8(const wchar_t *s) {
    return rust::String::lossy(reinterpret_cast<const char16_t *>(s), wcslen(s));
}
inline std::wstring wide(rust::Str s) { return std::wstring(s.begin(), s.end()); }
inline void expect(bool ok) {
    if (!ok)
        throw std::runtime_error("Setting changed since snapshot. Refusing to overwrite it.");
}
inline Handle process(ProcessId id, DWORD access = 0) {
    Handle h(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | access, FALSE, id.pid), CloseHandle);
    if (!h) {
        auto code = GetLastError();
        if (code == ERROR_INVALID_PARAMETER)
            throw std::runtime_error("Process exited");
        fail("OpenProcess", code);
    }
    FILETIME c, e, k, u;
    if (!GetProcessTimes(h.get(), &c, &e, &k, &u))
        fail("GetProcessTimes");
    if (id.created == 0 || ticks(c) != id.created)
        throw std::runtime_error("Process exited");
    return h;
}
inline u64 frequency() {
    LARGE_INTEGER f;
    if (!QueryPerformanceFrequency(&f))
        fail("QueryPerformanceFrequency");
    return f.QuadPart;
}
} // namespace mozzie
