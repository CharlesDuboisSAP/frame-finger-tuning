"""PC management entry point. Only the fixed actions below are exposed over SSH."""
import fcntl, hashlib, io, json, os, platform, re, signal, subprocess as sp, sys, tarfile, tempfile, time
from pathlib import Path

VERSION = '0.5.3'
LEGACY = {
    'ab501a32819b6f5057511cea389fb8a8294b2ee17e1936b2f2380530baccfec6':'0.4.1',
    '433e1685fc2fa8a99d9cf02c73cf3a7ab084933ebbd8c86a5832ef3b1a624ad3':'0.5.0',
    '1ccc71136aca7abe553bce259cfd5a49d3ab0fe0e748de940fdd8b40aa47d55d':'0.5.1',
}
HOME=Path.home()
ROOT=HOME/'.local/share/frame-finger-release'
STATE=ROOT/'state/settings-ui'
DRIVER=ROOT/'frame_finger_correction'
LIB=DRIVER/'bin/linuxarm64/driver_frame_finger_correction.so'
DISABLED=STATE/'pc-disabled.json'

class Problem(Exception):pass

def require(test,code='invalid'):
    if not test: raise Problem(code)

def call(*args,timeout=25):
    return sp.run(args,capture_output=True,timeout=timeout)

def digest(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def streaming():
    return call('pgrep','-u',str(os.getuid()),'-x','vrlinkrunthread').returncode==0

def active():return call('systemctl','--user','is-active','--quiet','steamvr.service').returncode==0

def registrations():
    path=HOME/'.config/openvr/openvrpaths.vrpath'
    if not path.exists():return 0
    vr=json.loads(path.read_text())
    return sum(Path(d)==DRIVER for d in vr.get('external_drivers',[]))

def check_release():
    for p in [ROOT,STATE,LIB,ROOT/'selection.json',DISABLED]:require(p.resolve()==p)
    if not (ROOT/'selection.json').exists():
        require(not DRIVER.exists() and not registrations(),'incomplete')
        return None,'none'
    rid=json.loads((ROOT/'selection.json').read_text())['current']
    require(re.fullmatch('[a-f0-9]{64}',rid))
    folder=ROOT/'releases'/rid
    require(folder.resolve()==folder)
    files=json.loads((folder/'payload.json').read_text())
    require(hashlib.sha256(json.dumps(files,sort_keys=True).encode()).hexdigest()==rid)
    require(all(Path(n).name==n and not (folder/n).is_symlink() and digest(folder/n)==h for n,h in files.items()),'incomplete')
    require(digest(LIB)==files['driver_frame_finger_standalone.so'] and registrations()==1 and (ROOT/'dashboard.vrmanifest').is_file(),'incomplete')
    version=re.search(r"^FRAME_FINGER_VERSION = '([0-9]+\.[0-9]+\.[0-9]+)'$",(folder/'launch-frame-release.py').read_text(),re.M)
    return folder,version[1] if version else LEGACY.get(rid,'unknown')

def panels():
    for proc in Path('/proc').glob('[0-9]*'):
        try:
            if proc.stat().st_uid!=os.getuid():continue
            exe=(proc/'exe').resolve()
            if exe.name=='frame-finger-settings-beta' and exe.parent.parent==ROOT/'releases' and str(STATE/'preferences.txt').encode() in (proc/'cmdline').read_bytes().split(b'\0'):
                yield int(proc.name),exe.parent
        except OSError:continue

def close_panel():
    for pid,_ in panels():
        try:os.kill(pid,signal.SIGTERM)
        except ProcessLookupError:pass
    if STATE.exists():
        with (STATE/'session.lock').open('a') as f:
            for _ in range(55):
                try:fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB);return
                except BlockingIOError:time.sleep(.1)
            raise Problem('busy')

def save(p,body):
    with tempfile.NamedTemporaryFile(dir=p.parent,delete=False) as f:
        f.write(body);f.flush();os.fsync(f.fileno())
    os.replace(f.name,p)

def loaded(folder):
    heartbeat=STATE/'ui-heartbeat.txt'
    return folder is not None and any(path==folder for _,path in panels()) and heartbeat.exists() and 0<=time.time()-heartbeat.stat().st_mtime<3

def restart_and_verify(uninstall):
    started=time.time()
    require(call('systemctl','--user','restart','steamvr.service',timeout=65).returncode==0,'restart')
    folder,_=check_release()
    for _ in range(40):
        if active():
            if uninstall and folder is None and not registrations():return
            if not uninstall and loaded(folder) and (STATE/'curl-status.txt').is_file():
                status=(STATE/'curl-status.txt').read_text()
                if 'linked=true' in status and (STATE/'curl-status.txt').stat().st_mtime>=started and (STATE/'ui-heartbeat.txt').stat().st_mtime>=started:return
        time.sleep(1)
    raise Problem('verify')

def extract(tmp,body,expected):
    require(hashlib.sha256(body).hexdigest()==expected,'archive')
    with tarfile.open(fileobj=io.BytesIO(body)) as archive:
        for m in archive:
            require(m.isfile() and Path(m.name).name==m.name and m.size<32000000,'archive')
            (tmp/m.name).write_bytes(archive.extractfile(m).read())

def supported():
    require(platform.machine()=='aarch64' and os.getuid()!=0 and Path('/opt/steamvr/bin/linuxarm64/vrpathreg').is_file(),'device')

def manage(action,permit,expected):
    supported()
    folder,version=check_release()
    if action=='query':return dict(version=version,disabled=DISABLED.exists(),stream=streaming(),running=loaded(folder),steam=active())
    require(action in ('install','disable','enable','uninstall'))
    if action in ('disable','uninstall') and not folder:return dict(version='none')
    if action=='enable' and not folder:raise Problem('absent')
    if action=='disable':
        require(permit or not streaming(),'stream')
        if not DISABLED.exists():
            mode=int((STATE/'curl-mode.txt').read_text().strip());require(0<=mode<=14 and mode&3!=3)
            save(DISABLED,json.dumps({'mode':mode}).encode())
        save(STATE/'curl-mode.txt',b'0\n');close_panel()
        return dict(version=version,disabled=True)
    if version not in ('none','unknown') and tuple(map(int,version.split('.')))>tuple(map(int,VERSION.split('.'))) and action=='install':raise Problem('newer')
    body=sys.stdin.buffer.read(16000000)
    require(hashlib.sha256(body).hexdigest()==expected,'archive')
    if not active():
        require(call('systemctl','--user','start','steamvr.service',timeout=55).returncode==0,'start')
        time.sleep(3)
    with tempfile.TemporaryDirectory(prefix='FrameSetup-') as tmp:
        tmp=Path(tmp);extract(tmp,body,expected)
        packaged=json.loads((tmp/'payload.json').read_text());rid=hashlib.sha256(json.dumps(packaged,sort_keys=True).encode()).hexdigest()
        same=bool(folder and folder.name==rid and (STATE/'reference.bin').is_file() and (STATE/'reference.bin').stat().st_size==3968)
        if ((action=='install' and same) or action=='enable') and not DISABLED.exists() and loaded(folder):return dict(version=version,unchanged=True)
        require(permit or not streaming(),'stream')
        if action=='uninstall':
            close_panel()
            require(call('python3',str(tmp/'stage-frame-release.py'),'uninstall',timeout=50).returncode==0,'remove')
            for name in ['curl-fresh-install','pc-disabled.json']:(STATE/name).unlink(missing_ok=True)
            (ROOT/'curl-backup.json').unlink(missing_ok=True)
            unit=HOME/'.config/systemd/user/framecurl-auto.service'
            if unit.is_file() and not unit.is_symlink() and '# FrameCurlAuto v1' in unit.read_text():
                require(call('systemctl','--user','disable','--now',unit.name).returncode==0,'remove')
        else:
            if action=='install' and not same:
                result=call('sh',str(tmp/'quick.sh'),'install',timeout=100)
                if result.returncode:
                    raise Problem('reference' if b'reference data missing' in result.stderr else 'install')
            selected,version=check_release()
            require(selected and (action=='enable' or selected.name==rid),'install')
            if DISABLED.exists():
                mode=json.loads(DISABLED.read_bytes())['mode'];require(type(mode) is int and 0<=mode<=14 and mode&3!=3)
                save(STATE/'curl-mode.txt',f'{mode}\n'.encode());DISABLED.unlink()
            unit=HOME/'.config/systemd/user/framecurl-auto.service'
            if unit.is_file() and not unit.is_symlink() and '# FrameCurlAuto v1' in unit.read_text():
                require(call('systemctl','--user','enable',unit.name).returncode==0,'start')
            if (tmp/'frame-release-dashboard').is_file():
                helper=tmp/'frame-release-dashboard';helper.chmod(0o700)
                require(sp.run([helper,'enable',ROOT/'dashboard.vrmanifest'],env=dict(os.environ,LD_LIBRARY_PATH='/opt/steamvr/bin/linuxarm64'),capture_output=True,timeout=16).returncode==0,'dashboard')
        restart_and_verify(action=='uninstall')
        return dict(version=check_release()[1],restarted=True)

def main():
    os.umask(0o077)
    try:
        action,allow,digest_arg=sys.argv[1:]
        reply=manage(action,allow=='confirmed',digest_arg)
    except Problem as err:reply={'error':str(err)}
    except sp.TimeoutExpired:reply={'error':'timeout'}
    except Exception:reply={'error':'invalid'}
    print(json.dumps(reply,separators=(',',':')))
if __name__=='__main__':main()
