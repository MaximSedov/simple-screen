<p align="center">
  <img src="assets/logo.png" width="72" height="72" alt="">
</p>

<h1 align="center">Simple Screen</h1>

<p align="center">A screenshot tool for Windows. Capture a detail, point it out, and paste it into a conversation.</p>

<p align="center">
  <strong><a href="https://github.com/MaximSedov/simple-screen/releases/latest/download/simple-screen.exe">Download for Windows x64 (.exe)</a></strong>
  &nbsp;·&nbsp;
  <a href="USER_GUIDE.md">User guide</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/MaximSedov/simple-screen/releases">Release notes</a>
</p>

![Simple Screen editor with a purple arrow and the caption “Longest hike” pointing to Friday on a bar chart.](docs/images/editor.jpg)

The screenshots show **Simple Screen 1.0.0**. The download link serves the latest published release. To run the version shown here, [build from source](#build-from-source).

## Take your first screenshot

1. Run `simple-screen.exe`. Its purple icon appears in the Windows system tray, beside the clock. You may need to open the hidden icons menu.
2. Press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F9</kbd> and drag around the part you want. For the entire desktop, including all monitors, press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F8</kbd>.
3. In the editor, choose **Arrow** and drag toward the detail you want to highlight. Choose **Text**, click the image, and type a caption.
4. Choose **Copy** and paste the result with <kbd>Ctrl</kbd> + <kbd>V</kbd>, or choose **Save PNG…** to keep a file.

## Inside the editor

| Tool | What you can do |
| --- | --- |
| **Arrow** | Point to a detail with a straight, curved, or double-ended arrow. |
| **Frame** | Draw a rounded outline that leaves the content inside visible. |
| **Text** | Type directly on the image in your chosen color. Press **Enter** to finish. |
| **Blur** | Drag over the part you want to obscure. |
| **Select** | Move an annotation after placing it. Use **Undo** to reverse the last edit. |

## Make it yours

Click the tray icon to open settings. Click either shortcut and press the keys you want to use. You can also switch between English and Russian, pick a theme, choose a screenshot folder, and decide whether the editor closes after copying or saving. Changes take effect immediately.

| Light theme | Dark theme |
| :---: | :---: |
| [![Capture and export settings in the light theme](docs/images/settings-light.jpg)](docs/images/settings-light.jpg) | [![Capture and export settings in the dark theme](docs/images/settings-dark.jpg)](docs/images/settings-dark.jpg) |

By default, PNG files go to **Downloads** and their names include the capture date and time. Close the editor to release the image and return to the tray. To check for a newer version, open settings and choose **Check for updates**.

## Build from source

On Windows x64, install the stable Rust MSVC toolchain and Visual Studio Build Tools with **Desktop development with C++**. The editor uses the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

```powershell
cargo build --release --locked
.\target\release\simple-screen.exe
```

To run the project checks, use these commands.

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```
