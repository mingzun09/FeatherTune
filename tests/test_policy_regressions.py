#!/usr/bin/env python3
"""Focused daemon regressions using a private fake Android filesystem tree."""
from __future__ import annotations

import os
import re
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUSTC = os.environ.get("RUSTC", "/root/.cargo/bin/rustc")


def wait_for(check, timeout=8.0, message="condition"):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.05)
    raise AssertionError(f"timed out waiting for {message}")


class PolicyRegressions(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.build_dir = tempfile.TemporaryDirectory(prefix="feather-policy-build-")
        cls.binary = Path(cls.build_dir.name) / "feather"
        subprocess.run(
            [RUSTC, "--edition", "2021", "-O", str(ROOT / "rust" / "main.rs"), "-o", str(cls.binary)],
            check=True,
        )

    @classmethod
    def tearDownClass(cls):
        cls.build_dir.cleanup()

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="feather-policy-test-")
        self.root = Path(self.temp.name)
        self.fake = self.root / "fake"
        subprocess.run(["sh", str(ROOT / "tests" / "mkfake.sh"), str(self.fake)], check=True, stdout=subprocess.DEVNULL)
        self.data = self.root / "data"
        self.data.mkdir()
        shutil.copy(ROOT / "module" / "etc" / "config.ini", self.data / "config.ini")
        shutil.copy(ROOT / "module" / "etc" / "games.conf", self.data / "games.conf")
        shutil.copy(ROOT / "module" / "etc" / "rules.conf", self.data / "rules.conf")
        (self.data / "games.conf").write_text((self.data / "games.conf").read_text() + "\ncom.test.game\n")
        (self.data / "apps.conf").write_text("")
        (self.data / "labels.conf").write_text("")
        config = (self.data / "config.ini").read_text(encoding="utf-8")
        settings = {
            "enable": 1, "mode": "auto", "auto_game": 1, "game_mode": "official",
            "launch_boost": 1, "boost_ms": 3000, "daemon_pin": 0,
            "thread_opt": 0, "kill_boost": 1, "io_tune": 0, "gpu_tune": 0,
            "charge_ctrl": 0, "accel_ctrl": 0,
        }
        for key, value in settings.items():
            config, n = re.subn(rf"(?m)^{re.escape(key)}=.*$", f"{key}={value}", config)
            if n == 0:
                config += f"\n{key}={value}\n"
        (self.data / "config.ini").write_text(config, encoding="utf-8")

        self.moddir = self.root / "module"
        self.moddir.mkdir()
        self.win_fg = self.data / "window_fg"
        self.win_fg.write_text("com.test.game\n")
        fakebin = self.root / "fakebin"
        fakebin.mkdir()
        dumpsys = fakebin / "dumpsys"
        dumpsys.write_text(
            "#!/bin/sh\ncase \"$*\" in\n"
            "  *window*) [ -s \"$FAKE_WIN_FG\" ] && echo \"mCurrentFocus=Window{ u0 $(cat \"$FAKE_WIN_FG\")/.MainActivity}\" ;;\n"
            "  *activity*) [ -s \"$FAKE_WIN_FG\" ] && echo \"topResumedActivity=ActivityRecord{ u0 $(cat \"$FAKE_WIN_FG\")/.MainActivity}\" ;;\n"
            "esac\nexit 0\n"
        )
        dumpsys.chmod(0o755)

        self.cgroup = self.fake / "sys" / "fs" / "cgroup"
        self.proc = self.fake / "proc"
        self.cpu = self.fake / "sys" / "devices" / "system" / "cpu" / "cpufreq"
        self.original_uclamp = {"top-app": "93.00", "foreground": "84.00", "background": "71.00", "system-background": "62.00"}
        for group, value in self.original_uclamp.items():
            (self.cgroup / group / "cpu.uclamp.max").write_text(value)
        self.env = os.environ.copy()
        self.env.update({
            "FEATHER_DATA": str(self.data),
            "FEATHER_CPU_ROOT": str(self.fake / "sys" / "devices" / "system" / "cpu"),
            "FEATHER_CGROUP_ROOT": str(self.cgroup),
            "FEATHER_CPUCTL_ROOT": str(self.cgroup),
            "FEATHER_SYS_ROOT": str(self.fake / "sys"),
            "FEATHER_PROC_ROOT": str(self.proc),
            "FEATHER_HMBIRD_SYS": str(self.proc / "sys" / "hmbird_II"),
            "FEATHER_MODDIR": str(self.moddir),
            "FEATHER_WR_TRACE": str(self.data / "wr.trace"),
            "FEATHER_HTTP_PORT": str(self._free_port()),
            "FAKE_WIN_FG": str(self.win_fg),
            "PATH": str(fakebin) + os.pathsep + os.environ.get("PATH", ""),
        })
        self.daemon = None

    @staticmethod
    def _free_port():
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            return sock.getsockname()[1]

    def tearDown(self):
        if self.daemon is not None and self.daemon.poll() is None:
            try:
                self._socket_command("stop")
                self.daemon.wait(timeout=3)
            except Exception:
                self.daemon.send_signal(signal.SIGTERM)
                try:
                    self.daemon.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    self.daemon.kill()
                    self.daemon.wait()
        self.temp.cleanup()

    def _start(self, initial_profile="game"):
        self.daemon = subprocess.Popen([str(self.binary), "run"], env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        wait_for(lambda: (self.data / "control.sock").exists(), message="daemon socket")
        self._wait_profile(initial_profile)

    def _socket_command(self, command):
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.settimeout(3)
        sock.connect(str(self.data / "control.sock"))
        sock.sendall((command + "\n").encode())
        sock.shutdown(socket.SHUT_WR)
        chunks = []
        while True:
            part = sock.recv(65536)
            if not part:
                break
            chunks.append(part)
        sock.close()
        return b"".join(chunks).decode(errors="replace")

    def _state(self):
        try:
            return dict(line.split("=", 1) for line in (self.data / "state").read_text().splitlines() if "=" in line)
        except FileNotFoundError:
            return {}

    def _wait_profile(self, profile, timeout=8):
        wait_for(lambda: self._state().get("profile") == profile, timeout, f"profile {profile}")

    def _set_foreground(self, package, pid):
        proc_dir = self.proc / str(pid)
        proc_dir.mkdir(exist_ok=True)
        (proc_dir / "cmdline").write_text(package)
        (self.cgroup / "top-app" / "cgroup.procs").write_text(str(pid))
        self.win_fg.write_text(package + "\n")

    def _caps(self):
        return tuple((self.cpu / policy / "scaling_max_freq").read_text().strip() for policy in ("policy0", "policy6"))

    def test_official_game_releases_daily_cap_and_socket_flood_does_not_tick(self):
        self._start()
        self.assertEqual({g: (self.cgroup / g / "cpu.uclamp.max").read_text().strip() for g in self.original_uclamp}, self.original_uclamp)
        self.assertEqual((self.cpu / "policy0" / "scaling_min_freq").read_text().strip(), "300000")
        self.assertEqual((self.cgroup / "background" / "cpuset.cpus").read_text().strip(), "0-7")
        self.assertEqual((self.proc / "sys" / "hmbird_II" / "frame_per_sec").read_text().strip(), "120")
        self.assertEqual((self.proc / "sys" / "walt" / "sched_boost").read_text().strip(), "1")

        self._set_foreground("com.test.app", 5555)
        for _ in range(10):
            self._socket_command("status")
        time.sleep(0.2)
        self.assertEqual(self._state().get("profile"), "game", "socket requests must not count as debounce ticks")
        self._wait_profile("daily", timeout=7)
        wait_for(lambda: int(self._caps()[0]) < 3628800, timeout=5, message="daily cap after launch boost")
        daily_caps = self._caps()
        self.assertLess(int(daily_caps[0]), 3628800)
        active_uclamp = {g: (self.cgroup / g / "cpu.uclamp.max").read_text().strip() for g in self.original_uclamp}
        self.assertEqual(active_uclamp["background"], "30.00")
        self.assertEqual((self.proc / "sys" / "walt" / "sched_boost").read_text().strip(), "0")
        self.assertEqual(active_uclamp["foreground"], "55.00")

        self._set_foreground("com.test.game", 4242)
        self._wait_profile("game", timeout=4)
        self.assertEqual(self._caps(), ("3628800", "4608000"), "release module-owned daily caps on game entry")
        self.assertEqual((self.proc / "sys" / "walt" / "sched_boost").read_text().strip(), "1")
        self.assertEqual({g: (self.cgroup / g / "cpu.uclamp.max").read_text().strip() for g in self.original_uclamp}, self.original_uclamp)
        self.assertEqual((self.cpu / "policy0" / "scaling_min_freq").read_text().strip(), "300000")
        self.assertEqual((self.cgroup / "background" / "cpuset.cpus").read_text().strip(), "0-7")

    def test_perf_and_restore_preserve_an_external_lower_cap(self):
        self._set_foreground("com.test.app", 5555)
        self._start("daily")
        wait_for(lambda: int((self.cpu / "policy0" / "scaling_max_freq").read_text().strip()) < 3628800, timeout=7, message="daily cap")
        wait_for(lambda: int((self.cpu / "policy0" / "scaling_max_freq").read_text().strip()) == 2611200, timeout=5, message="daily cap after launch boost")

        external_cap = "1900800"
        (self.cpu / "policy0" / "scaling_max_freq").write_text(external_cap)
        response = self._socket_command("mode perf")
        self.assertIn("applied=perf", response)
        self.assertEqual((self.cpu / "policy0" / "scaling_max_freq").read_text().strip(), external_cap, "100% profile must not lift an external lower cap")
        self.assertEqual((self.cpu / "policy6" / "scaling_max_freq").read_text().strip(), "4608000")

        response = self._socket_command("mode daily")
        self.assertIn("applied=daily", response)
        self.assertEqual((self.cpu / "policy0" / "scaling_max_freq").read_text().strip(), external_cap, "a lower profile must not raise an external lower cap")

        result = subprocess.run([str(self.binary), "restore"], env=self.env, text=True, capture_output=True, timeout=4)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((self.cpu / "policy0" / "scaling_max_freq").read_text().strip(), external_cap, "restore_all must preserve the external cap")

    def test_launch_boost_caps_revert_at_monotonic_deadline(self):
        self._set_foreground("com.test.app", 5555)
        self._start("daily")
        daily = lambda: int((self.cpu / "policy0" / "scaling_max_freq").read_text().strip()) < 3628800
        wait_for(daily, timeout=7, message="initial launch boost expiry")
        self._set_foreground("com.test.other", 6666)
        wait_for(lambda: int((self.cpu / "policy0" / "scaling_max_freq").read_text().strip()) == 3628800, timeout=3, message="launch boost cap")
        wait_for(daily, timeout=5, message="launch boost cap restoration")

    def test_restore_rpc_and_stop_only_target_daemon(self):
        self._start()
        result = subprocess.run([str(self.binary), "restore"], env=self.env, text=True, capture_output=True, timeout=4)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("ok=restored", result.stdout)
        wait_for(lambda: self._state().get("profile") == "off", message="restored off state")
        self.assertEqual(self._state().get("cfg_enable"), "0")
        self.assertEqual(self._caps(), ("3628800", "4608000"))
        result = subprocess.run([str(self.binary), "stop"], env=self.env, text=True, capture_output=True, timeout=6)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.daemon.wait(timeout=3)
        self.assertEqual(self._state().get("profile"), "stopped")
        self.assertEqual(self._caps(), ("3628800", "4608000"))

        (self.data / "featherd-daemon.pid").write_text(str(os.getpid()))
        subprocess.run([str(self.binary), "stop"], env=self.env, check=True, timeout=3)
        os.kill(os.getpid(), 0)
        self.assertEqual(self._caps(), ("3628800", "4608000"), "stale/reused PID must not trigger hardware restore")

    def test_disable_marker_restores_then_exits(self):
        self._start()
        (self.moddir / "disable").write_text("")
        self.daemon.wait(timeout=4)
        self.assertEqual(self._state().get("profile"), "stopped")
        self.assertEqual(self._caps(), ("3628800", "4608000"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
