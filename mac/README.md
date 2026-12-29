# Squiggle

Draw on the trackpad to run shortcuts. A menu bar app for macOS 14 or later.

- Hold **⌥ Option** and draw with one finger. Lift the finger and the action runs. Keep ⌥ held to draw again. To use left ⌘ or ⌃ instead, open the gear in Settings.
- While you hold ⌥, a **mini trackpad** at the bottom left guesses your shape as you draw: its name, how close you are, and a dotted line for the rest. It turns green when lifting your finger would run it. Turn it off from the gear in Settings.
- Keep the finger down after drawing an app's shape to **peek** at it. Lift to go back. Drawing it while the app is in front goes back too.
- Draw a **new shape three times** and it links to the page or app you're on.
- Hold ⌥ and slide a finger up or down the trackpad's **right edge** to change the volume. A switch in Settings makes it work without ⌥ too.

| Draw | Does | In Chrome and Safari |
| --- | --- | --- |
| S | Opens Spotify | |
| > | Next song | Forward |
| < | Previous song | Back |
| ^ | Volume up | |
| v | Volume down | |
| Scribble back and forth | Nothing | Closes the tab |
| Circles | Nothing | Moves through a video, clockwise for forward |

Change these or record your own in Settings, from the menu bar icon. A gesture can open an app or a website, control music and volume, press a key combination, type saved text, or run a shortcut from the Shortcuts app, and do something different in each app.

⌥-click and keyboard shortcuts that use ⌥ cancel a drawing, so they keep working as usual.

## Permissions

- **Accessibility**, to press keys and type text. That covers back, forward, closing tabs, the dial and text.
- **Automation**, asked once per browser, to read the page address when you link a new shape. Chrome's Incognito pages are never read. Safari doesn't say which windows are private, so avoid linking from those.

Gestures, links and saved text are kept unencrypted in `~/Library/Application Support/Squiggle/gestures.json`.

## Build

```bash
scripts/build-app.sh
```

This makes `build/Squiggle.app` using only the Xcode Command Line Tools.

## Check

```bash
swift run -c release CoreChecks
```

```bash
swift run ActionChecks
```

## How it works

- `SquiggleCore`: matches drawings with saved shapes and turns raw touches into drawings and edge slides. No system calls.
- `SquiggleActions`: opens apps, controls media and volume, presses keys, runs shortcuts.
- `SquiggleUI`: the settings window and the on-screen confirmation.
- `Squiggle`: reads the trackpad and connects the rest.

Finger positions come from `MultitouchSupport`, a private Apple framework, because macOS has no public way to read the trackpad in the background. That rules out the App Store, and a macOS update could break it.

Squiggle never sees what you type. It only asks macOS whether the key you hold is down and how long ago any key was pressed.
