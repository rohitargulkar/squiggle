# Squiggle for Windows

Hold **Alt** and draw on the touchpad with one finger. Lift the finger and the action runs.

- While you hold Alt, a **mini touchpad** at the bottom left guesses your shape as you draw. It turns green when lifting your finger would run it.
- Draw an app's shape and keep the finger down to **peek** at it. Lift to go back. Drawing it while the app is in front goes back too.
- Draw a **new shape three times** and it links to the page or app you're on.
- Slide up or down the **right edge** to change the volume.
- In a browser, **scribble** back and forth to close the tab, and keep **circling** to move through a video.

Clicking the icon by the clock opens Settings. Right-click it to pause or quit.

## Install

```powershell
.\install.ps1
```

This builds Squiggle, puts it in `%LOCALAPPDATA%\Programs\Squiggle`, adds it to the Start menu and starts it. It needs Rust and the Visual Studio Build Tools. `.\install.ps1 -Remove` takes it off again and keeps your gestures.

Gestures and saved text are kept unencrypted in `%APPDATA%\Squiggle\gestures.json`.

## Check

```powershell
cargo test
```

```powershell
cargo run --example probe
```

`probe` shows whether the touchpad can be read. `cargo run --example rehearse <empty folder>` runs the whole app with made-up fingers and stand-in apps. It takes over the keyboard for about 25 seconds.

## How it works

- `src/core`: shapes, touches and settings. No Windows calls, and the same rules as the Mac version.
- `src/touchpad.rs`: reads finger positions. Windows offers this to every app, for any Precision Touchpad.
- `src/listener.rs`: puts fingers and the held key together.
- `src/daemon.rs`: the icon, and what happens after a drawing.
- `src/actions.rs`: opens apps and pages, presses keys, changes volume and controls music.
- `src/overlay.rs`: the mini touchpad.
- `src/settings.rs`: the Settings window, which runs as its own program so Squiggle stays small.

## Good to know

- Squiggle is told when any key is pressed. It only uses that to notice that Alt is being used for a shortcut, and never keeps which key it was.
- It can't press keys in programs that run as administrator.
- It doesn't read page addresses from windows that say InPrivate, Incognito or Private Browsing.
