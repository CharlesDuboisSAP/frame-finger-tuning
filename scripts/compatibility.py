import hashlib,json
from pathlib import Path
runtime=Path(json.loads((Path.home()/'.config/openvr/openvrpaths.vrpath').read_text())['runtime'][0])
rows=[s.split('\t') for s in Path(__file__).with_name('compatibility.tsv').read_text().splitlines()[1:] if s]
def digest(name):
 try:
  with (runtime/name).open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
 except OSError:return ''
if [digest('bin/linuxarm64/vrserver'),digest('drivers/cv/bin/linuxarm64/driver_cv.so')] not in [r[3:5] for r in rows]:
 print('此版本 SteamVR 可能不兼容，当前兼容版本为：'+', '.join(dict.fromkeys(r[0] for r in rows)))
