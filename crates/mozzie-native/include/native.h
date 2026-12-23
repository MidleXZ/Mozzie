#pragma once
#include "rust/cxx.h"
#include <cstdint>

namespace mozzie {
struct Scheme;
struct ProcessId;
struct ForegroundGame;
struct ProcessInfo;
struct CpuSample;
struct Adapter;
struct Sensor;
struct GpuEngine;
struct Present;
struct FrameBatch;

std::uint32_t bridge_version();
rust::Vec<ProcessInfo> processes();
ProcessId identify(std::uint32_t pid);
ForegroundGame foreground_game();
bool elevated();
bool same_process(ProcessId id);
void request_window_close(ProcessId id);
CpuSample cpu_sample();
rust::Vec<Adapter> adapters();
Sensor nvidia_readings(std::uint32_t index);
Sensor amd_readings(std::uint32_t index);
rust::Vec<GpuEngine> gpu_engines(std::uint32_t pid);
rust::String active_scheme();
rust::Vec<Scheme> installed_schemes();
bool can_create_scheme();
rust::String fresh_guid();
void duplicate_ultimate(rust::Str destination, bool elevate);
void delete_created_scheme(rust::Str destination);
std::uint32_t priority(ProcessId id);
std::uint64_t affinity(ProcessId id);
std::uint64_t physical_mask(ProcessId id);
std::int32_t game_mode();
bool timer_active();
rust::String trace_name();
bool trace_active(rust::Str name);
FrameBatch poll_frames();
void change_scheme(rust::Str old, rust::Str next);
void change_priority(ProcessId id, std::uint32_t old, std::uint32_t next);
void change_affinity(ProcessId id, std::uint64_t old, std::uint64_t next);
void change_game_mode(std::int32_t old, std::int32_t next);
void change_timer(bool old, bool next);
void start_trace(ProcessId id, rust::Str name);
void stop_trace(rust::Str name);
} // namespace mozzie
