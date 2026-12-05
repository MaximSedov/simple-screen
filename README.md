# Simple Screen

**[Download Simple Screen v0.1.1 for Windows x64 (.exe)](https://github.com/MaximSedov/simple-screen/releases/download/v0.1.1/simple-screen.exe)** · [Read the English user guide](https://github.com/MaximSedov/simple-screen/blob/v0.1.1/USER_GUIDE.md)

Simple Screen captures your desktop or a selected area. Add arrows and captions, blur part of the image, then copy your screenshot or save it as a PNG.

Run the EXE and look for the green capture icon next to the Windows clock. If the editor needs WebView2, install the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) and open Simple Screen again.

## Take your first screenshot

1. Run `simple-screen.exe`.
2. Press **Ctrl+Shift+F9** and drag over the area you want. To capture all monitors, press **Ctrl+Shift+F8**.
3. Choose **Copy** in the editor and press **Ctrl+V** in a chat or document. Choose **Save PNG…** to keep a file.

## Build from source

On Windows x64, install the stable Rust MSVC toolchain and Visual Studio Build Tools with **Desktop development with C++**. The editor uses [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

```powershell
cargo build --release --locked
.\target\release\simple-screen.exe
```

To run the checks:

```powershell
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```
