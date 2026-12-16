"""Registration must not read SteamVR binaries or check a system version."""
import importlib.util
import sys, types
if sys.platform=='win32':
    sys.modules.setdefault('fcntl',types.SimpleNamespace(LOCK_NB=1,LOCK_EX=2,flock=lambda *args:None))
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('stage', Path(__file__).with_name('stage-frame-release.py'))
stage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stage)


class ExperimentalRegistrationTests(unittest.TestCase):
    def test_no_runtime_version_gate(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            release = root / 'releases' / 'test'
            release.mkdir(parents=True)
            driver = release / 'driver_frame_finger_standalone.so'
            driver.write_bytes(b'/.local/share/frame-finger-release/state/')
            with patch.object(stage, 'digest', side_effect=AssertionError), patch.object(stage.subprocess, 'run') as run:
                run.side_effect = [subprocess.CompletedProcess([], 1), subprocess.CompletedProcess([], 1),
                                   subprocess.CompletedProcess([], 0)]
                stage.driver_command(root, 'register', 'test')
                self.assertEqual([call.args[0][1] for call in run.call_args_list],
                                 ['finddriver', 'finddriver', 'adddriver'])


if __name__ == '__main__':
    unittest.main()
