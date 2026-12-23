#include <windows.h>

int main() {
    SetProcessDPIAware();
    MONITORINFO info{};
    info.cbSize = sizeof(info);
    auto monitor = MonitorFromPoint(POINT{0, 0}, MONITOR_DEFAULTTOPRIMARY);
    if (!GetMonitorInfoW(monitor, &info))
        return 1;

    const auto r = info.rcMonitor;
    HWND window = CreateWindowExW(WS_EX_TOPMOST, L"BUTTON", L"Mozzie fullscreen fixture - click to focus",
                                WS_POPUP | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                                r.left, r.top, r.right - r.left, r.bottom - r.top,
                                nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    if (!window)
        return 2;
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    // Allow time for an interactive runner to give the fixture focus.
    auto deadline = GetTickCount64() + 45000;
    ULONGLONG focused_since = 0;
    bool hidden = false;
    while (GetTickCount64() < deadline && IsWindow(window)) {
        // Losing foreground ownership must not end the boost.
        if (!hidden && GetForegroundWindow() != window)
            focused_since = 0;
        else if (!focused_since)
            focused_since = GetTickCount64();
        if (!hidden && focused_since && GetTickCount64() - focused_since >= 9000) {
            deadline = GetTickCount64() + 4000;
            ShowWindow(window, SW_HIDE);
            hidden = true;
        }
        MSG message;
        while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Sleep(10);
    }
    DestroyWindow(window);
    return 0;
}
