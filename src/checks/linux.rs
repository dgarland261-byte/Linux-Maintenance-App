use super::*;
use std::{
    ffi::CString,
    fs,
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
};

pub const BATTERY: &str = "Battery health";
pub const BATTERY_HINT: &str = "Charge, cycles and health";
pub const BATTERY_SCOPE: &str = "Read battery status, cycles and capacity from /sys/class/power_supply. Compare full and design capacities only when units match.";
pub const UPDATES: &str = "System updates";
pub const UPDATE_HINT: &str = "Cached APT package lists";
pub const UPDATE_SCOPE: &str = "Run apt list --upgradable with disk cache generation disabled. Local lists can be stale. No refresh, download or installation. Excludes Snap, firmware and Flatpak. Limited to 30 seconds and 512 KiB.";

pub fn system_root() -> Option<PathBuf> {
    Some("/".into())
}
pub fn space(path: &Path) -> io::Result<(u64, u64, u64)> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    let mut buf = std::mem::MaybeUninit::uninit();
    // SAFETY: name is NUL terminated. statvfs initializes buf on success.
    let v = unsafe {
        if libc::statvfs(name.as_ptr(), buf.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        buf.assume_init()
    };
    Ok((
        v.f_blocks * v.f_frsize,
        v.f_bavail * v.f_frsize,
        v.f_blocks.saturating_sub(v.f_bfree) * v.f_frsize,
    ))
}
pub fn swap(sys: &System) -> String {
    format!(
        "Swap total    {}\nSwap used    {}\nSwap free    {}\n\nDevices (KiB)\n{}",
        size(sys.total_swap()),
        size(sys.used_swap()),
        size(sys.free_swap()),
        read(Path::new("/proc/swaps"))
    )
}
fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().into())
        .unwrap_or_else(|_| "Unavailable".into())
}
fn health(path: &Path) -> Option<String> {
    let number = |name: String| {
        read(&path.join(name))
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
    };
    for (key, unit) in [("energy", "Wh"), ("charge", "Ah")] {
        if let (Some(full), Some(design)) = (
            number(format!("{key}_full")),
            number(format!("{key}_full_design")),
        ) {
            return Some(format!(
                "{:.1}%   ({:.2} / {:.2} {unit})",
                100.0 * full as f64 / design as f64,
                full as f64 / 1e6,
                design as f64 / 1e6
            ));
        }
    }
    None
}
pub fn battery() -> Reading {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return Reading::unavailable("Battery data is not exposed by this system.");
    };
    let mut text = String::new();
    let mut count = 0;
    let mut partial = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let get = |key: &str| read(&path.join(key));
        if get("type") != "Battery" {
            continue;
        }
        count += 1;
        let estimate = health(&path);
        partial |= estimate.is_none();
        text.push_str(&format!(
            "{:?}    {}\nCharge (%)    {}\nCycles    {}\nEstimated health    {}\n\n",
            entry.file_name(),
            get("status"),
            get("capacity"),
            get("cycle_count"),
            estimate.unwrap_or_else(|| "Unavailable".into())
        ));
    }
    if count == 0 {
        return Reading::unavailable(
            "No battery detected. This is common on desktops and virtual machines.",
        );
    }
    text.push_str("Health compares full and design capacity. Firmware calibration can produce estimates above 100%.");
    let mut result = Reading::new(format!("Batteries detected: {count}"), text);
    if partial {
        result.status = Status::Partial;
    }
    result
}
pub fn updates(task: &Task) -> Reading {
    match apt(task) {
        Ok(r) => r,
        Err(e) => Reading::unavailable(format!(
            "Cannot read APT lists: {e}. This check requires an APT-based distribution."
        )),
    }
}
fn apt(task: &Task) -> io::Result<Reading> {
    const LIMIT: u64 = 512 * 1024;
    let mut child = Command::new("/usr/bin/apt")
        .args([
            "-o",
            "Dir::Cache::pkgcache=",
            "-o",
            "Dir::Cache::srcpkgcache=",
            "list",
            "--upgradable",
        ])
        .env("LC_ALL", "C")
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    fn drain(pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
        thread::spawn(move || {
            let mut data = Vec::new();
            pipe.take(LIMIT + 1).read_to_end(&mut data)?;
            Ok(data)
        })
    }
    let out = drain(child.stdout.take().unwrap());
    let err = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if task.stopped() || start.elapsed() >= Duration::from_secs(30) {
            timed_out = !task.stopped();
            let _ = child.kill();
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let mut data = out.join().unwrap()?;
    data.extend(err.join().unwrap()?);
    let reason = if timed_out {
        "Timed out after 30 seconds."
    } else if data.len() > LIMIT as usize {
        "Output truncated at 512 KiB."
    } else if !status.success() || data.is_empty() {
        "APT listing failed or was interrupted."
    } else {
        ""
    };
    data.truncate(LIMIT as usize);
    let mut reading = Reading::new(
        "Cached APT listing",
        format!(
            "Local package lists may be stale. No online refresh was performed.\n{reason}\n{}",
            String::from_utf8_lossy(&data)
        ),
    );
    if !reason.is_empty() {
        reading.status = Status::Partial;
    }
    Ok(reading)
}

#[test]
fn battery_requires_matching_units() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("energy_full"), "40000000").unwrap();
    fs::write(p.join("charge_full_design"), "50000000").unwrap();
    assert!(health(p).is_none());
    fs::write(p.join("energy_full_design"), "50000000").unwrap();
    assert_eq!(health(p).unwrap(), "80.0%   (40.00 / 50.00 Wh)");
}
