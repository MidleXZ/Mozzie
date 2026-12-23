#include "common.h"
#include <powrprof.h>
#include <mmsystem.h>
#include <objbase.h>
#include <mutex>
#include <shellapi.h>

namespace mozzie {
u32 bridge_version() { return 2; }

static rust::String guid_text(const GUID &guid) {
    wchar_t text[40]{};
    if (!StringFromGUID2(guid, text, 40))
        throw std::runtime_error("Invalid scheme GUID");
    return utf8(text);
}

rust::String active_scheme() {
    GUID *ptr = nullptr;
    check(PowerGetActiveScheme(nullptr, &ptr), "PowerGetActiveScheme");
    std::unique_ptr<GUID, decltype(&LocalFree)> guard(ptr, LocalFree);
    return guid_text(*ptr);
}

static std::wstring friendly_name(const GUID &guid) {
    DWORD bytes{};
    auto code = PowerReadFriendlyName(nullptr, &guid, nullptr, nullptr, nullptr, &bytes);
    if (code != ERROR_MORE_DATA)
        check(code, "PowerReadFriendlyName size");
    std::vector<wchar_t> name(bytes / sizeof(wchar_t) + 1);
    check(PowerReadFriendlyName(nullptr, &guid, nullptr, nullptr,
                                reinterpret_cast<BYTE *>(name.data()), &bytes),
          "PowerReadFriendlyName");
    return name.data();
}

rust::Vec<Scheme> installed_schemes() {
    rust::Vec<Scheme> result;
    for (ULONG i = 0;; ++i) {
        GUID guid{};
        DWORD size = sizeof(guid);
        auto code = PowerEnumerate(nullptr, nullptr, nullptr, ACCESS_SCHEME, i,
                                   reinterpret_cast<BYTE *>(&guid), &size);
        if (code == ERROR_NO_MORE_ITEMS)
            return result;
        check(code, "PowerEnumerate");
        result.push_back(Scheme{guid_text(guid), utf8(friendly_name(guid).c_str())});
    }
}

static GUID parse_scheme(rust::Str next) {
    GUID guid{};
    auto text = wide(next);
    if (text.size() != 38 || text.front() != L'{' || FAILED(CLSIDFromString(text.c_str(), &guid)) ||
        guid_text(guid) != rust::String(next.data(), next.size()))
        throw std::runtime_error("Invalid scheme GUID");
    return guid;
}

bool can_create_scheme() {
    auto status = PowerSettingAccessCheckEx(ACCESS_CREATE_SCHEME, nullptr, KEY_WRITE);
    if (status == ERROR_ACCESS_DENIED && !elevated())
        return false;
    check(status, "Check power plan creation access");
    return true;
}

rust::String fresh_guid() {
    GUID id{};
    if (FAILED(CoCreateGuid(&id)))
        throw std::runtime_error("Cannot allocate power plan ID");
    return guid_text(id);
}

void duplicate_ultimate(rust::Str destination, bool elevate) {
    parse_scheme(destination);
    wchar_t directory[MAX_PATH]{};
    auto length = GetSystemDirectoryW(directory, MAX_PATH);
    if (!length || length >= MAX_PATH)
        fail("GetSystemDirectory");
    auto exe = std::wstring(directory) + L"\\powercfg.exe";
    // This is the source template only. Installed plans have their own IDs.
    auto args = L"/duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61 " +
                wide(destination).substr(1, 36);
    SHELLEXECUTEINFOW info{};
    info.cbSize = sizeof(info);
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = elevate ? L"runas" : L"open";
    info.lpFile = exe.c_str();
    info.lpParameters = args.c_str();
    info.nShow = SW_HIDE;
    if (!ShellExecuteExW(&info))
        fail("Launch powercfg");
    Handle child(info.hProcess, CloseHandle);
    DWORD code{};
    if (WaitForSingleObject(child.get(), INFINITE) != WAIT_OBJECT_0 ||
        !GetExitCodeProcess(child.get(), &code))
        fail("Wait for powercfg");
    check(code, "powercfg /duplicatescheme");
}

void delete_created_scheme(rust::Str destination) {
    auto id = parse_scheme(destination);
    auto text = guid_text(id);
    for (const auto &scheme : installed_schemes()) {
        if (scheme.guid != text)
            continue;
        if (active_scheme() == text || _wcsicmp(friendly_name(id).c_str(), L"Ultimate Performance"))
            throw std::runtime_error("Created plan is active or renamed. Removal skipped.");
        check(PowerDeleteScheme(nullptr, &id), "Remove created power plan");
        return;
    }
}

void change_scheme(rust::Str old, rust::Str next) {
    auto guid = parse_scheme(next);
    expect(active_scheme() == rust::String(old.data(), old.size()));
    check(PowerSetActiveScheme(nullptr, &guid), "PowerSetActiveScheme");
}

static u32 read_priority(HANDLE h) {
    auto value = GetPriorityClass(h);
    if (!value)
        fail("GetPriorityClass");
    return value;
}
u32 priority(ProcessId id) { return read_priority(process(id).get()); }

void change_priority(ProcessId id, u32 old, u32 next) {
    switch (next) {
    case NORMAL_PRIORITY_CLASS:
    case ABOVE_NORMAL_PRIORITY_CLASS:
    case HIGH_PRIORITY_CLASS:
    case BELOW_NORMAL_PRIORITY_CLASS:
    case IDLE_PRIORITY_CLASS:
        break;
    default:
        throw std::runtime_error("Unsupported priority class");
    }
    auto h = process(id, PROCESS_SET_INFORMATION);
    expect(read_priority(h.get()) == old);
    if (!SetPriorityClass(h.get(), next))
        fail("SetPriorityClass");
}

static u64 read_mask(HANDLE h) {
    if (GetActiveProcessorGroupCount() != 1)
        throw std::runtime_error("Affinity unavailable across multiple processor groups");
    DWORD_PTR mask, system;
    if (!GetProcessAffinityMask(h, &mask, &system))
        fail("GetProcessAffinityMask");
    return mask;
}
u64 affinity(ProcessId id) { return read_mask(process(id).get()); }

u64 physical_mask(ProcessId id) {
    auto allowed = affinity(id);
    DWORD size = 0;
    if (GetLogicalProcessorInformationEx(RelationProcessorCore, nullptr, &size) ||
        GetLastError() != ERROR_INSUFFICIENT_BUFFER)
        fail("CPU topology size");
    std::vector<BYTE> data(size);
    auto p = reinterpret_cast<PSYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(data.data());
    if (!GetLogicalProcessorInformationEx(RelationProcessorCore, p, &size))
        fail("CPU topology");
    u64 mask = 0;
    for (DWORD offset = 0; offset < size; offset += p->Size) {
        p = reinterpret_cast<PSYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(data.data() + offset);
        if (!p->Size || p->Size > size - offset || p->Processor.GroupCount != 1)
            throw std::runtime_error("Unsupported CPU topology");
        auto bits = allowed & p->Processor.GroupMask[0].Mask;
        mask |= bits & (~bits + 1);
    }
    if (!mask)
        throw std::runtime_error("No available physical cores");
    return mask;
}
void change_affinity(ProcessId id, u64 old, u64 next) {
    auto h = process(id, PROCESS_SET_INFORMATION);
    expect(read_mask(h.get()) == old);
    if (!next)
        throw std::runtime_error("Empty affinity mask");
    if (!SetProcessAffinityMask(h.get(), next))
        fail("SetProcessAffinityMask");
}

constexpr auto game_key = L"Software\\Microsoft\\GameBar";
constexpr auto game_value = L"AutoGameModeEnabled";

i32 game_mode() {
    DWORD value{}, size = sizeof(value);
    auto result = RegGetValueW(HKEY_CURRENT_USER, game_key, game_value, RRF_RT_REG_DWORD, nullptr,
                               &value, &size);
    if (result == ERROR_FILE_NOT_FOUND)
        return -1;
    check(result, "Read Game Mode");
    if (value > 1)
        throw std::runtime_error("Unexpected Game Mode value");
    return static_cast<i32>(value);
}

void change_game_mode(i32 old, i32 next) {
    HKEY key;
    check(RegOpenKeyExW(HKEY_CURRENT_USER, game_key, 0, KEY_SET_VALUE, &key),
          "Open Game Bar settings");
    std::unique_ptr<std::remove_pointer_t<HKEY>, decltype(&RegCloseKey)> guard(key, RegCloseKey);
    expect(game_mode() == old);
    if (next == -1)
        check(RegDeleteValueW(key, game_value), "Restore absent Game Mode value");
    else if (next == 0 || next == 1)
        check(RegSetValueExW(key, game_value, 0, REG_DWORD, reinterpret_cast<BYTE *>(&next),
                             sizeof(next)),
              "Set Game Mode");
    else
        throw std::runtime_error("Invalid Game Mode setting");
}

static std::mutex timer_lock;
static bool timer_requested = false;
bool timer_active() {
    std::lock_guard lock(timer_lock);
    return timer_requested;
}
void change_timer(bool old, bool next) {
    std::lock_guard lock(timer_lock);
    expect(timer_requested == old);
    if (old == next)
        return;
    auto code = next ? timeBeginPeriod(1) : timeEndPeriod(1);
    if (code != TIMERR_NOERROR)
        fail(next ? "timeBeginPeriod" : "timeEndPeriod", code);
    timer_requested = next;
}
} // namespace mozzie
