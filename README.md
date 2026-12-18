# Maintenance 2.0 for Linux and Windows

Maintenance is a Python desktop app for read-only computer checks. It uses native WinUI 3 controls on Windows and Tk with Pillow on Linux. Checks run when you request them. There is no background monitor, update installer or automatic cleanup.

[Download the latest release](https://github.com/dgarland261-byte/Linux-Maintenance-App/releases/latest)

## Windows 11 x64

1. Install [Python 3.12 x64](https://www.python.org/downloads/windows/) with **Add python.exe to PATH** selected and [Windows App Runtime 1.8 x64](https://aka.ms/windowsappsdk/1.8/latest/windowsappruntimeinstall-x64.exe).
2. Extract **Maintenance-Windows-Python.zip** to a writable folder. Keep the assets folder with the Python files.
3. Run **Setup.cmd** once. It creates a local Python environment in the app folder and downloads the dependencies in requirements.txt from PyPI.
4. Open **Maintenance.cmd**. No administrator access is needed to run the app.

This is a Python distribution. Setup requires internet access. To uninstall, remove the extracted folder including its local environment. Keep any reports you want to retain.

## Debian, Ubuntu and Zorin OS

Install **linux-maintenance_2.0.0-1_all.deb** with your package manager. Launch **Maintenance** from the application menu or run `linux-maintenance`. The Debian package upgrades version 1.1. It requires Python 3.10+, Tk, Pillow 9.1+ with ImageTk and DejaVu fonts. Run as a normal user.

On other Linux distributions install the equivalent desktop dependencies and run `python3 -B app.py` in the extracted source folder. Use the distribution's Python for native Tk fonts.

## Checks and privacy

Choose **Run diagnostics** to preview a five-part report. The report includes the following readings when available.

| Check | Linux | Windows |
| --- | --- | --- |
| System | OS, kernel, processor, uptime and load | OS, architecture, processor and uptime |
| Disk | System and home filesystem capacity | System and profile volume capacity |
| Memory | RAM, swap and swap devices | RAM and virtual memory |
| Battery | Charge, cycles and estimated health | Charge and AC power status |
| Updates | Cached APT listing | Up to 20 local Windows Update history entries |

Linux runs APT with disk cache generation disabled, a 30-second timeout and a 512 KiB output cap. Lists can be stale. Windows reads local update history using a fixed PowerShell command and the Windows Update Agent. Neither check refreshes update lists or installs packages. A missing battery is common on desktops. Battery health is a firmware estimate and can differ from current charge.

**Large files** is separate from diagnostics. Choose a minimum of 100, 500 or 1024 MiB. The scan reads metadata in your home folder, including hidden entries. It skips symlinks, other filesystems and Windows reparse points. It keeps the 30 largest matching paths by logical size and stops at 64 levels or 120 seconds. Hard links can appear more than once. Slow filesystem or system calls can delay cancellation.

**History** holds the latest 20 results in memory until you clear them or close the app. To keep a report, review its contents, choose **Save report**, edit the full path and confirm creation. Existing files are protected. Linux files use private permissions (0600 or stricter). Windows files inherit folder permissions. Choose a local private folder. Reports can include personal paths, hardware and package names. A failed write may leave a partial new file.

## Development

Use Python 3.10+ on Linux or Python 3.12 x64 on Windows. On Windows use the interpreter in `.venv/Scripts` after setup. From the project root run:

```sh
python -B -m unittest discover -s tests -v
python -B app.py --smoke-test
python -B app.py
```

The smoke check opens the desktop, reads memory and exits. It requires a display. Build the Debian package with `./packaging/debian.sh`. The package goes into dist/.

The repository includes the GPLv3 license in LICENSE. LICENSE.release preserves the MIT notice for the original Linux Maintenance collectors.
