import os
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

import maintenance as core
from app import Session


class TestMaintenance(unittest.TestCase):
    def test_preview_history(self):
        s = Session(lambda: None)
        for key in ("memory", "disk", "system"):
            s.go(key)
            self.assertEqual(s.page, "preview")
            s.go("run")
            end = time.monotonic() + 15
            while s.page == "busy" and time.monotonic() < end:
                time.sleep(.02)
                s.poll()
            self.assertEqual(s.page, "result")
            self.assertEqual(s.history[0][2].state, "Complete")
        self.assertEqual(len(s.history), 3)
        s.go("entry2")
        self.assertEqual(s.history[s.index][0], "memory")

    def test_report_scope(self):
        with patch.object(core, "collect", return_value=core.Result("ready", "ok")) as collect:
            report, sections = core.diagnostic_report(threading.Event(), lambda msg: None)
            self.assertEqual(tuple(sections), core.REPORT_KEYS)
            self.assertNotIn("large", sections)
            self.assertEqual(report.state, "Complete")
            self.assertEqual(collect.call_count, 5)

    def test_cancel(self):
        stop = threading.Event()
        stop.set()
        result, sections = core.diagnostic_report(stop, lambda msg: None)
        self.assertEqual(result.state, "Cancelled")
        self.assertFalse(sections)

    def test_scan(self):
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder)
            for i in range(5):
                (p / f"file{i}").write_bytes(bytes(i))
            if os.name != "nt":
                (p / "link").symlink_to(p / "file4")
            r = core.large_files(p, minimum=2, limit=2)
            self.assertIn("file4", r.details)
            self.assertNotIn("file2", r.details)
            self.assertLess(r.details.index("file4"), r.details.index("file3"))

    def test_private_save(self):
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder) / "new.txt"
            s = Session(lambda: None)
            s.history.append(("report", "now", core.Result("ready", "test")))
            s.go("entry0")
            s.go("save")
            s.go("review", str(p))
            self.assertFalse(p.exists())
            s.go("create")
            self.assertEqual(p.read_bytes(), b"test")
            if os.name != "nt":
                self.assertEqual(p.stat().st_mode & 0o077, 0)
            with self.assertRaises(FileExistsError):
                core.save_new(p, b"overwrite")

    @unittest.skipIf(os.name == "nt", "Linux sysfs")
    def test_health_units(self):
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder) / "BAT0"
            p.mkdir()
            for key, val in dict(type="Battery", energy_full="80", charge_full_design="100").items():
                (p / key).write_text(val)
            self.assertNotIn("80.0%", core.battery_info(p.parent).details)
            (p / "energy_full_design").write_text("100")
            self.assertIn("80.0%", core.battery_info(p.parent).details)
