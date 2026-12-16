## Downloads

| System | File |
|---|---|
| Windows 10/11 | `Vitrine_*_x64-setup.exe` |
| Ubuntu / Debian | `Vitrine_*_amd64.deb` |
| Fedora / openSUSE | `Vitrine-*.x86_64.rpm` |
| Any Linux | `Vitrine_*_amd64.AppImage` |

Vitrine needs FFmpeg. The `.deb` installs it; elsewhere install it with your
package manager (Windows: `winget install Gyan.FFmpeg`).

Screen recording on Linux works in X11 sessions for now. On Wayland, import a
video instead.

The Windows installer is not signed yet, so SmartScreen may warn: choose
"More info" → "Run anyway". Check downloads against `SHA256SUMS`.
