"""Frame-local UI and correction lifetime. No PC connection or PC proof relay."""
import importlib.util
import logging
from logging.handlers import RotatingFileHandler
import os
import signal
import sys
import re
import subprocess
import time
import tempfile
from pathlib import Path

BASE = Path('/home/steamos/.local/share/frame-controller-recovery/paths-off-20261023')
log = logging.getLogger('frame-finger')
NOV_DRIVER_HASH = '430d6bfe8abd919121a26b4539fea67c7f3739458eeb5233307a0c20b96f6821'
DRIVER_HASH = 'd4cfa8f58ed56b845e143c1e0cf7206e7a4d0b7c3d7e5cd5c8986784519cd41d'


def write_issue(code):
    directory = BASE / 'settings-ui'
    fd, name = tempfile.mkstemp(prefix='.startup-issue-', dir=directory)
    try:
        with os.fdopen(fd, 'w', encoding='ascii') as output:
            output.write(code + '\n')
        os.replace(name, directory / 'startup-issue.txt')
    finally:
        if os.path.exists(name):
            os.unlink(name)


def write_diagnostics(state, lines):
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(mode='w',dir=state,delete=False) as output:
            tmp = Path(output.name)
            output.write('\n'.join(lines)+'\n')
        os.replace(tmp,state/'reference-status.txt')
    except OSError as error:
        log.warning("Could not save reference diagnostics, errno=%s",error.errno)
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


def retry_references(ui, stopping, release):
    # Run OpenVR in a separate short-lived client. Keep the overlay responsive
    # and stop polling as soon as the driver accepts the complete cache.
    state = BASE/'settings-ui'
    pending = state/'reference-pending'
    attempt, delay, due = 0, 2, time.monotonic()+1
    proc = None
    def stop_worker():
        if proc is not None and proc.poll() is None:
            proc.kill()
            proc.wait()
    try:
        while ui.poll() is None and not stopping():
            now = time.monotonic()
            if proc is None and now < due:
                time.sleep(.25)
                continue
            if proc is None:
                try:
                    status = (state/'curl-status.txt').read_text().split()
                except OSError:
                    status = []
                if 'refs_ready=true' in status and (state/'reference.bin').is_file():
                    pending.unlink(missing_ok=True)
                    return
                if 'refs_ready=false' not in status and not pending.exists():
                    due = now+2
                    continue
                pending.touch(exist_ok=True)
                attempt += 1
                started = now
                try:
                    proc = subprocess.Popen([sys.executable,'-B',str(release/'reference.py'),str(state/'reference.bin')],
                        stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
                except OSError as exc:
                    write_diagnostics(state,[f'FFT1 ref-retry {min(attempt,999999)} 0 os',
                                             f'FFT1 ref-spawn {exc.errno or 1} 0 os'])
                    log.warning('Reference worker start failed, retry=%d',attempt)
                    due=now+delay
                    delay=min(60,delay*2)
                    continue
            expired = False
            try:
                _, errors = proc.communicate(timeout=.25)
            except subprocess.TimeoutExpired:
                if time.monotonic()-started < 8:
                    continue
                expired = True
                stop_worker()
                _, errors = proc.communicate()
            ms = int((time.monotonic()-started)*1000)
            rc = 124 if expired else proc.returncode
            proc = None
            reason = 'timeout' if expired else 'ok' if rc==0 else 'poses'
            lines = [f'FFT1 ref-retry {min(attempt,999999)} {ms} {reason}']
            for line in errors.splitlines():
                if re.fullmatch(rb'FFT1 ref-[a-z0-9-]{1,26} -?\d{1,4} \d{1,6} (ok|invalid|openvr|os)',line):
                    lines.append(line.decode('ascii'))
            lines.append(f'FFT1 ref-worker {rc} {ms} {reason}')
            write_diagnostics(state,lines)
            if not rc or attempt<=3 or attempt%10==0:
                log.info('Reference capture %s', ' | '.join(lines))
            # Even if the Python checks passed, wait for native acknowledgement.
            due=time.monotonic()+(1 if rc==0 and attempt==1 else delay)
            delay=min(60,delay*2)
    finally:
        stop_worker()
        if proc is not None and proc.stderr:proc.stderr.close()


def wait_for_ui(ui, stopping, release=None):
    if release is not None:
        try:
            retry_references(ui,stopping,release)
        except OSError as exc:
            log.warning('Reference worker stopped, OS error %s',exc.errno)
    while ui.poll() is None and not stopping():
        time.sleep(.25)


def experimental_driver_loaded(library, expected_hash):
    if library.is_symlink() or not library.is_file():
        return False
    import hashlib
    with library.open('rb') as stream:
        info = os.fstat(stream.fileno())
        if hashlib.file_digest(stream, 'sha256').hexdigest() != expected_hash:
            return False
    pids = subprocess.run(['pgrep', '-x', 'vrserver'], check=False, capture_output=True, text=True).stdout.split()
    if len(pids) != 1:
        return False
    with Path(f'/proc/{pids[0]}/maps').open(encoding='utf-8') as maps:
        for line in maps:
            fields = line.split()
            if len(fields) == 6 and fields[5] == str(library) and 'x' in fields[1] and int(fields[4]) == info.st_ino:
                return True
    return False


def main(release=None):
    spec = importlib.util.spec_from_file_location('frame_agent', (release or BASE) / 'frame-finger-beta-agent.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    if release:
        import json
        manifest = json.loads((release / 'payload.json').read_text())
        module.BASE = BASE
        module.LIB = release.parent.parent / 'frame_finger_correction/bin/linuxarm64/driver_frame_finger_correction.so'
    agent = module.Agent()
    agent.driver_hash = DRIVER_HASH
    agent.build_marker = 'standalone_v1'
    if release:
        agent.driver_hash = manifest['driver_frame_finger_standalone.so']
        agent.ui_hash = manifest['frame-finger-settings-beta']
        agent.ui_path = lambda: release / agent.ui_name
    trial = not release and module.LIB.is_file() and module.hashlib.sha256(module.LIB.read_bytes()).hexdigest() == NOV_DRIVER_HASH
    if trial:
        agent.driver_hash = NOV_DRIVER_HASH
        agent.strict_mapping = True
    env = dict(os.environ, LD_LIBRARY_PATH='/opt/steamvr/bin/linuxarm64')
    stopping = False

    def stop_requested(_signal, _frame):
        nonlocal stopping
        stopping = True

    signal.signal(signal.SIGTERM, stop_requested)
    signal.signal(signal.SIGINT, stop_requested)
    application = release / agent.ui_name if release else BASE / 'bounded-scalar-candidate' / agent.ui_name
    # Verify before executing, including in the interval before native preparation.
    import hashlib
    if application.is_symlink() or hashlib.sha256(application.read_bytes()).hexdigest() != agent.ui_hash:
        raise RuntimeError('Unknown UI executable')
    write_issue('')
    ui = subprocess.Popen([str(application), '--profile', str(BASE / 'settings-ui/preferences.txt'),
                           '--show-dashboard'] + (['--start-off'] if trial else []), env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 10
        while ui.poll() is None and not stopping and time.monotonic() < deadline:
            if agent.ui_info().get('alive'):
                break
            time.sleep(.1)
        if stopping:
            return
        if ui.poll() is not None or not agent.ui_info().get('alive'):
            raise RuntimeError(f'UI did not become ready (exit={ui.poll()})')
        if release:
            # This release has its own native run-time validation and lifecycle.
            # The legacy fixed-fingerprint supervisor cannot start this route.
            try:
                present = experimental_driver_loaded(module.LIB, agent.driver_hash)
            except OSError as error:
                present = False
                log.warning('Could not confirm loaded experimental driver: %s', error)
            if not present:
                write_issue('RESTART_REQUIRED')
                log.warning('Experimental release driver not loaded')
            else:
                log.info('Experimental release driver loaded; native compatibility checks govern correction')
            wait_for_ui(ui, lambda: stopping, release)
            return
        try:
            agent.prepare(reuse_ui=True)
            log.info("Correction session prepared")
        except Exception as error:
            # Keep the VR screen usable, including CLOSE, rather than flash and exit.
            log.warning("Startup blocked: %s", error)
            code = 'RESTART_REQUIRED' if 'Beta not loaded' in str(error) else 'START_FAILED'
            write_issue(code)
            agent.close()
            wait_for_ui(ui, lambda: stopping)
        else:
            previous = None
            while ui.poll() is None and not stopping:
                state = agent.check()
                summary = (state['attached'], state['finished'])
                if summary != previous:
                    log.info("Correction hook attached=%s restored=%s", *summary)
                    previous = summary
                if state['ui_closed'] or state['finished']:
                    break
                time.sleep(.25)
    finally:
        # Close UI first so callback expiry also protects against supervisor failure.
        if ui.poll() is None:
            ui.terminate()
            try:
                ui.wait(timeout=3)
            except subprocess.TimeoutExpired:
                ui.kill()
                ui.wait()
        agent.close()
        log.info("Frame-only session ended; correction stopped")


if __name__ == '__main__':
    handler = RotatingFileHandler(BASE / 'settings-ui/standalone.log', maxBytes=256 * 1024,
                                  backupCount=2, encoding='utf-8')
    handler.setFormatter(logging.Formatter('%(asctime)s %(levelname)s %(message)s'))
    log.addHandler(handler)
    log.setLevel(logging.INFO)
    try:
        main()
    except Exception:
        log.exception("Session failed")
        raise SystemExit(1)
