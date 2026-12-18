use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use sysinfo::{CpuRefreshKind, System};
use walkdir::WalkDir;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    System,
    Disk,
    Memory,
    Battery,
    Updates,
    Large,
    Report,
}
pub const CARDS: [Check; 6] = [
    Check::System,
    Check::Disk,
    Check::Memory,
    Check::Battery,
    Check::Updates,
    Check::Large,
];

impl Check {
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "System info",
            Self::Disk => "Disk space",
            Self::Memory => "Memory & swap",
            Self::Battery => platform::BATTERY,
            Self::Updates => platform::UPDATES,
            Self::Large => "Large files",
            Self::Report => "Diagnostic report",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::System => "OS, processor and uptime",
            Self::Disk => "Capacity and free space",
            Self::Memory => "RAM and virtual memory",
            Self::Battery => platform::BATTERY_HINT,
            Self::Updates => platform::UPDATE_HINT,
            Self::Large => "Find files over a size limit",
            Self::Report => "Five checks in one report",
        }
    }
    pub fn scope(self) -> &'static str {
        match self {
            Self::System => {
                "Read the operating system, kernel version, processor, architecture, logical CPU count and uptime."
            }
            Self::Disk => {
                "Read capacity and available space on the system and home volumes. No files are changed."
            }
            Self::Memory => {
                "Read total and available RAM and virtual memory statistics. No memory settings are changed."
            }
            Self::Battery => platform::BATTERY_SCOPE,
            Self::Updates => platform::UPDATE_SCOPE,
            Self::Large => {
                "Scan home directory metadata, including hidden items. Show up to 30 largest matching paths. Skip symbolic links and other volumes. Stop at 64 levels or 120 seconds. No file contents are read or deleted."
            }
            Self::Report => {
                "Run system, disk, memory, battery and update checks. The report may include hardware details, home paths and package names. No large file scan or log collection. Review the results before choosing whether to save."
            }
        }
    }
}

pub fn size(n: u64) -> String {
    let mut n = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if n < 1024.0 {
            return format!("{n:.1} {unit}");
        }
        n /= 1024.0;
    }
    unreachable!()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Status {
    Complete,
    Partial,
    Unavailable,
    Cancelled,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Complete => "Complete",
            Self::Partial => "Partial",
            Self::Unavailable => "Unavailable",
            Self::Cancelled => "Cancelled",
        }
    }
}
#[derive(Debug)]
pub struct Reading {
    pub summary: String,
    pub text: String,
    pub status: Status,
    pub usage: Option<f32>,
}
impl Reading {
    fn new(summary: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            text: text.into(),
            status: Status::Complete,
            usage: None,
        }
    }
    pub fn unavailable(text: impl Into<String>) -> Self {
        Self {
            status: Status::Unavailable,
            ..Self::new("Reading unavailable", text)
        }
    }
}

pub struct Task<'a> {
    pub cancel: &'a AtomicBool,
    pub progress: &'a dyn Fn(String),
    pub mib: u64,
}
impl Task<'_> {
    pub fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn run(&self, key: Check) -> Reading {
        let mut result = match key {
            Check::System => system(),
            Check::Disk => disk(),
            Check::Memory => memory(),
            Check::Battery => platform::battery(),
            Check::Updates => platform::updates(self),
            Check::Large => match dirs::home_dir() {
                Some(root) => self.scan(&root),
                None => Reading::unavailable("Home directory unavailable."),
            },
            Check::Report => self.report(),
        };
        if self.stopped() {
            result.status = Status::Cancelled;
            result.summary = "Cancelled".into();
            result
                .text
                .push_str("\n\nCancelled. Results may be incomplete.");
        }
        result
    }
    fn report(&self) -> Reading {
        let mut text = format!(
            "Maintenance {}   /   {}\nRead-only diagnostic report. Review personal details before sharing.\n",
            env!("CARGO_PKG_VERSION"),
            chrono::Local::now().format("%F %T %:z")
        );
        let mut complete = 0;
        for key in CARDS.into_iter().filter(|k| *k != Check::Large) {
            if self.stopped() {
                break;
            }
            (self.progress)(format!("Checking {}…", key.name()));
            let reading = self.run(key);
            complete += usize::from(reading.status == Status::Complete);
            text.push_str(&format!(
                "\n—— {}   /   {} ——\n{}\n",
                key.name(),
                reading.status.label(),
                reading.text
            ));
        }
        let summary = format!("{complete} of 5 checks complete");
        text.push_str(&format!("\n{summary}\n"));
        let mut result = Reading::new(summary, text);
        if complete != 5 {
            result.status = Status::Partial;
        }
        result
    }
    fn scan(&self, root: &Path) -> Reading {
        let start = Instant::now();
        let mut last = start;
        let mut largest = BinaryHeap::new();
        let (mut seen, mut skipped, mut matches) = (0, 0, 0);
        let mut timed_out = false;
        let walker = WalkDir::new(root)
            .follow_root_links(false)
            .same_file_system(true)
            .max_depth(64);
        for entry in walker {
            if self.stopped() {
                break;
            }
            if start.elapsed() >= Duration::from_secs(120) {
                timed_out = true;
                break;
            }
            if last.elapsed() >= Duration::from_millis(400) {
                (self.progress)(format!("{seen} entries scanned · {matches} matches"));
                last = Instant::now();
            }
            seen += 1;
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            if entry.depth() == 64 && entry.file_type().is_dir() {
                skipped += 1;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                skipped += 1;
                continue;
            };
            if meta.len() >= self.mib * 1024 * 1024 {
                matches += 1;
                largest.push(Reverse((meta.len(), entry.into_path())));
                if largest.len() > 30 {
                    largest.pop();
                }
            }
        }
        let mut text = format!(
            "Home: {root:?}\nMinimum: {} MiB   ·   {seen} entries   ·   {skipped} unreadable or depth-limited\n\n",
            self.mib
        );
        if timed_out {
            text.push_str("Time limit reached. Showing partial results.\n");
        }
        if largest.is_empty() {
            text.push_str("No matches in the scanned portion.\n");
        }
        for Reverse((bytes, path)) in largest.into_sorted_vec() {
            text.push_str(&format!("{}    {path:?}\n", size(bytes)));
        }
        text.push_str(
            "\nLogical sizes, largest 30 paths only. Hard links may appear more than once.",
        );
        let mut result = Reading::new(format!("{matches} files ≥ {} MiB", self.mib), text);
        if timed_out || skipped > 0 {
            result.status = Status::Partial;
        }
        result
    }
}

fn system() -> Reading {
    let mut sys = System::new();
    sys.refresh_cpu_list(CpuRefreshKind::nothing());
    let os = System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_string());
    let kernel = System::kernel_version().unwrap_or_else(|| "Unavailable".into());
    let cpu = sys
        .cpus()
        .first()
        .map(|cpu| cpu.brand())
        .unwrap_or("Unavailable");
    let mins = System::uptime() / 60;
    Reading::new(
        &os,
        format!(
            "Operating system    {os}\nKernel    {kernel}\nArchitecture    {}\nProcessor    {cpu}\nLogical CPUs    {}\nUptime    {}d {}h {}m",
            System::cpu_arch(),
            sys.cpus().len(),
            mins / 1440,
            mins / 60 % 24,
            mins % 60
        ),
    )
}
fn memory() -> Reading {
    let mut sys = System::new();
    sys.refresh_memory();
    let (total, available) = (sys.total_memory(), sys.available_memory());
    if total == 0 {
        return Reading::unavailable("Cannot read memory counters.");
    }
    let used = total.saturating_sub(available);
    let mut result = Reading::new(
        format!("{} RAM available", size(available)),
        format!(
            "RAM total    {}\nIn use    {}\nAvailable    {}\n\n{}\n\nAvailable RAM includes reclaimable memory.",
            size(total),
            size(used),
            size(available),
            platform::swap(&sys)
        ),
    );
    result.usage = Some(used as f32 / total as f32);
    result
}
fn disk() -> Reading {
    let mut text = String::new();
    let mut result = Reading::unavailable("Cannot locate system volume.");
    let paths = [
        ("System", platform::system_root()),
        ("Home", dirs::home_dir()),
    ];
    let mut count = 0;
    for (name, path) in paths {
        let Some(path) = path else {
            text.push_str(&format!("{name} path unavailable\n"));
            continue;
        };
        text.push_str(&format!("{name}   {path:?}\n"));
        match platform::space(&path) {
            Ok((total, free, used)) if total > 0 => {
                count += 1;
                text.push_str(&format!(
                    "Capacity    {}\nUsed    {}\nAvailable    {}\n\n",
                    size(total),
                    size(used),
                    size(free)
                ));
                if result.usage.is_none() {
                    result.summary = format!("{} free · {name}", size(free));
                    result.usage = Some(used as f32 / total as f32);
                }
            }
            _ => text.push_str("Capacity unavailable\n\n"),
        }
    }
    text.push_str("System and home may share a volume. Reserved space can affect the totals.");
    result.text = text;
    result.status = [Status::Unavailable, Status::Partial, Status::Complete][count];
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_orders_limits_and_ignores_links() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..=31 {
            std::fs::File::create(root.join(format!("file-{i:02}")))
                .unwrap()
                .set_len(1024 * 1024 + i)
                .unwrap();
        }
        std::fs::write(root.join("small"), b"tiny").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("file-31"), root.join("link")).unwrap();
        let task = Task {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
            mib: 1,
        };
        let r = task.scan(root);
        assert_eq!(r.status, Status::Complete);
        assert!(r.summary.starts_with("32 files"));
        assert_eq!(r.text.matches("file-").count(), 30);
        assert!(r.text.find("file-31").unwrap() < r.text.find("file-02").unwrap());
        assert!(!r.text.contains("file-01"));
    }
    #[test]
    fn cancelled_report_has_no_reads() {
        let task = Task {
            cancel: &AtomicBool::new(true),
            progress: &|_| panic!("unexpected read"),
            mib: 100,
        };
        let r = task.run(Check::Report);
        assert_eq!(r.status, Status::Cancelled);
        assert!(r.text.contains("0 of 5"));
    }
    #[test]
    fn report_excludes_file_scan() {
        let task = Task {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
            mib: 100,
        };
        let r = task.run(Check::Report);
        for check in &CARDS[..5] {
            assert!(r.text.contains(check.name()));
        }
        assert!(!r.text.contains(Check::Large.name()));
        assert!(r.text.contains("RAM total"));
    }
}
