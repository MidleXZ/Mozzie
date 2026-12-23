#include "common.h"
#include <objbase.h>
#include <evntrace.h>
#include <evntcons.h>
#include <array>
#include <atomic>
#include <mutex>
#include <thread>

namespace mozzie {
namespace {
constexpr GUID dxgi{0xca11c036, 0x0102, 0x4a2d, {0xa6, 0xad, 0xf0, 0x3c, 0xfe, 0xd5, 0xd3, 0xc9}};
constexpr GUID d3d9{0x783aca0a, 0x790e, 0x4d7f, {0x84, 0x51, 0xaa, 0x85, 0x05, 0x11, 0xc6, 0xb9}};
constexpr wchar_t prefix[] = L"Mozzie-Present-";

struct Properties {
    EVENT_TRACE_PROPERTIES p{};
    wchar_t logger[128]{}, file[1024]{};
    explicit Properties(const std::wstring &name) {
        if (name.size() != wcslen(prefix) + 38 || name.rfind(prefix, 0) != 0 ||
            name[wcslen(prefix)] != L'{' || name.back() != L'}' ||
            FAILED(CLSIDFromString(name.c_str() + wcslen(prefix), &p.Wnode.Guid)))
            throw std::runtime_error("Invalid Mozzie trace name");
        p.Wnode.BufferSize = sizeof(*this);
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 1;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.LoggerNameOffset = offsetof(Properties, logger);
        p.BufferSize = 32;
        p.MinimumBuffers = 4;
        p.MaximumBuffers = 32;
        p.FlushTimer = 1;
    }
};

bool exists(const std::wstring &name) {
    Properties props(name);
    auto guid = props.p.Wnode.Guid;
    auto code = ControlTraceW(0, name.c_str(), &props.p, EVENT_TRACE_CONTROL_QUERY);
    if (code == ERROR_WMI_INSTANCE_NOT_FOUND)
        return false;
    check(code, "Query Present ETW session");
    expect(IsEqualGUID(guid, props.p.Wnode.Guid));
    return true;
}

struct Pending {
    Present frame{};
    bool legacy{};
};
struct Trace {
    std::wstring name;
    Handle target;
    u32 pid;
    TRACEHANDLE session{};
    TRACEHANDLE consumer = INVALID_PROCESSTRACE_HANDLE;
    std::thread worker;
    std::atomic<ULONG> status{ERROR_IO_PENDING};
    std::array<Pending, 256> pending{};
    std::mutex lock;
    std::array<Present, 8192> frames{};
    size_t count{};
    u64 dropped{};

    Trace(ProcessId id, std::wstring n)
        : name(std::move(n)), target(process(id, SYNCHRONIZE)), pid(id.pid) {}

    static void WINAPI event(EVENT_RECORD *record) noexcept {
        auto &self = *static_cast<Trace *>(record->UserContext);
        const auto &h = record->EventHeader;
        if (h.ProcessId != self.pid)
            return;
        bool legacy = IsEqualGUID(h.ProviderId, d3d9);
        if (!legacy && !IsEqualGUID(h.ProviderId, dxgi))
            return;
        auto id = h.EventDescriptor.Id;
        bool start = legacy ? id == 1 : id == 42 || id == 55;
        bool stop = legacy ? id == 2 : id == 43 || id == 56;
        if ((!start && !stop) || !record->UserData)
            return;
        auto &slot = self.pending[(h.ThreadId >> 2) % self.pending.size()];
        auto time = static_cast<u64>(h.TimeStamp.QuadPart);
        if (start) {
            if (slot.frame.start_ticks) {
                std::lock_guard guard(self.lock);
                ++self.dropped;
            }
            slot = {};
            size_t width = (h.Flags & EVENT_HEADER_FLAG_32_BIT_HEADER) ? 4 : 8;
            if (record->UserDataLength < width + 4)
                return;
            u32 flags{};
            memcpy(&flags, static_cast<BYTE *>(record->UserData) + width, 4);
            if (!legacy && (flags & 1))
                return; // DXGI_PRESENT_TEST
            memcpy(&slot.frame.swap_chain, record->UserData, width);
            slot.frame.start_ticks = time;
            slot.frame.thread = h.ThreadId;
            slot.legacy = legacy;
        } else if (slot.frame.thread == h.ThreadId && slot.legacy == legacy &&
                   slot.frame.start_ticks) {
            auto frame = slot.frame;
            slot = {};
            if (record->UserDataLength < 4 || time < frame.start_ticks)
                return;
            HRESULT result;
            memcpy(&result, record->UserData, 4);
            if (result != S_OK)
                return;
            frame.end_ticks = time;
            std::lock_guard guard(self.lock);
            if (self.count < self.frames.size())
                self.frames[self.count++] = frame;
            else
                ++self.dropped;
        }
    }

    void start() {
        Properties props(name);
        TRACEHANDLE started{};
        check(StartTraceW(&started, name.c_str(), &props.p), "Start Present ETW session");
        session = started;
        ENABLE_TRACE_PARAMETERS params{};
        params.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
        EVENT_FILTER_DESCRIPTOR filter{reinterpret_cast<ULONGLONG>(&pid), sizeof(pid),
                                       EVENT_FILTER_TYPE_PID};
        params.EnableFilterDesc = &filter;
        params.FilterDescCount = 1;
        for (auto provider : {dxgi, d3d9})
            check(EnableTraceEx2(session, &provider, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                                 TRACE_LEVEL_VERBOSE, 0, 0, 5000, &params),
                  "Enable Present ETW provider");
        EVENT_TRACE_LOGFILEW log{};
        log.LoggerName = name.data();
        log.ProcessTraceMode = PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_REAL_TIME |
                               PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Context = this;
        log.EventRecordCallback = event;
        consumer = OpenTraceW(&log);
        if (consumer == INVALID_PROCESSTRACE_HANDLE)
            fail("Open Present ETW consumer");
        worker = std::thread([this] { status = ProcessTrace(&consumer, 1, nullptr, nullptr); });
    }

    ULONG close() {
        ULONG rc = ERROR_SUCCESS;
        if (session) {
            Properties props(name);
            rc = ControlTraceW(session, nullptr, &props.p, EVENT_TRACE_CONTROL_STOP);
            if (rc == ERROR_WMI_INSTANCE_NOT_FOUND)
                rc = ERROR_SUCCESS;
            session = 0;
        }
        if (consumer != INVALID_PROCESSTRACE_HANDLE) {
            CloseTrace(consumer);
            if (worker.joinable())
                worker.join();
            consumer = INVALID_PROCESSTRACE_HANDLE;
        }
        return rc;
    }
    ~Trace() { close(); }
};
std::mutex control;
std::unique_ptr<Trace> active;
} // namespace

rust::String trace_name() {
    GUID id;
    if (FAILED(CoCreateGuid(&id)))
        throw std::runtime_error("Could not allocate ETW session ID");
    wchar_t guid[40]{};
    StringFromGUID2(id, guid, 40);
    return utf8((std::wstring(prefix) + guid).c_str());
}
bool trace_active(rust::Str name) {
    std::lock_guard guard(control);
    auto n = wide(name);
    return (active && active->name == n) || exists(n);
}
void start_trace(ProcessId id, rust::Str name) {
    std::lock_guard guard(control);
    if (active)
        throw std::runtime_error("A Present trace is already running");
    auto trace = std::make_unique<Trace>(id, wide(name));
    trace->start();
    active = std::move(trace);
}
void stop_trace(rust::Str name) {
    std::lock_guard guard(control);
    auto n = wide(name);
    if (active && active->name == n) {
        auto rc = active->close();
        active.reset();
        check(rc, "Stop Present ETW session");
    } else if (exists(n)) {
        Properties props(n);
        check(ControlTraceW(0, n.c_str(), &props.p, EVENT_TRACE_CONTROL_STOP),
              "Recover Present ETW session");
    }
}
FrameBatch poll_frames() {
    std::lock_guard guard(control);
    if (!active)
        throw std::runtime_error("No active Present trace");
    auto &t = *active;
    if (WaitForSingleObject(t.target.get(), 0) != WAIT_TIMEOUT)
        throw std::runtime_error("Process exited");
    auto rc = t.status.load();
    if (rc != ERROR_IO_PENDING)
        fail("Present ETW consumer ended", rc);
    Properties props(t.name);
    check(ControlTraceW(t.session, nullptr, &props.p, EVENT_TRACE_CONTROL_QUERY),
          "Read ETW loss counters");
    FrameBatch batch{};
    batch.frequency = frequency();
    std::lock_guard lock(t.lock);
    batch.frames.reserve(t.count);
    for (size_t i = 0; i < t.count; ++i)
        batch.frames.push_back(t.frames[i]);
    batch.dropped = t.dropped + props.p.EventsLost + props.p.RealTimeBuffersLost;
    t.count = 0;
    return batch;
}
} // namespace mozzie
