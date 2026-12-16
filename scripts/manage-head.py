"""PC management entry point. Only the fixed actions below are exposed over SSH."""
import shutil, fcntl, hashlib, io, json, os, platform, re, signal, subprocess as sp, sys, tarfile, tempfile, time
from pathlib import Path

VERSION = '0.5.4'
LEGACY = {
    'ab501a32819b6f5057511cea389fb8a8294b2ee17e1936b2f2380530baccfec6':'0.4.1',
    '433e1685fc2fa8a99d9cf02c73cf3a7ab084933ebbd8c86a5832ef3b1a624ad3':'0.5.0',
    '1ccc71136aca7abe553bce259cfd5a49d3ab0fe0e748de940fdd8b40aa47d55d':'0.5.1',
    '81a855032f51fd0b623ccc602a96f56f4cefec32c937661f1f8939c85a82f39b':'0.5.2',
    'd94701e13da4660d08904a1a57d480049e9247c135f7e8fe43d4792d355ee2e5':'0.5.3',
    '02e98d829a6e7cfe066b7c6cd3d67dcf5466456dc08f04b3d46aaf0041d05f35':'0.5.4',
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

def trace(step,code=0,ms=0,reason='ok'):
    if __name__=='__main__':
        print('FFT1',step,code,ms,reason,file=sys.stderr,flush=True)

def reason_for(stderr):
    lower=(stderr or b'').lower()
    for marker,reason in ((b'permission denied','permission'),(b'no space left','space'),
                          (b'no such file','missing'),(b'read-only','readonly'),
                          (b'driver already','conflict'),(b'legacy driver','conflict'),
                          (b'reference data missing','poses'),(b'openvr','openvr'),
                          (b'timed out','timeout'),(b'busy','busy')):
        if marker in lower:return reason
    return 'failed'

def execute(step,args,timeout,**options):
    start=time.monotonic()
    try:
        result=sp.run(args,capture_output=True,timeout=timeout,**options)
    except sp.TimeoutExpired:
        trace(step,124,timeout*1000,'timeout')
        raise
    except OSError as err:
        trace(step,err.errno or 1,0,'os')
        raise
    if step in ('install','uninstall'):
        for line in (result.stderr or b'').splitlines():
            match=re.fullmatch(rb'FFT1 ([a-z_-]{1,32}) (-?\d{1,3}) (\d{1,6}) ([a-z]{1,16})',line)
            if match:trace(*(x.decode('ascii') for x in match.groups()))
    normal=result.returncode==0 or (step in ('stream','active','enabled') and result.returncode in (1,3))
    trace(step,result.returncode,int((time.monotonic()-start)*1000),'ok' if normal else reason_for(result.stderr))
    return result

def call(*args,timeout=25):
    cmd=Path(args[0]).name
    if cmd=='systemctl':
        step={'is-active':'active','is-enabled':'enabled','restart':'restart',
              'start':'start','enable':'service-enable','disable':'service-disable'}[args[2]]
    elif cmd=='vrpathreg':step=args[1]
    elif cmd=='python3':step='reference' if Path(args[1]).name=='reference.py' else 'uninstall'
    elif cmd=='pgrep':step='stream'
    else:step='install'
    return execute(step,args,timeout)

def digest(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def streaming():
    return call('pgrep','-u',str(os.getuid()),'-x','vrlinkrunthread').returncode==0

def active():return call('systemctl','--user','is-active','--quiet','steamvr.service').returncode==0

def registrations():
    path=HOME/'.config/openvr/openvrpaths.vrpath'
    if not path.exists():return 0
    try:
        entries=json.loads(path.read_text()).get('external_drivers')
        if entries is None:return 0
        require(isinstance(entries,list),'registry')
        return sum(isinstance(d,str) and Path(d)==DRIVER for d in entries)
    except (OSError, ValueError, AttributeError):
        raise Problem('registry')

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
    require(all(Path(n).name==n and not (folder/n).is_symlink() and (folder/n).is_file() and digest(folder/n)==h for n,h in files.items()),'incomplete')
    require(LIB.is_file() and digest(LIB)==files['driver_frame_finger_standalone.so'] and registrations()==1 and (ROOT/'dashboard.vrmanifest').is_file(),'incomplete')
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
        require(not (STATE/'session.lock').is_symlink(),'path')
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
    trace('heartbeat',1,40000,'failed')
    raise Problem('verify')

def extract(tmp,body,expected):
    require(hashlib.sha256(body).hexdigest()==expected,'archive')
    with tarfile.open(fileobj=io.BytesIO(body)) as archive:
        for m in archive:
            require(m.isfile() and Path(m.name).name==m.name and m.size<32000000,'archive')
            (tmp/m.name).write_bytes(archive.extractfile(m).read())

def supported():
    require(platform.machine()=='aarch64' and os.getuid()!=0 and Path('/opt/steamvr/bin/linuxarm64/vrpathreg').is_file(),'device')

def desktop():
    return HOME/'.local/share/applications/frame-finger-correction.desktop'

def has_install():
    # Both upstream projects use this exact driver, desktop entry and release root.
    return bool(registrations() or desktop().exists() or any((ROOT/n).exists() for n in
        ('selection.json','dashboard.vrmanifest','dashboard-launch','frame_finger_correction','curl-backup.json'))
        or any((ROOT/'releases').glob('[a-f0-9]'*64)))

def current_install(rid):
    # Failure here is a repair request, never a reason to reject an upgrade.
    try:
        if not rid or DISABLED.exists() or (STATE/'pending-restart').exists():return False
        selected=json.loads((ROOT/'selection.json').read_text())['current']
        if selected!=rid:return False
        folder,version=check_release()
        ref=STATE/'reference.bin'
        descriptor=json.loads((DRIVER/'driver.vrdrivermanifest').read_text())
        manifest=json.loads((ROOT/'dashboard.vrmanifest').read_text())
        app=manifest['applications'][0]
        return bool(folder and version==VERSION and ref.is_file() and ref.stat().st_size==3968
                    and not ref.is_symlink() and (ROOT/'dashboard-launch').is_file()
                    and app['app_key']=='frame.finger.correction.release'
                    and app['binary_path_linux_arm']==str(ROOT/'dashboard-launch')
                    and desktop().is_file() and '# Frame Finger Correction release launcher' in desktop().read_text().splitlines()
                    and descriptor.get('name')=='frame_finger_correction'
                    and descriptor.get('alwaysActivate') is True and (STATE/'curl-mode.txt').is_file())
    except (Problem,OSError,ValueError,KeyError,IndexError,TypeError,AttributeError,RuntimeError):
        return False

def peer_ready(meta):
    base=HOME/'.local/share/framecurl-auto'
    unit=HOME/'.config/systemd/user/framecurl-auto.service'
    ident=meta.get('id','')
    if not re.fullmatch('[a-f0-9]{32}',ident):return False
    try:
        path=base/'pairs'/ident
        return (path.is_file() and not path.is_symlink() and path.stat().st_size==32
                and (base/'leaf.pem').is_file() and (base/'leaf.key').is_file()
                and (base/'port').read_text().strip()==str(meta.get('port'))
                and digest(base/'auto-host.py')==meta.get('host')
                and digest(base/'send-hand.py')==meta.get('sender')
                and '# FrameCurlAuto v1' in unit.read_text()
                and call('systemctl','--user','is-enabled','--quiet',unit.name).returncode==0)
    except (OSError,ValueError):return False

def inspect(action):
    present=has_install()
    info=dict(stream=streaming(),present=present)
    if action=='inspect':
        meta=json.loads(sys.stdin.buffer.read(2048))
        info.update(current=current_install(meta.get('release')),paired=peer_ready(meta))
        trace('current' if info['current'] else ('legacy' if present else 'fresh'))
        trace('paired' if info['paired'] else 'unpaired')
        if info['current']:info['version']=VERSION
        return info
    try:
        folder,version=check_release()
        if present and not folder:raise Problem('incomplete')
    except (Problem,OSError,ValueError,KeyError,TypeError,AttributeError,RuntimeError):
        return dict(info,version='unknown',repair=True)
    return dict(info,version=version,disabled=DISABLED.exists(),running=loaded(folder),steam=active())

def dashboard(tmp,action):
    # Never run code from an old or incomplete installation.
    helper=tmp/'frame-release-dashboard'
    helper.chmod(0o700)
    result=execute('dashboard-'+action,[helper,action,ROOT/'dashboard.vrmanifest'],16,
                   env=dict(os.environ,LD_LIBRARY_PATH='/opt/steamvr/bin/linuxarm64'))
    require(result.returncode==0,'cleanup' if action=='unregister' else 'dashboard')

def owned_paths():
    # No paths from selection.json, a manifest, or OpenVR are used for deletion.
    paths=[DRIVER, ROOT/'selection.json',ROOT/'dashboard.vrmanifest',ROOT/'dashboard-launch',
           ROOT/'curl-backup.json',ROOT/'visual-assets',STATE,ROOT/'state/scalar-audit',desktop()]
    for p in [ROOT,ROOT/'releases',LIB,STATE/'reference.bin',ROOT/'stage.lock',*paths]:
        require(not p.is_symlink() and p.resolve()==p,'path')
    if desktop().exists():
        require('# Frame Finger Correction release launcher' in desktop().read_text().splitlines(),'path')
    descriptor=DRIVER/'driver.vrdrivermanifest'
    require(not descriptor.is_symlink(),'path')
    if descriptor.is_file():
        try:name=json.loads(descriptor.read_text()).get('name')
        except (ValueError,AttributeError):name=None
        require(name in (None,'frame_finger_correction'),'path')
    for p in (ROOT/'releases').glob('[a-f0-9]'*64):
        require(not p.is_symlink() and p.is_dir(),'path')
        if any((p/n).exists() for n in ('payload.json','launch-frame-release.py','frame-finger-settings-beta','driver_frame_finger_standalone.so')) or not any(p.iterdir()):
            paths.append(p)
    return [p for p in paths if p.exists()]

def unregister():
    count=registrations()
    while count:
        call('/opt/steamvr/bin/linuxarm64/vrpathreg','removedriver',str(DRIVER),timeout=15)
        remaining=registrations()
        require(remaining<count,'registry')
        count=remaining

PROJECT = 'WhitefoxQAQ/frame-finger-tuning'
CALIBRATION = ('preferences.txt','language.txt','dynamic-baselines.txt','thumb-space.txt',
               'thumb-calibration.txt','finger-separation.txt')
RECEIPT = 'calibration-owner.json'

def calibration_hashes():
    return {n:digest(STATE/n) for n in (*CALIBRATION,'curl-mode.txt','reference.bin')
            if not (STATE/n).is_symlink() and (STATE/n).is_file() and (STATE/n).stat().st_size<=65536}

def project_settings():
    # The upstream forks share paths. Loose settings files cannot prove ownership.
    # Prefer the selected generation even when a different driver's files remain.
    try:
        selection=ROOT/'selection.json'
        if selection.is_file():
            try:rid=json.loads(selection.read_bytes())['current']
            except (ValueError,KeyError,TypeError):rid=None
            if isinstance(rid,str) and re.fullmatch('[a-f0-9]{64}',rid):
                if rid in LEGACY:return True
                launcher=ROOT/'releases'/rid/'launch-frame-release.py'
                if launcher.is_file() and not launcher.is_symlink():
                    return f"FRAME_FINGER_PROJECT = '{PROJECT}'" in launcher.read_text().splitlines()
        if LIB.is_file() and LIB.stat().st_size<=32000000:
            binary=LIB.read_bytes()
            return all(n in binary for n in (b'curl-mode.txt',b'curl-status.txt',b'reference.bin'))
        receipt=STATE/RECEIPT
        if not has_install() and receipt.is_file() and not receipt.is_symlink():
            return json.loads(receipt.read_bytes())==dict(project=PROJECT,files=calibration_hashes())
    except (OSError,ValueError,TypeError):
        pass
    return False

def prepare(tmp,keep):
    # Check the entire new release and acquire usable poses before detaching anything.
    files=json.loads((tmp/'payload.json').read_text())
    require({'frame-release-dashboard','stage-frame-release.py','driver_frame_finger_standalone.so',
             'launch-frame-release.py','frame-finger-settings-beta'} <= files.keys(),'archive')
    for name,h in files.items():
        p=tmp/name
        require(Path(name).name==name and not p.is_symlink() and p.is_file() and digest(p)==h,'archive')
    rid=hashlib.sha256(json.dumps(files,sort_keys=True).encode()).hexdigest()
    ref=STATE/'reference.bin'
    if keep and ref.is_file() and ref.stat().st_size==3968:
        trace('reuse')
        return rid,ref.read_bytes()
    with tempfile.TemporaryDirectory() as folder:
        target=Path(folder)/'reference.bin'
        result=call('python3',str(tmp/'reference.py'),str(target),timeout=35)
        require(result.returncode==0 and target.is_file() and target.stat().st_size==3968,'reference')
        return rid,target.read_bytes()

def restore_settings(old,reference):
    STATE.mkdir(parents=True,exist_ok=True)
    save(STATE/'reference.bin',reference)
    # Only carry personal calibration from this continuous-curl fork. Discard
    # legacy correction caches, executable files, logs and disabled flags.
    mode=b'13\n'
    if old:
        for n in CALIBRATION:
            p=old/n
            if not p.is_symlink() and p.is_file() and p.stat().st_size<=65536:save(STATE/n,p.read_bytes())
        p=old/'curl-mode.txt'
        if not p.is_symlink() and p.is_file() and p.stat().st_size<=16:
            try:
                raw=p.read_bytes()
                value=int(raw)
                disabled=old/'pc-disabled.json'
                if disabled.is_file() and not disabled.is_symlink() and disabled.stat().st_size<=1024:
                    value=json.loads(disabled.read_bytes())['mode']
                    raw=f'{value}\n'.encode()
                if type(value) is int and 0<=value<=14 and value&3!=3:mode=raw
            except (KeyError,TypeError,ValueError):pass
    save(STATE/'curl-mode.txt',mode)
    save(STATE/'curl-fresh-install',b'')

def clean_install(tmp,permit,remove=False):
    require(ROOT.resolve()==ROOT,'path')
    ROOT.parent.mkdir(parents=True,exist_ok=True)
    lock=ROOT.parent/'.frame-finger-one-click.lock'
    require(not lock.is_symlink(),'path')
    with lock.open('a') as f:
        try:fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB)
        except BlockingIOError:raise Problem('busy')
        paths=owned_paths()
        trace('paths')
        keep=project_settings()
        rid=None
        if not remove:
            rid,reference=prepare(tmp,keep)
            if current_install(rid):return False
        require(permit or not streaming(),'stream')
        registered=registrations()
        had_dashboard=(ROOT/'dashboard.vrmanifest').exists()
        close_panel()
        trace('close')
        backup=Path(tempfile.mkdtemp(prefix='.frame-finger-migration-',dir=ROOT.parent))
        moved={}
        staging=False
        try:
            if had_dashboard:dashboard(tmp,'unregister')
            if registered:unregister()
            for i,path in enumerate(paths):
                dest=backup/str(i)
                path.rename(dest)
                moved[path]=dest
            trace('backup')
            if remove:
                if keep and STATE in moved:
                    # Keep only this project's calibration, with a receipt that expires
                    # if a different project later overwrites any shared preference.
                    old=moved[STATE]
                    STATE.mkdir(parents=True,exist_ok=True)
                    for n in (*CALIBRATION,'curl-mode.txt','reference.bin'):
                        p=old/n
                        if not p.is_symlink() and p.is_file() and p.stat().st_size<=65536:
                            save(STATE/n,p.read_bytes())
                    save(STATE/RECEIPT,json.dumps(dict(project=PROJECT,files=calibration_hashes())).encode())
                trace('keep-settings' if keep else 'purge-settings')
            else:
                staging=True
                restore_settings(moved.get(STATE) if keep else None,reference)
                trace('keep-settings' if keep else 'reset-settings')
                trace('settings')
                result=call('sh',str(tmp/'install.sh'),'--dashboard','--driver',timeout=100)
                require(result.returncode==0,'install')
                selected,version=check_release()
                require(selected and selected.name==rid,'install')
                dashboard(tmp,'enable')
        except Exception:
            trace('rollback')
            # Restore the original paths, never launch a legacy uninstaller.
            try:
                if staging:
                    if (ROOT/'dashboard.vrmanifest').exists():dashboard(tmp,'unregister')
                    unregister()
                    for i,path in enumerate(owned_paths()):
                        if path in moved or path in (DRIVER,ROOT/'selection.json',ROOT/'dashboard.vrmanifest',
                                 ROOT/'dashboard-launch',ROOT/'visual-assets',STATE,ROOT/'state/scalar-audit',
                                 desktop(),ROOT/'releases'/rid):
                            path.rename(backup/f'new-{i}')
                if remove and STATE in moved and STATE.exists():
                    STATE.rename(backup/'new-state')
                for path,saved in moved.items():saved.rename(path)
                if registered and not registrations():
                    require(call('/opt/steamvr/bin/linuxarm64/vrpathreg','adddriver',str(DRIVER)).returncode==0,'restore')
                if had_dashboard:dashboard(tmp,'enable')
            except Exception as error:
                raise Problem('restore') from error
            shutil.rmtree(backup)
            trace("restored")
            raise
        shutil.rmtree(backup)
        trace('cleaned')
        return keep if remove else True

def manage(action,permit,expected):
    supported()
    if action in ('query','inspect'):return inspect(action)
    require(action in ('install','disable','enable','uninstall'))
    kept=None
    if action=='uninstall' and not has_install():
        if project_settings() or not any((STATE/n).is_file() for n in CALIBRATION):
            return dict(version='none')
    if action in ('disable','enable'):
        folder,version=check_release()
        if action=='disable' and not folder:return dict(version='none')
        if action=='enable' and not folder:raise Problem('absent')
    if action=='disable':
        require(permit or not streaming(),'stream')
        if not DISABLED.exists():
            mode=int((STATE/'curl-mode.txt').read_text().strip());require(0<=mode<=14 and mode&3!=3)
            save(DISABLED,json.dumps({'mode':mode}).encode())
        save(STATE/'curl-mode.txt',b'0\n');close_panel()
        return dict(version=version,disabled=True)
    body=sys.stdin.buffer.read(16000000)
    require(hashlib.sha256(body).hexdigest()==expected,'archive')
    require(permit or not streaming(),'stream')
    if not active():
        require(call('systemctl','--user','start','steamvr.service',timeout=55).returncode==0,'start')
        time.sleep(3)
    with tempfile.TemporaryDirectory(prefix='FrameSetup-') as tmp:
        tmp=Path(tmp);extract(tmp,body,expected)
        trace('archive')
        unit=HOME/'.config/systemd/user/framecurl-auto.service'
        managed_unit=unit.is_file() and not unit.is_symlink() and '# FrameCurlAuto v1' in unit.read_text()
        if action=='uninstall':
            kept=clean_install(tmp,permit,remove=True)
            if managed_unit:
                require(call('systemctl','--user','disable','--now',unit.name).returncode==0,'remove')
        else:
            if action=='install':
                if not clean_install(tmp,permit):return dict(version=VERSION,unchanged=True)
                save(STATE/'pending-restart',b'1')
            else:
                if not DISABLED.exists() and loaded(folder):return dict(version=version,unchanged=True)
                if DISABLED.exists():
                    mode=json.loads(DISABLED.read_bytes())['mode'];require(type(mode) is int and 0<=mode<=14 and mode&3!=3)
                    save(STATE/'curl-mode.txt',f'{mode}\n'.encode());DISABLED.unlink()
                dashboard(tmp,'enable')
            if managed_unit:
                require(call('systemctl','--user','enable',unit.name).returncode==0,'start')
        restart_and_verify(action=='uninstall')
        (STATE/'pending-restart').unlink(missing_ok=True)
        trace('heartbeat')
        return dict(version=check_release()[1],restarted=True,kept=kept)

def main():
    os.umask(0o077)
    if sys.argv[1:]==['local-remove']:
        supported()
        if has_install():clean_install(Path(__file__).resolve().parent,False,remove=True)
        return
    if sys.argv[1:]==['local-install']:
        supported()
        if not clean_install(Path(__file__).resolve().parent,False):
            print('已是当前版本，跳过安装。')
            sys.exit(10)
        return
    try:
        action,allow,digest_arg=sys.argv[1:]
        reply=manage(action,allow=='confirmed',digest_arg)
    except Problem as err:
        trace('manager',1,0,str(err))
        reply={'error':str(err)}
    except sp.TimeoutExpired:reply={'error':'timeout'}
    except Exception as err:
        trace('manager',getattr(err,'errno',None) or 1,0,'os' if isinstance(err,OSError) else 'invalid')
        reply={'error':'invalid'}
    print(json.dumps(reply,separators=(',',':')))
if __name__=='__main__':main()
