#include "common.h"
#include <tlhelp32.h>
#include <psapi.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include <pdh.h>
#include <pdhmsg.h>
#include <mutex>

namespace mozzie {
namespace {
struct CloseTarget {
    DWORD pid;
    HWND window;
};
BOOL CALLBACK find_window(HWND window, LPARAM context) noexcept {
    auto &target = *reinterpret_cast<CloseTarget *>(context);
    DWORD pid{};
    GetWindowThreadProcessId(window, &pid);
    if (pid == target.pid && IsWindowVisible(window) && !GetWindow(window, GW_OWNER)) {
        target.window = window;
        return FALSE;
    }
    return TRUE;
}
}

// Only invoked after a separate confirmation for this exact process.
void request_window_close(ProcessId id) {
    auto handle = process(id, SYNCHRONIZE);
    CloseTarget target{id.pid, nullptr};
    EnumWindows(find_window, reinterpret_cast<LPARAM>(&target));
    DWORD pid{};
    if (!target.window || !GetWindowThreadProcessId(target.window, &pid) ||
        pid != id.pid || WaitForSingleObject(handle.get(), 0) != WAIT_TIMEOUT)
        throw std::runtime_error("No visible window for the selected app");
    if (!PostMessageW(target.window, WM_CLOSE, 0, 0))
        fail("Request window close");
}

bool same_process(ProcessId id) {
    Handle h(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, id.pid), CloseHandle);
    if (!h) {
        auto code = GetLastError();
        if (code == ERROR_INVALID_PARAMETER)
            return false;
        fail("Check process identity", code);
    }
    FILETIME c, e, k, u;
    if (!GetProcessTimes(h.get(), &c, &e, &k, &u))
        fail("GetProcessTimes");
    const auto state = WaitForSingleObject(h.get(), 0);
    if (state == WAIT_FAILED)
        fail("Check process exit");
    return state == WAIT_TIMEOUT && ticks(c) == id.created;
}

ProcessId identify(u32 pid) {
    Handle h(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid), CloseHandle);
    if (!h)
        fail("OpenProcess for identity");
    FILETIME c, e, k, u;
    if (!GetProcessTimes(h.get(), &c, &e, &k, &u))
        fail("GetProcessTimes");
    return {pid, ticks(c)};
}

bool elevated() {
    HANDLE raw{};
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw))
        fail("OpenProcessToken");
    Handle token(raw, CloseHandle);
    TOKEN_ELEVATION elevation{};
    DWORD size{};
    if (!GetTokenInformation(token.get(), TokenElevation, &elevation, sizeof(elevation), &size))
        fail("TokenElevation");
    return elevation.TokenIsElevated != 0;
}

ForegroundGame foreground_game() {
    auto window = GetForegroundWindow();
    if (!window || IsIconic(window)) return {};
    RECT bounds{};
    MONITORINFO monitor{};
    monitor.cbSize = sizeof(monitor);
    if (!GetWindowRect(window, &bounds)) fail("GetWindowRect");
    if (!GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONULL), &monitor))
        fail("GetMonitorInfo");
    if (bounds.left > monitor.rcMonitor.left || bounds.top > monitor.rcMonitor.top ||
        bounds.right < monitor.rcMonitor.right || bounds.bottom < monitor.rcMonitor.bottom) return {};
    DWORD pid{};
    GetWindowThreadProcessId(window, &pid);
    if (!pid || pid == GetCurrentProcessId()) return {};
    auto id = identify(pid);
    auto handle = process(id);
    std::vector<wchar_t> path(32768);
    DWORD length = static_cast<DWORD>(path.size());
    if (!QueryFullProcessImageNameW(handle.get(), 0, path.data(), &length))
        fail("QueryFullProcessImageName");
    const auto slash = wcsrchr(path.data(), L'\\');
    DWORD owner{};
    if (GetForegroundWindow() != window || !GetWindowThreadProcessId(window, &owner) ||
        owner != pid || !same_process(id))
        return {};
    return {id, utf8(slash ? slash + 1 : path.data())};
}

rust::Vec<ProcessInfo> processes() {
    rust::Vec<ProcessInfo> result;
    auto snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE)
        fail("Process snapshot");
    Handle guard(snapshot, CloseHandle);
    PROCESSENTRY32W item{};
    item.dwSize = sizeof(item);
    if (!Process32FirstW(snapshot, &item))
        fail("Process32First");
    do {
        Handle h(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, item.th32ProcessID),
                 CloseHandle);
        if (!h)
            continue;
        FILETIME c, e, k, u;
        PROCESS_MEMORY_COUNTERS mem{};
        if (!GetProcessTimes(h.get(), &c, &e, &k, &u) ||
            !GetProcessMemoryInfo(h.get(), &mem, sizeof(mem)))
            continue;
        result.push_back(ProcessInfo{{item.th32ProcessID, ticks(c)},
                                     utf8(item.szExeFile),
                                     ticks(k) + ticks(u),
                                     mem.WorkingSetSize});
    } while (Process32NextW(snapshot, &item));
    if (GetLastError() != ERROR_NO_MORE_FILES)
        fail("Process32Next");
    return result;
}

CpuSample cpu_sample() {
    FILETIME i, k, u;
    LARGE_INTEGER now;
    if (!GetSystemTimes(&i, &k, &u))
        fail("GetSystemTimes");
    if (!QueryPerformanceCounter(&now))
        fail("QueryPerformanceCounter");
    return {ticks(i), ticks(k), ticks(u), frequency(), static_cast<u64>(now.QuadPart)};
}

rust::Vec<Adapter> adapters() {
    using Microsoft::WRL::ComPtr;
    ComPtr<IDXGIFactory1> factory;
    auto hr = CreateDXGIFactory1(IID_PPV_ARGS(&factory));
    if (FAILED(hr))
        fail("CreateDXGIFactory1", hr);
    rust::Vec<Adapter> result;
    for (UINT i = 0;; ++i) {
        ComPtr<IDXGIAdapter1> adapter;
        hr = factory->EnumAdapters1(i, &adapter);
        if (hr == DXGI_ERROR_NOT_FOUND)
            return result;
        if (FAILED(hr))
            fail("EnumAdapters1", hr);
        DXGI_ADAPTER_DESC1 d{};
        hr = adapter->GetDesc1(&d);
        if (FAILED(hr))
            fail("GetDesc1", hr);
        if (d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)
            continue;
        auto luid = (u64(d.AdapterLuid.HighPart) << 32) | d.AdapterLuid.LowPart;
        result.push_back(
            Adapter{utf8(d.Description), luid, d.VendorId, d.DeviceId, d.DedicatedVideoMemory});
    }
}

struct EngineQuery {
    PDH_HQUERY query{};
    PDH_HCOUNTER counter{};
    std::mutex lock;
    EngineQuery() {
        check(PdhOpenQueryW(nullptr, 0, &query), "Open GPU counters");
        auto rc = PdhAddEnglishCounterW(query, L"\\GPU Engine(*)\\Running Time", 0, &counter);
        if (rc) {
            PdhCloseQuery(query);
            fail("GPU running time unavailable", rc);
        }
    }
    ~EngineQuery() { PdhCloseQuery(query); }
};

rust::Vec<GpuEngine> gpu_engines(u32 pid) {
    static EngineQuery q;
    std::lock_guard lock(q.lock);
    check(PdhCollectQueryData(q.query), "Collect GPU counters");
    rust::Vec<GpuEngine> result;
    auto prefix = L"pid_" + std::to_wstring(pid) + L"_";
    DWORD size = 0, count = 0;
    std::vector<BYTE> data;
    for (;;) {
        auto items = reinterpret_cast<PDH_RAW_COUNTER_ITEM_W *>(data.data());
        auto code = PdhGetRawCounterArrayW(q.counter, &size, &count, items);
        if (code == PDH_MORE_DATA && size > data.size()) {
            data.resize(size);
            continue;
        }
        check(code, "Read GPU engine counters");
        for (DWORD i = 0; i < count; ++i) {
            const auto &raw = items[i].RawValue;
            if ((raw.CStatus != PDH_CSTATUS_VALID_DATA && raw.CStatus != PDH_CSTATUS_NEW_DATA) ||
                raw.FirstValue < 0)
                continue;
            if (pid && wcsncmp(items[i].szName, prefix.c_str(), prefix.size()))
                continue;
            result.push_back(GpuEngine{utf8(items[i].szName), static_cast<u64>(raw.FirstValue),
                                       ticks(raw.TimeStamp)});
        }
        return result;
    }
}

class Library {
    HMODULE dll;

  public:
    std::mutex lock;
    explicit Library(const wchar_t *file)
        : dll(LoadLibraryExW(file, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32)) {
        if (!dll)
            fail("Load vendor SDK", GetLastError());
    }
    ~Library() { FreeLibrary(dll); }
    template <class F> F symbol(const char *name) {
        auto address = GetProcAddress(dll, name);
        if (!address)
            fail(name);
        F f;
        static_assert(sizeof(f) == sizeof(address));
        memcpy(&f, &address, sizeof(f));
        return f;
    }
    bool has(const char *name) const { return GetProcAddress(dll, name) != nullptr; }
};

struct Nvml : Library {
    using Action = int (*)();
    Action shutdown = symbol<Action>("nvmlShutdown");
    Nvml() : Library(L"nvml.dll") {
        if (symbol<Action>("nvmlInit_v2")())
            throw std::runtime_error("NVML initialization failed");
    }
    ~Nvml() { shutdown(); }
};

Sensor nvidia_readings(u32 index) {
    static Nvml api;
    std::lock_guard lock(api.lock);
    void *device{};
    if (api.symbol<int (*)(unsigned, void **)>("nvmlDeviceGetHandleByIndex_v2")(index, &device))
        throw std::runtime_error("NVML device unavailable");
    struct Usage {
        unsigned gpu, memory;
    } usage{};
    using Read = int (*)(void *, unsigned, unsigned *);
    Sensor s{-1, -1, -1};
    unsigned n{};
    if (!api.symbol<int (*)(void *, Usage *)>("nvmlDeviceGetUtilizationRates")(device, &usage))
        s.utilization = static_cast<int>(usage.gpu);
    if (!api.symbol<Read>("nvmlDeviceGetTemperature")(device, 0, &n))
        s.temperature_c = static_cast<int>(n);
    if (!api.symbol<Read>("nvmlDeviceGetClockInfo")(device, 0, &n))
        s.clock_mhz = static_cast<int>(n);
    return s;
}

static void *__stdcall allocate(int bytes) noexcept {
    return bytes > 0 ? std::malloc(static_cast<size_t>(bytes)) : nullptr;
}
struct Adl : Library {
    void *context{};
    using Create = int (*)(decltype(&allocate), int, void **);
    using Destroy = int (*)(void *);
    Destroy destroy = symbol<Destroy>("ADL2_Main_Control_Destroy");
    Adl() : Library(L"atiadlxx.dll") {
        if (symbol<Create>("ADL2_Main_Control_Create")(allocate, 1, &context))
            throw std::runtime_error("AMD ADL initialization failed");
    }
    ~Adl() { destroy(context); }
};
Sensor amd_readings(u32 index) {
    static Adl api;
    std::lock_guard lock(api.lock);
    if (index > INT_MAX)
        throw std::runtime_error("Invalid AMD adapter index");
    int id = static_cast<int>(index);
    // AMD ADL PMLog sensor IDs from adl_defines.h.
    struct Metric {
        int supported, value;
    };
    struct Metrics {
        int size;
        Metric sensors[256];
    };
    using Query = int (*)(void *, int, Metrics *);
    constexpr auto query = "ADL2_New_QueryPMLogData_Get";
    Metrics metrics{};
    metrics.size = sizeof(metrics);
    if (api.has(query) && !api.symbol<Query>(query)(api.context, id, &metrics)) {
        auto get = [&](int i) {
            return metrics.sensors[i].supported ? metrics.sensors[i].value : -1;
        };
        if (get(19) >= 0 || get(8) >= 0 || get(1) >= 0)
            return Sensor{get(19), get(8), get(1)};
    }
    struct Activity {
        int size, engine, memory, voltage, load, level, bus, lanes, maximum, reserved;
    };
    struct Temperature {
        int size, milli_c;
    };
    Activity a{};
    a.size = sizeof(a);
    Temperature t{sizeof(t), 0};
    Sensor s{-1, -1, -1};
    using Read = int (*)(void *, int, Activity *);
    using Temp = int (*)(void *, int, int, Temperature *);
    if (!api.symbol<Read>("ADL2_Overdrive5_CurrentActivity_Get")(api.context, id, &a)) {
        if (a.load >= 0 && a.load <= 100)
            s.utilization = a.load;
        if (a.engine > 0)
            s.clock_mhz = a.engine / 100;
    }
    if (!api.symbol<Temp>("ADL2_Overdrive5_Temperature_Get")(api.context, id, 0, &t))
        s.temperature_c = t.milli_c / 1000;
    return s;
}
} // namespace mozzie
