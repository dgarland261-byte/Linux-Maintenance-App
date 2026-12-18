"""Maintenance desktop application. Run with Python 3.10+."""
import sys
sys.dont_write_bytecode = True

import datetime
import os
from pathlib import Path
from queue import Empty, Queue
from threading import Event, Thread

import maintenance as core

CARDS = (*core.REPORT_KEYS, "large")
HINTS = ("OS, processor and uptime", "Capacity and free space", "RAM and virtual memory",
         "Charge and power source" if os.name == "nt" else "Charge, cycles and health",
         "Recent Windows updates" if os.name == "nt" else "Cached APT package lists",
         "Find files by size")
COLORS = ("6551DB", "2374D5", "058778", "208449", "CF7018", "D14B80")
BASE = Path(__file__).resolve().parent


class Session:
    def __init__(self, render):
        self.render = render
        self.history = []
        self.page = "home"
        self.dark = False
        self.mib = 100
        self.note = ""
        self.path = ""
        self.cancel = Event()
        self.events = Queue()

    def go(self, action, path=""):
        if action == "cancel":
            self.cancel.set()
            self.note = "Stopping after the current read…"
        elif self.page == "busy":
            return
        elif action == "theme":
            self.dark = not self.dark
            if self.page == "save":
                self.path = path
        elif action == "clear":
            self.history.clear()
        elif action.startswith("size"):
            self.mib = int(action[4:])
        elif action.startswith("entry"):
            self.index = int(action[5:])
            self.page, self.note = "result", ""
        elif action in core.TITLES:
            self.key, self.page = action, "preview"
        elif action == "run" and self.page == "preview":
            self.cancel = Event()
            self.page, self.note = "busy", "Collecting readings…"
            Thread(target=self.worker, daemon=True).start()
        elif action == "save" and self.page == "result":
            self.path = str(Path.home() / datetime.datetime.now().strftime("maintenance-%Y%m%d-%H%M%S.txt"))
            self.page, self.note = "save", ""
        elif action == "review" and self.page == "save":
            self.path = path
            if Path(path).is_absolute() and not any(c in path for c in "\r\n\0"):
                self.page = "confirm"
            else:
                self.note = "Enter a full path including a new filename."
        elif action == "create" and self.page == "confirm":
            try:
                core.save_new(Path(self.path), self.payload())
                self.note = "Saved " + self.path
            except OSError as exc:
                self.note = f"Could not save: {exc}. Existing files are protected."
            self.page = "result"
        elif action in ("history", "home", "result"):
            self.page, self.note = action, ""
        self.render()

    def payload(self):
        return self.history[self.index][2].details.encode("utf8")

    def worker(self):
        try:
            if self.key == "report":
                result = core.diagnostic_report(self.cancel, self.events.put)[0]
            else:
                result = core.collect(self.key, self.cancel, self.events.put, self.mib * core.MIB)
            if self.cancel.is_set() and result.state != "Cancelled":
                result = core.Result("Cancelled", result.details + "\nCancelled — partial results.", "Cancelled")
        except Exception as exc:
            result = core.Result("Check failed", str(exc), "Failed")
        self.events.put(result)

    def poll(self):
        try:
            while True:
                event = self.events.get_nowait()
                if isinstance(event, str):
                    if not self.cancel.is_set():
                        self.note = event
                    continue
                self.history.insert(0, (self.key, datetime.datetime.now().strftime("%H:%M:%S"), event))
                del self.history[20:]
                self.page, self.index, self.note = "result", 0, ""
                self.render()
                return
        except Empty:
            pass

    def content(self):
        """Shared page model of text, buttons, progress and input controls."""
        if self.page == "history":
            yield "title", "Session history"
            yield "text", "Up to 20 results stay in memory until you close the app or clear history."
            if self.history:
                yield "clear", "Clear history"
            for i, (key, stamp, result) in enumerate(self.history):
                yield f"entry{i}", f"{stamp}    {core.TITLES[key]}    ·    {result.state}"
        elif self.page == "preview":
            yield "title", core.TITLES[self.key]
            yield "text", core.DESCRIPTIONS[self.key]
            if self.key == "large":
                yield "text", f"Home: {Path.home()}    ·    Minimum size"
                for n in (100, 500, 1024):
                    yield f"size{n}", f"{'✓  ' if self.mib == n else ''}{n} MiB"
            yield "run", "Run read-only check"
        elif self.page == "busy":
            yield "title", core.TITLES[self.key]
            yield "progress", self.note
            yield "cancel", "Cancel check"
        elif self.page == "result":
            key, stamp, result = self.history[self.index]
            yield "title", core.TITLES[key]
            yield "text", f"{stamp}   ·   {result.state}   ·   {result.summary}"
            if result.percent is not None:
                yield "meter", result.percent
            if key == "report":
                yield "save", "Save report"
            yield key, "Run again"
            if self.note:
                yield "text", self.note
            yield "details", result.details
        elif self.page == "save":
            yield "title", "Save report"
            yield "text", "Choose a new file in a private local folder."
            yield "input", self.path
            yield "text", self.note
            yield "review", "Review path"
            yield "result", "Cancel"
        elif self.page == "confirm":
            yield "title", "Create this report?"
            privacy = "Inherits folder permissions" if os.name == "nt" else "Private permissions (0600)"
            yield "text", f"{self.path}\n\n{len(self.payload())} bytes · {privacy}\nReview personal details before sharing. Existing files are never replaced."
            yield "create", "Create report"
            yield "result", "Cancel"


if __name__ == "__main__":
    sys.modules["app"] = sys.modules[__name__]
    if os.name == "nt":
        from windows_ui import run
    else:
        if os.geteuid() == 0:
            raise SystemExit("Run Maintenance as a normal desktop user.")
        from linux_ui import run
    run()
