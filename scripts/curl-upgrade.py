import os,sys,hashlib,json,shutil,tempfile,fcntl,subprocess,re
from pathlib import Path
root=Path.home()/'.local/share/frame-finger-release'
state=root/'state/settings-ui'
lib=root/'frame_finger_correction/bin/linuxarm64/driver_frame_finger_correction.so'
sel=root/'selection.json'
bak=root/'curl-backup.json'
mode=state/'curl-mode.txt'
release=root/'releases'
def sha(p):return hashlib.file_digest(p.open('rb'),'sha256').hexdigest()
def check(ok,why):
 if not ok:raise RuntimeError(why)
def atomic(file,data,perm=0o600):
 with tempfile.NamedTemporaryFile(dir=file.parent,delete=False)as f:
  f.write(data);f.flush();os.fsync(f.fileno());os.fchmod(f.fileno(),perm)
 os.replace(f.name,file)
def validate(p):
 m=json.loads((p/'payload.json').read_bytes())
 check(set(m)-{'reference.py'}==set(('frame-finger-settings-beta','driver_frame_finger_standalone.so','frame-release-dashboard','frame-finger-beta-agent.py','frame-standalone-session.py','launch-frame-release.py','stage-frame-release.py','LICENSE','OPENVR-LICENSE')),'Unexpected payload')
 for n,h in m.items():
  check(not (p/n).is_symlink() and sha(p/n)==h,'Corrupt '+n)
 return hashlib.sha256(json.dumps(m,sort_keys=True).encode()).hexdigest()
def library(rid):
 check(re.fullmatch('[a-f0-9]{64}',rid) and validate(release/rid)==rid,'Bad release')
 return release/rid/'driver_frame_finger_standalone.so'
def downgrade_profile(data):
 lines=data.decode().splitlines()
 if not lines or not lines[0].startswith('FRAME_FINGER_PROFILE_4 '):return data
 check(len(lines)==9,'Unexpected calibration profile')
 _,enabled,reset=lines[0].split()
 lines[0]=f'FRAME_FINGER_PROFILE_3 {enabled} {reset}' if int(reset) else f'FRAME_FINGER_PROFILE_2 {enabled}'
 for index in (1,2,5,6):lines[index]=lines[index].rsplit(' ',1)[0]
 return ('\n'.join(lines)+'\n').encode()
def main():
 check(root.resolve()==root and lib.resolve()==lib and state.resolve()==state and release.resolve()==release,'Unexpected installation path')
 lock=(root/'stage.lock').open('a');fcntl.flock(lock,fcntl.LOCK_EX)
 old=json.loads(sel.read_bytes())
 current=old['current'];oldlib=library(current)
 check(sha(oldlib)==sha(lib),'Driver mismatch')
 previous=mode.read_bytes() if mode.exists() else b'0'
 if sys.argv[1]=='rollback':
  record=json.loads(bak.read_bytes());check(record['active']==current,'Another version has been installed')
  nxt=record['original'];output=library(nxt['current']);newmode=record['mode'].encode()
 else:
  # The installer prints the version warning. Runtime API checks remain mandatory.
  src=Path(sys.argv[2]);rid=validate(src)
  dest=release/rid
  if not dest.exists():
   with tempfile.TemporaryDirectory(dir=release) as tmp:
    p=Path(tmp)/'payload';p.mkdir()
    for n in list(json.loads((src/'payload.json').read_bytes()))+['payload.json']:
     shutil.copyfile(src/n,p/n);(p/n).chmod(0o755 if n in ('frame-finger-settings-beta','frame-release-dashboard','driver_frame_finger_standalone.so') else 0o644)
    check(validate(p)==rid,'Copy failed')
    p.rename(dest)
  output=library(rid)
  ref=Path(sys.argv[3]).read_bytes();check(len(ref)==3968,'Bad reference poses')
  atomic(state/'reference.bin',ref)
  if current==rid:
   print('当前版本已安装，保留现有模式和回退点。')
   return
  record={'original':old,'mode':previous.decode(),'active':rid}
  if bak.exists():
   prior=json.loads(bak.read_bytes())
   if prior['active']==current:record.update(original=prior['original'],mode=prior['mode'])
  atomic(bak,json.dumps(record).encode())
  newmode=b'13\n' if not mode.exists() else previous
  nxt={'current':rid,'previous':record['original']['current']}
 prefs=state/'preferences.txt'
 restore=None
 try:
  if sys.argv[1]=='rollback' and prefs.is_file():
   original=prefs.read_bytes();older=downgrade_profile(original)
   if older!=original:
    atomic(state/'preferences-before-rollback.txt',original);restore=original;atomic(prefs,older)
  atomic(lib,output.read_bytes(),0o755)
  atomic(sel,json.dumps(nxt).encode())
  atomic(mode,newmode)
 except BaseException:
  if restore is not None:atomic(prefs,restore)
  atomic(lib,oldlib.read_bytes(),0o755);atomic(sel,json.dumps(old).encode());atomic(mode,previous);raise
 if sys.argv[1]=='rollback':bak.unlink(missing_ok=True)
 print('Selected',nxt['current'])
if __name__=='__main__':main()
