# Maintenance 2.0

Maintenance is a read-only Rust desktop utility for Linux and Windows 11 x64.
Both editions have the same dashboard, light and dark themes, individual checks,
combined reports and in-memory history. The Linux UI uses egui with OpenGL.
The Windows UI uses native WinUI 3 controls and XAML through Rust's
`winio-winui3` bindings. No Python, GTK, PowerShell or webview is needed at runtime.

## Run a release

**Windows 11 x64** — Install the [Microsoft Windows App Runtime 1.8 x64](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads-archive#windows-app-sdk-18)
if missing. The [Microsoft runtime installer](https://aka.ms/windowsappsdk/1.8/latest/windowsappruntimeinstall-x64.exe)
is separate from the app. Extract the entire ZIP and open `maintenance.exe`.
Keep the `assets` folder beside it. This build is unsigned. Windows may show a
reputation warning. Review the source or build locally if unsure.

**Linux amd64** — The Debian package targets glibc 2.39 or later, such as Ubuntu
24.04, Zorin OS 18 or Debian 13. Install the .deb with your usual package manager,
then open **Maintenance** in the application menu or run `linux-maintenance`.
It uses the same Debian package name as version 1.1 and upgrades that installation.
For an older system, build from source on that distribution. Use a normal user
account and a graphical session with OpenGL, X11 or Wayland.

## Use the dashboard

Choose **Run diagnostics** to preview five checks. Choose **Run check** to start.
A missing battery, unsupported update service or interrupted read is reported
in the results. A partial report can still be reviewed and saved.

| Check | Linux | Windows |
| --- | --- | --- |
| System info | OS, kernel, CPU, architecture, uptime | OS, kernel, CPU, architecture, uptime |
| Disk space | Root and home capacity, usage and available space | System and profile volume capacity and available space |
| Memory & swap | RAM, swap counters and device table | RAM and estimated commit beyond physical memory |
| Battery | Charge, cycles and estimated health from matching energy or charge units | Charge, charging state and AC power status |
| Updates | Cached APT upgradable list, which may be stale | Last 20 local Windows Update history entries, including failed attempts |

**Large files** is separate and excluded from reports. Pick a minimum size of
100, 500 or 1024 MiB. The scan reads home directory metadata including hidden
entries, skips symlinks and stays on the home filesystem. It keeps the 30 largest
matching paths by logical size. Hard links may appear more than once and sparse
files may occupy less storage. Scans stop at 64 levels or 120 seconds. A slow
filesystem or Windows API call can delay cancellation until the current read returns.

Nothing runs automatically. Checks never install updates, delete files or change
system settings. The app makes no network update requests. Linux runs
`/usr/bin/apt -o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache= list --upgradable`
with a 30-second timeout and 512 KiB display limit. Windows calls the Update
Agent's local history API. Neither check indicates that a system is fully patched.

**History** retains the last 20 runs in memory, including any unsaved reports.
Clearing it or closing the app discards these results. **Save report** lets you
edit the full path. Check the proposed filename and byte count before choosing
**Create report**. Existing files are never replaced. New files use mode 0600
or stricter on Linux and inherit directory permissions on Windows. Use a private,
local directory. Reports can contain personal paths, hardware details and update
names. An I/O failure can leave a partial new file.

## Build and test

Use Rust 1.93 or later with Cargo and a native linker. All commands start in the
repository root. On Linux install the distribution's C build tools and desktop
libraries. For Windows use the x64 MSVC Rust toolchain, Visual Studio C++ Build
Tools, Windows SDK and Windows App Runtime 1.8.

```sh
cargo build --release --locked
cargo test --release --locked
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
```

On Linux, run `target/release/maintenance`. To build the amd64 Debian package on
Ubuntu 24.04 or Debian 13 run `./packaging/debian.sh`. Output is under `target/`.

On Windows, copy the banner beside the executable before launching.

```powershell
New-Item -ItemType Directory -Force target/release/assets
Copy-Item assets/alpine.png target/release/assets/
Start-Process target/release/maintenance.exe
```

The Windows flag `--smoke-test` loads the dashboard, runs the memory check and
exits after creating the result view. The GitHub Actions workflow builds each
platform on its own runner and checks the smoke process exit code. A cross-build
alone cannot exercise WinUI. For a Windows cross-build on Linux install the
x86_64 MinGW-w64 compiler and use the following commands.

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --locked --target x86_64-pc-windows-gnu
```

Package `target/x86_64-pc-windows-gnu/release/maintenance.exe` with
`assets/alpine.png` preserving the assets directory.

## Source and credits

See LICENSE for GPLv3. LICENSE.release retains the MIT notice from Linux
Maintenance 1.1, the reference for this rewrite. The Linux build embeds Open
Sans (Apache 2.0, see assets/OpenSans-NOTICE and assets/OpenSans-LICENSE).
