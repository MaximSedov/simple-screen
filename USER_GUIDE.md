# Simple Screen user guide

## Install Simple Screen or run the standalone EXE

- **Windows installer (.msi).** If Simple Screen is already running, right-click its tray icon and choose **Quit**. Open the MSI and follow the setup wizard. **Start when I sign in** is selected by default. To opt out, click the icon next to that feature and choose **Entire feature will be unavailable**. After setup, open **Simple Screen** from Start to use it immediately. With startup enabled, it will appear in the tray automatically the next time you sign in.
- **Standalone EXE.** Run `simple-screen.exe` directly. Both editions use the same shortcuts and preferences, stored in `%LOCALAPPDATA%\SimpleScreen`.

To turn automatic startup on or off later, open **Windows Settings → Apps → Startup** and switch **Simple Screen** on or off. If you omitted the startup feature during installation, open the MSI again and choose **Change** to add it. To remove the installed app, quit it from the tray and use **Windows Settings → Apps → Installed apps → Simple Screen → Uninstall**.

## Open the app

Look for the purple icon with a white screen and pointer next to the Windows clock. If you cannot see it, click the **up arrow** to show hidden icons. The app is ready to take screenshots while it sits in the tray.

**To switch to English on first launch**, click the tray icon. In the main window, open the second drop-down below the keyboard shortcuts and choose **English**. For a darker interface, choose **Dark** under **Theme**. Both settings take effect immediately and are remembered next time. You can also tab to a settings list, press the down arrow to open it, use the arrow keys to highlight an option, and press **Enter** to choose it or **Esc** to cancel.

## Capture your screen

| What you want | What to do |
| --- | --- |
| Capture the entire desktop, including all monitors | Press **Ctrl+Shift+F8**. |
| Capture part of the screen | Press **Ctrl+Shift+F9**, drag a rectangle, then release the mouse. |
| Cancel an area capture | Press **Esc** or right-click. |

You can also right-click the tray icon and choose a capture mode, or click the icon to open the main window.

## Mark up a screenshot

- **Text** — Choose a color, click the exact spot where you want the caption to begin, and start typing. Press **Enter** to finish or **Esc** to discard the current caption. Click another spot to finish one caption and start the next.
- **Arrow** — Pick a style and color. Drag from the tail to the arrowhead.
- **Frame** — Pick a color and drag between opposite corners. The rounded outline highlights the area and leaves the screenshot visible inside. To move it, choose **Select** and drag the border.
- **Blur** — Drag over the part you want to obscure.
- **Select** — Drag a caption, arrow or blur to move it. **Undo** reverses the most recent edit.

## Share or save

- Choose **Copy**, then press **Ctrl+V** in your destination app.
- Choose **Save PNG…** to save a file. The suggested name includes the local date and time of the screenshot, for example `Screenshot_2026-12-05_14-03-27-184.png`. You can rename it before saving.

Both actions include the caption you are typing and keep the original capture resolution.

### Set your export preferences

Open the main window from the tray and look under **Export**. Changes take effect immediately.

- **Screenshot folder** — New screenshots start in your Windows **Downloads** folder. Click **Choose folder…** to pick another starting folder for **Save PNG…**. You can still choose another location for an individual file. Use **×** beside the folder button to return to **Downloads**.
- **After copying or saving** — Choose **Keep editor open** (the default) to continue editing, or **Close editor** to return to the tray after a successful copy or save. Canceling the save dialog or encountering an error keeps your screenshot open.

## Change a shortcut

Click the tray icon. Under **Keyboard shortcuts**, click the shortcut you want to change, and press the new keys together. The shortcut is saved immediately. Press **Esc** to cancel recording. If Windows has reserved the combination or another app uses it, choose a different one.

To use **Print Screen** on its own, click the shortcut, then press and release **PrtSc**. A mouse or keyboard macro that sends Print Screen will appear as **PrintScreen**. If the Windows Snipping Tool opens instead, go to **Settings → Accessibility → Keyboard** and turn off **Use the Print Screen key to open screen capture**, then try again.

## Check for updates

Click the tray icon to see your version at the bottom of the main window. Choose **Check for updates** to check the latest stable GitHub release. When a newer version is available, choose **Download** to get its EXE in your browser. Quit Simple Screen from the tray before replacing your existing EXE. The app only checks when you ask.

## Return to the tray

Close the editor to release the screenshot and return to standby. If you have unsaved edits, Simple Screen asks before discarding them. Minimize the editor to keep the image open for later. To stop the app and release its shortcuts, right-click the tray icon and choose **Quit**.

This guide covers the current source build of Simple Screen for Windows. [Download the app or build it from source](README.md).
