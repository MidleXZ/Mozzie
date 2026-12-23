// Hidden, software-rendered DXGI fixture. No game or elevated rights needed.
#include <windows.h>
#include <d3d11.h>
#include <wrl/client.h>
#include <cstdio>

int main() {
    using Microsoft::WRL::ComPtr;
    if (getchar() != 'g')
        return 1;
    HWND window = CreateWindowW(L"STATIC", L"Mozzie test", WS_POPUP, 0, 0, 64, 64, nullptr, nullptr,
                                GetModuleHandleW(nullptr), nullptr);
    if (!window)
        return 2;
    DXGI_SWAP_CHAIN_DESC desc{};
    desc.BufferDesc.Width = desc.BufferDesc.Height = 64;
    desc.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    desc.BufferCount = 2;
    desc.OutputWindow = window;
    desc.Windowed = TRUE;
    desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    ComPtr<IDXGISwapChain> chain;
    ComPtr<ID3D11Device> device;
    if (FAILED(D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_WARP, nullptr, 0, nullptr, 0,
                                             D3D11_SDK_VERSION, &desc, &chain, &device, nullptr,
                                             nullptr)))
        return 3;
    for (int i = 0; i < 30; ++i) {
        chain->Present(0, DXGI_PRESENT_TEST);
        if (chain->Present(0, 0) != S_OK)
            return 4;
        Sleep(10);
    }
    getchar();
    DestroyWindow(window);
    return 0;
}
