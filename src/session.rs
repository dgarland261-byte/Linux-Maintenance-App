use crate::checks::{Check, Reading, Task};
use std::{
    collections::VecDeque,
    fs::OpenOptions,
    io::{self, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    History,
    Preview(Check),
    Busy(Check),
    Detail(usize),
    Save(usize),
    Confirm(usize),
}
pub struct Entry {
    pub check: Check,
    pub time: String,
    pub result: Reading,
}
enum Message {
    Progress(String),
    Done(Reading),
}
struct Job {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Message>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Session {
    pub page: Page,
    pub history: VecDeque<Entry>,
    pub dark: bool,
    pub note: String,
    pub path: String,
    pub mib: u64,
    job: Option<Job>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            page: Page::Home,
            history: VecDeque::new(),
            dark: false,
            note: String::new(),
            path: String::new(),
            mib: 100,
            job: None,
        }
    }
}
impl Session {
    pub fn go(&mut self, page: Page) {
        if self.job.is_some() {
            return;
        }
        self.note.clear();
        if let Page::Save(_) = page {
            let folder = dirs::document_dir()
                .filter(|p| p.is_dir())
                .or_else(dirs::home_dir)
                .unwrap_or_default();
            self.path = folder
                .join(
                    chrono::Local::now()
                        .format("maintenance-%Y%m%d-%H%M%S.txt")
                        .to_string(),
                )
                .display()
                .to_string();
        }
        self.page = page;
    }
    pub fn start(&mut self) {
        let Page::Preview(key) = self.page else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            cancel: cancel.clone(),
            rx,
        });
        self.page = Page::Busy(key);
        self.note = "Collecting readings…".into();
        let mib = self.mib;
        thread::spawn(move || {
            let progress = |message| {
                let _ = tx.send(Message::Progress(message));
            };
            let result = Task {
                cancel: &cancel,
                progress: &progress,
                mib,
            }
            .run(key);
            let _ = tx.send(Message::Done(result));
        });
    }
    pub fn stop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
            self.note = "Stopping after the current read…".into();
        }
    }
    pub fn poll(&mut self) -> bool {
        let Page::Busy(key) = self.page else {
            return false;
        };
        let Some(job) = &self.job else { return false };
        let mut changed = false;
        let result = loop {
            match job.rx.try_recv() {
                Ok(Message::Progress(msg)) => {
                    if !job.cancel.load(Ordering::Relaxed) {
                        self.note = msg;
                        changed = true;
                    }
                }
                Ok(Message::Done(result)) => break result,
                Err(mpsc::TryRecvError::Empty) => return changed,
                Err(mpsc::TryRecvError::Disconnected) => {
                    break Reading::unavailable("The check stopped unexpectedly.");
                }
            }
        };
        self.job = None;
        self.history.push_front(Entry {
            check: key,
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            result,
        });
        self.history.truncate(20);
        self.go(Page::Detail(0));
        true
    }
    pub fn submit_path(&mut self) {
        if let Page::Save(i) = self.page {
            if Path::new(&self.path).is_absolute() && !self.path.contains(['\n', '\r']) {
                self.go(Page::Confirm(i));
            } else {
                self.note = "Enter a full path including a new filename.".into();
            }
        }
    }
    pub fn save(&mut self) {
        if let Page::Confirm(i) = self.page {
            let result = write_new(Path::new(&self.path), &self.history[i].result.text);
            self.go(Page::Detail(i));
            self.note = match result {
                Ok(()) => format!("Saved to {}", self.path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    "File already exists. Choose another name.".into()
                }
                Err(e) => format!("Save failed: {e}. A new file may be incomplete."),
            };
        }
    }
    pub fn confirmation(&self, i: usize) -> String {
        let privacy = if cfg!(windows) {
            "The file inherits folder permissions. Use a private folder."
        } else {
            "Private file (0600 or stricter)."
        };
        format!(
            "Create a new text file here?\n\n{}\n\n{} bytes · {privacy}\nReview personal details before sharing. Existing files are never replaced.",
            self.path,
            self.history[i].result.text.len()
        )
    }
}

fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::Status;
    use std::time::{Duration, Instant};
    #[test]
    fn checks_need_preview_and_retain_history() {
        let mut s = Session::default();
        s.start();
        assert!(s.job.is_none());
        for key in [Check::Memory, Check::System, Check::Disk] {
            s.go(Page::Preview(key));
            s.start();
            s.go(Page::Home);
            assert!(s.page == Page::Busy(key));
            let start = Instant::now();
            while s.page == Page::Busy(key) {
                s.poll();
                assert!(start.elapsed() < Duration::from_secs(10));
                thread::sleep(Duration::from_millis(5));
            }
            assert!(s.page == Page::Detail(0));
            assert_eq!(s.history[0].result.status, Status::Complete);
        }
        assert_eq!(s.history.len(), 3);
        assert!(s.history[2].result.text.contains("RAM total"));
    }
    #[test]
    fn confirm_before_create_and_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.txt");
        let mut s = Session::default();
        s.history.push_back(Entry {
            check: Check::Report,
            time: String::new(),
            result: Reading::unavailable("Sample"),
        });
        s.go(Page::Save(0));
        s.path = "relative".into();
        s.submit_path();
        assert!(s.page == Page::Save(0));
        s.path = path.display().to_string();
        s.submit_path();
        assert!(!path.exists());
        s.go(Page::Detail(0));
        s.save();
        assert!(!path.exists());
        s.go(Page::Save(0));
        s.path = path.display().to_string();
        s.submit_path();
        s.save();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Sample");
        assert!(write_new(&path, "replacement").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Sample");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(write_new(&link, "replacement").is_err());
        }
    }
}
