# Squiggle

Hold a key, draw on the touchpad, and something happens.

- `windows` is the Windows version, written in Rust. This is the one in use.
- `mac` is the Mac version, written in Swift. It only builds on a Mac.

Both recognise shapes the same way.

## Install on Windows 11
You need Git, [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools. In PowerShell:
```powershell
winget install Git.Git Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```
Open a new PowerShell window, then:
```powershell
git clone https://github.com/rohitargulkar/squiggle
cd squiggle\windows
powershell -ExecutionPolicy Bypass -File install.ps1
```
It builds Squiggle, adds it to the Start menu and starts it. `install.ps1 -Remove` takes it off. More in [windows/README.md](windows/README.md).
