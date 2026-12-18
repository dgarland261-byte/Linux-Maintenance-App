"""Read-only desktop collectors. No GTK dependency and no privileged commands."""
from __future__ import annotations

from dataclasses import dataclass
import datetime as dt
import heapq
import os
from pathlib import Path
import platform
import selectors
import shutil
import stat
import subprocess
import threading
import time

VERSION = "2.0.0"
MIB = 1024 ** 2
UPDATE_COMMAND = (
    "/usr/bin/apt", "-o", "Dir::Cache::pkgcache=",
    "-o", "Dir::Cache::srcpkgcache=", "list", "--upgradable",
)
UPDATE_DESCRIPTION = (
    "If APT is available, runs /usr/bin/apt -o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache= "
    "list --upgradable (30-second limit). Reads existing local APT lists; "
    "disables APT cache-file generation. No downloads, refresh, or installation. "
    "Lists may be stale. Does not check Flatpak, Snap, or firmware updates. "
    "On systems without APT, reports this check as unavailable."
)
DESCRIPTIONS = {
    "system": "Reads the OS release, kernel, architecture, CPU model, uptime, load averages and device model from local system files. No logs or serial numbers are collected.",
    "updates": UPDATE_DESCRIPTION,
    "disk": "Reads filesystem capacity for / and your home directory using statvfs. Shows total, used, and space available to your user. No files are changed.",
    "memory": "Reads /proc/meminfo and /proc/swaps. Shows RAM available, estimated RAM in use, swap usage, and swap devices (including zram if present). No memory or swap settings are changed.",
    "battery": "Reads battery attributes under /sys/class/power_supply. Compares full-charge capacity with design capacity using matching energy or charge units. No power settings are changed.",
    "large": "Scans directory entries and file sizes in your home, including hidden folders. Keeps the 30 largest regular files at or above your chosen size. Reads metadata only; skips symbolic links and other filesystems. Maximum depth 64 and duration 120 seconds; incomplete scans are labelled. No files are opened, deleted, or modified.",
    "report": "Builds a plain-text report in memory with OS, kernel, device model, CPU model, uptime, load averages, cached APT updates, disk space, RAM/swap, and battery readings. Does not scan home files or read logs. Includes home and swap paths and package versions. Nothing is saved or sent until you choose Save and confirm the exact destination.",
}


@dataclass(frozen=True)
class Result:
    summary: str
    details: str
    state: str = "Complete"
    percent: float | None = None


def readable(path: Path, default: str = "Unavailable") -> str:
    try:
        return path.read_text(errors="replace").strip()
    except (OSError, ValueError):
        return default


def size(value: int | float) -> str:
    for unit in ("B", "KiB", "MiB", "GiB", "TiB", "PiB"):
        if abs(value) < 1024 or unit == "PiB":
            return f"{value:.1f} {unit}"
        value /= 1024
    return "Unavailable"


def display_path(path: str | Path) -> str:
    # Escape control characters so a filename cannot impersonate report lines.
    return str(path).encode("unicode_escape").decode("ascii")


def run_updates(cancel: threading.Event | None = None) -> Result:
    note = "Cached APT updates only — this is not a fresh online check.\nFlatpak, Snap, and firmware updates are outside this check.\n"
    stamp = Path("/var/lib/apt/periodic/update-success-stamp")
    try:
        timestamp = dt.datetime.fromtimestamp(stamp.stat().st_mtime).astimezone()
        note += f"APT success stamp: {timestamp.isoformat(timespec='seconds')} (not a guarantee all sources succeeded).\n"
    except OSError:
        note += "APT last successful refresh: unavailable. Local lists may be stale.\n"
    if not Path(UPDATE_COMMAND[0]).is_file():
        return Result("APT unavailable", note + "\nAPT is unavailable on this system. Update listing supports APT-based distributions only.\nOn RPM-based distributions, review updates separately in your native software manager.", "Unavailable")
    env = dict(os.environ, LC_ALL="C", LANG="C", TERM="dumb")
    output = bytearray()
    reason = ""
    with subprocess.Popen(UPDATE_COMMAND, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          stdin=subprocess.DEVNULL, env=env, shell=False) as process:
        assert process.stdout is not None
        with selectors.DefaultSelector() as selector:
            selector.register(process.stdout, selectors.EVENT_READ)
            deadline = time.monotonic() + 30
            while selector.get_map():
                if cancel and cancel.is_set():
                    reason = "Check cancelled; output may be incomplete."
                    break
                if time.monotonic() >= deadline:
                    reason = "Check timed out after 30 seconds; output may be incomplete."
                    break
                for key, _ in selector.select(timeout=0.1):
                    block = os.read(key.fd, 8192)
                    if not block:
                        selector.unregister(key.fileobj)
                        continue
                    remaining = 512 * 1024 - len(output)
                    output.extend(block[:remaining])
                    if len(block) > remaining:
                        reason = "Output stopped at 512 KiB; results are incomplete."
                        break
                if reason:
                    break
        if process.poll() is None:
            if reason:
                process.terminate()
            try:
                process.wait(timeout=1)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        if process.returncode and not reason:
            reason = f"APT returned exit status {process.returncode}; this check did not succeed."
    result = output.decode("utf-8", errors="replace").strip()
    # apt warns that its CLI is intended for humans; we display, never parse it.
    if reason or not result:
        state = "Cancelled" if cancel and cancel.is_set() else "Incomplete"
        return Result("APT listing incomplete", note + "\n" + result + "\n" +
                      (reason or "APT produced no output."), state)
    return Result("Cached APT listing", note + "\n" + result)


def disk_space(home: Path | None = None) -> Result:
    home = home or Path.home()
    lines = []
    summary, used, failures = "Root space unavailable", None, 0
    system = Path(os.environ["SystemRoot"]).anchor if os.name == "nt" else "/"
    for path in (Path(system), home):
        lines.append(f"Filesystem containing {display_path(path)}")
        try:
            usage = shutil.disk_usage(path)
            lines.extend((f"  Total: {size(usage.total)}", f"  Used: {size(usage.used)}",
                          f"  Available to your user: {size(usage.free)}"))
            percent = 100 * usage.used / usage.total if usage.total else 0
            lines.append(f"  Used: {percent:.1f}%")
            if path == Path(system):
                used = percent
                summary = f"{size(usage.free)} available on {system}"
        except OSError as error:
            failures += 1
            lines.append(f"  Unavailable: {error.strerror}")
    lines.append("\nRoot and home may share the same filesystem; do not add these totals.\nReserved blocks can make used + available smaller than total.")
    return Result(summary, "\n".join(lines), ("Complete", "Incomplete", "Unavailable")[failures], used)


def parse_meminfo(text: str) -> dict[str, int]:
    result = {}
    for line in text.splitlines():
        key, sep, value = line.partition(":")
        parts = value.split()
        if sep and parts:
            try:
                result[key] = int(parts[0]) * (1024 if len(parts) > 1 and parts[1] == "kB" else 1)
            except ValueError:
                pass
    return result


def memory_info(proc: Path = Path("/proc")) -> Result:
    info = parse_meminfo(readable(proc / "meminfo", ""))
    if info.get("MemTotal", 0) <= 0:
        return Result("RAM unavailable", "Could not read total RAM from /proc/meminfo.", "Unavailable")
    lines = [f"RAM total: {size(info['MemTotal'])}"]
    used = None
    summary = f"{size(info['MemTotal'])} total RAM"
    if "MemAvailable" in info:
        used = 100 * max(0, info["MemTotal"] - info["MemAvailable"]) / info["MemTotal"]
        summary = f"{size(info['MemAvailable'])} RAM available"
        lines.extend((f"RAM available: {size(info['MemAvailable'])}",
                      f"RAM in use (total − available): {size(max(0, info['MemTotal'] - info['MemAvailable']))}"))
    else:
        lines.append("RAM available: unavailable (kernel did not supply MemAvailable).")
    if "MemFree" in info:
        lines.append(f"RAM free (excludes reclaimable cache): {size(info['MemFree'])}")
    if "SwapTotal" in info and "SwapFree" in info:
        lines.extend((f"Swap total: {size(info['SwapTotal'])}",
                      f"Swap in use: {size(max(0, info['SwapTotal'] - info['SwapFree']))}",
                      f"Swap free: {size(info['SwapFree'])}"))
    else:
        lines.append("Swap usage: unavailable.")
    lines.extend(("\nSwap devices (kernel table; sizes in KiB):", readable(proc / "swaps"),
                  "\nLinux uses spare RAM for cache. Available RAM is more useful than free RAM.\nZram swap capacity is compressed RAM, not additional physical RAM."))
    return Result(summary, "\n".join(lines), "Complete" if used is not None else "Incomplete", used)


def positive_number(path: Path) -> float | None:
    try:
        number = float(readable(path, ""))
        return number if number > 0 and number < float("inf") else None
    except ValueError:
        return None


def battery_info(root: Path = Path("/sys/class/power_supply")) -> Result:
    try:
        batteries = sorted(p for p in root.iterdir() if readable(p / "type", "") == "Battery")
    except OSError:
        return Result("Battery unavailable", "Cannot read /sys/class/power_supply.", "Unavailable")
    if not batteries:
        return Result("No battery detected", "No battery exposed by the kernel. This is common on desktops and virtual machines.", "Unavailable")
    lines = []
    summary = f"{len(batteries)} batteries detected" if len(batteries) > 1 else "Health unavailable"
    for battery in batteries:
        lines.extend((f"Battery: {display_path(battery.name)}", f"  Status: {readable(battery / 'status')}",
                      f"  Charge level (%): {readable(battery / 'capacity')}",
                      f"  Cycle count: {readable(battery / 'cycle_count')}"))
        pair = None
        for kind, unit in (("energy", "Wh"), ("charge", "Ah")):
            full = positive_number(battery / f"{kind}_full")
            design = positive_number(battery / f"{kind}_full_design")
            if full is not None and design is not None:
                pair = (full, design, unit)
                break
        if pair:
            full, design, unit = pair
            if len(batteries) == 1:
                summary = f"{100 * full / design:.1f}% estimated health"
            lines.extend((f"  Full-charge capacity: {full / 1e6:.2f} {unit}",
                          f"  Design capacity: {design / 1e6:.2f} {unit}",
                          f"  Estimated health (full / design): {100 * full / design:.1f}%"))
        else:
            lines.append("  Estimated health: unavailable (no positive, matching full/design capacity pair).")
    lines.append("\nHealth is a firmware estimate, not a battery test. Calibration can produce values above 100%.\nCharge level and battery health are different measurements.")
    return Result(summary, "\n".join(lines), "Incomplete" if summary == "Health unavailable" else "Complete")


def large_files(home: Path | None = None, cancel: threading.Event | None = None,
                progress=None, minimum: int = 100 * MIB, limit: int = 30,
                max_seconds: float = 120, max_depth: int = 64) -> Result:
    """Streaming DFS using directory FDs; retains only a small top-N heap."""
    home = home or Path.home()
    largest: list[tuple[int, str]] = []
    seen = matches = skipped = boundaries = depth_skips = 0
    status = "Complete"
    start = last_progress = time.monotonic()
    stack = []
    root_fd = None
    try:
        root_fd = os.open(home, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        device = os.fstat(root_fd).st_dev
        stack.append((os.scandir(root_fd), root_fd, home, 0))
        root_fd = None
        while stack:
            if cancel and cancel.is_set():
                status = "Cancelled — partial results"
                break
            now = time.monotonic()
            if now - start >= max_seconds:
                status = f"Time limit reached ({max_seconds:g} seconds) — partial results"
                break
            if progress and now - last_progress >= 0.4:
                progress(f"Scanned {seen:,} entries; {matches:,} files meet the size threshold…")
                last_progress = now
            iterator, parent_fd, path, depth = stack[-1]
            try:
                entry = next(iterator)
            except StopIteration:
                iterator.close()
                os.close(parent_fd)
                stack.pop()
                continue
            except OSError:
                skipped += 1
                iterator.close()
                os.close(parent_fd)
                stack.pop()
                continue
            seen += 1
            if seen % 256 == 0:
                time.sleep(0.005)
            try:
                metadata = entry.stat(follow_symlinks=False)
                if stat.S_ISLNK(metadata.st_mode):
                    continue
                if metadata.st_dev != device:
                    boundaries += 1
                    continue
                if stat.S_ISDIR(metadata.st_mode):
                    if depth >= max_depth:
                        depth_skips += 1
                        continue
                    child_fd = os.open(entry.name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                                       dir_fd=parent_fd)
                    try:
                        if os.fstat(child_fd).st_dev != device:
                            boundaries += 1
                            os.close(child_fd)
                            continue
                        child_iterator = os.scandir(child_fd)
                    except BaseException:
                        os.close(child_fd)
                        raise
                    stack.append((child_iterator, child_fd, path / entry.name, depth + 1))
                elif stat.S_ISREG(metadata.st_mode) and metadata.st_size >= minimum:
                    matches += 1
                    item = (metadata.st_size, display_path(path / entry.name))
                    if len(largest) < limit:
                        heapq.heappush(largest, item)
                    elif item > largest[0]:
                        heapq.heapreplace(largest, item)
            except OSError:
                skipped += 1
    except OSError as error:
        status = f"Could not scan home: {error.strerror} — incomplete"
    finally:
        if root_fd is not None:
            os.close(root_fd)
        for iterator, fd, _, _ in reversed(stack):
            iterator.close()
            os.close(fd)
    if status == "Complete" and (skipped or depth_skips):
        status = "Finished with unreadable or depth-limited entries — incomplete"
    lines = [f"{status}", f"Home: {display_path(home)}",
             f"Scanned {seen:,} entries in {time.monotonic() - start:.1f}s; {matches:,} matches.",
             f"Unreadable/disappeared: {skipped}; other-filesystem entries skipped: {boundaries}; depth-limited: {depth_skips}.",
             f"Largest {limit} regular file paths at least {size(minimum)}:\n"]
    lines.extend(f"{size(byte_count):>12}  {path}" for byte_count, path in sorted(largest, reverse=True))
    if not largest:
        lines.append("No matching files found in the scanned portion.")
    lines.append("\nSizes are logical file sizes, not allocated disk usage. Hard links can appear more than once.\nSymbolic links and other filesystems are excluded. No file content was read.")
    state = "Complete" if status == "Complete" else "Cancelled" if status.startswith("Cancelled") else "Incomplete"
    return Result(f"{matches:,} matches ≥ {size(minimum)}", "\n".join(lines), state)


def system_info() -> Result:
    os_name = "Unavailable"
    for line in readable(Path("/etc/os-release"), "").splitlines():
        if line.startswith("PRETTY_NAME="):
            os_name = line.partition("=")[2].strip('"')
            break
    cpu = "Unavailable"
    for line in readable(Path("/proc/cpuinfo"), "").splitlines():
        if line.startswith("model name"):
            cpu = line.partition(":")[2].strip()
            break
    lines = [f"OS: {os_name}", f"Kernel: {platform.release()}",
             f"Architecture: {platform.machine()}", f"CPU: {cpu}",
             f"Device: {readable(Path('/sys/class/dmi/id/product_name'))}"]
    try:
        minutes = int(float(readable(Path("/proc/uptime")).split()[0])) // 60
        days, rest = divmod(minutes, 1440)
        lines.append(f"Uptime: {days}d {rest // 60}h {rest % 60}m")
    except (IndexError, ValueError, OverflowError):
        lines.append("Uptime: unavailable")
    try:
        lines.append("Load average (1, 5, 15 min): " + ", ".join(f"{n:.2f}" for n in os.getloadavg()))
    except OSError:
        lines.append("Load average: unavailable")
    return Result(os_name, "\n".join(lines))


TITLES = {
    "system": "System info", "disk": "Disk space", "memory": "Memory & swap",
    "battery": "Battery health", "updates": "System updates", "large": "Large files",
    "report": "Diagnostic report",
}
REPORT_KEYS = ("system", "disk", "memory", "battery", "updates")


def collect(key, cancel, progress, minimum=100 * MIB) -> Result:
    checks = {
        "system": system_info, "disk": disk_space, "memory": memory_info,
        "battery": battery_info, "updates": lambda: run_updates(cancel),
        "large": lambda: large_files(cancel=cancel, progress=progress, minimum=minimum),
    }
    try:
        return checks[key]()
    except Exception as error:
        return Result("Check failed", f"{type(error).__name__}: {error}", "Failed")


def diagnostic_report(cancel, progress) -> tuple[Result, dict[str, Result]]:
    sections = {}
    lines = [f"Maintenance {VERSION} — diagnostic report",
             dt.datetime.now().astimezone().isoformat(timespec="seconds"),
             "Read-only snapshot. No home scan or logs. Nothing uploaded.",
             "Privacy: includes home/swap paths, hardware model and package versions."]
    for key in REPORT_KEYS:
        if cancel.is_set():
            break
        progress(f"Collecting {TITLES[key].lower()}…")
        result = collect(key, cancel, progress)
        sections[key] = result
        lines.extend((f"\n—— {TITLES[key]} · {result.state} ——", result.details))
    completed = sum(r.state == "Complete" for r in sections.values())
    state = "Complete" if completed == len(REPORT_KEYS) else "Incomplete"
    if cancel.is_set():
        state = "Cancelled"
        lines.append("\nReport cancelled — partial snapshot.")
    summary = f"{completed} of {len(REPORT_KEYS)} checks complete"
    lines.append(f"\n{summary} · {state}")
    return Result(summary, "\n".join(lines) + "\n", state), sections


def save_new(path: Path, payload: bytes):
    """Exclusively create a report, even if the path changed after confirmation."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0), 0o600)
    with os.fdopen(fd, "wb") as stream:
        stream.write(payload)


if os.name == "nt":
    import psutil

    TITLES.update(battery="Battery status", updates="Update history", memory="Memory")
    DESCRIPTIONS.update(
        system="Read Windows version, architecture, processor and uptime.",
        memory="Read physical memory and virtual memory statistics.",
        disk="Read system and home volume capacity and free space.",
        battery="Read current charge and power source. Charge does not indicate battery wear.",
        updates="Read the 20 most recent Windows Update history entries using local PowerShell. No online search or installation.",
        report="Collect system, disk, memory, battery and Windows Update history in memory. Includes hardware details, paths and update names. No home scan or logs.",
    )

    def system_info():
        days, hours = divmod(int((time.time() - psutil.boot_time()) / 3600), 24)
        return Result(platform.platform(), f"{platform.platform()}\n{platform.machine()}\n"
                      f"{platform.processor()}\nUptime: {days}d {hours}h")

    def memory_info():
        mem, swap = psutil.virtual_memory(), psutil.swap_memory()
        return Result(f"{size(mem.available)} available",
                      f"RAM total: {size(mem.total)}\nAvailable: {size(mem.available)}\n"
                      f"RAM used: {mem.percent}%\nVirtual memory used: {size(swap.used)}",
                      percent=mem.percent)

    def battery_info():
        b = psutil.sensors_battery()
        if b is None:
            return Result("No battery", "No battery detected.", "Unavailable")
        return Result(f"{b.percent:.0f}% charged", f"Charge: {b.percent:.0f}%\nPlugged in: {b.power_plugged}")

    def run_updates(cancel):
        exe = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        script = """
        $ErrorActionPreference='Stop'
        [Console]::OutputEncoding=[Text.Encoding]::UTF8
        $s=(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher()
        $n=[Math]::Min(20,$s.GetTotalHistoryCount())
        if ($n) { $s.QueryHistory(0,$n) | ForEach-Object {
            '{0:yyyy-MM-dd}   {1}   {2}' -f $_.Date,$_.ResultCode,$_.Title
        }} else { 'No local entries.' }
        """
        with subprocess.Popen([str(exe), "-NoProfile", "-NonInteractive", "-Command", script],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              creationflags=subprocess.CREATE_NO_WINDOW) as proc:
            end = time.monotonic() + 30
            while True:
                if cancel.is_set() or time.monotonic() > end:
                    proc.kill()
                    proc.communicate()
                    return Result("Stopped", "History query stopped.", "Incomplete")
                try:
                    output = proc.communicate(timeout=.2)[0].decode("utf8", "replace")
                    break
                except subprocess.TimeoutExpired:
                    continue
            return Result("Local update history", "2 = success, 3 = with errors, 4 = failed, 5 = aborted\n" + output,
                          "Complete" if not proc.returncode else "Unavailable")

    def large_files(home=None, cancel=None, progress=None, minimum=100*MIB, limit=30,
                    max_seconds=120, max_depth=64):
        root = home or Path.home()
        start = last = time.monotonic()
        top, stack = [], []
        seen = matches = skipped = 0
        state = "Complete"
        try:
            stack.append(os.scandir(root))
            while stack:
                if cancel and cancel.is_set():
                    state = "Cancelled"
                    break
                if time.monotonic()-start >= max_seconds:
                    state = "Incomplete"
                    break
                if progress and time.monotonic()-last >= .4:
                    progress(f"Scanned {seen:,} entries…")
                    last = time.monotonic()
                try:
                    item = next(stack[-1], None)
                except OSError:
                    skipped += 1
                    item = None
                if item is None:
                    stack.pop().close()
                    continue
                seen += 1
                try:
                    info = item.stat(follow_symlinks=False)
                    if info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                        continue
                    if stat.S_ISDIR(info.st_mode):
                        if len(stack) <= max_depth:
                            stack.append(os.scandir(item.path))
                        else:
                            skipped += 1
                    elif stat.S_ISREG(info.st_mode) and info.st_size >= minimum:
                        matches += 1
                        heapq.heappush(top, (info.st_size, display_path(item.path)))
                        if len(top)>limit:
                            heapq.heappop(top)
                except OSError:
                    skipped += 1
        finally:
            for iterator in stack:
                iterator.close()
        if skipped and state == "Complete":
            state = "Incomplete"
        rows = [f"Minimum: {size(minimum)}   Scanned: {seen}   Skipped: {skipped}"]
        rows.extend(f"{size(n)}   {path}" for n,path in sorted(top, reverse=True))
        return Result(f"{matches} matches", "\n".join(rows), state)
