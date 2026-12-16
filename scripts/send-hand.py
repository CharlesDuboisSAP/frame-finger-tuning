import ctypes as c,os,time,sys,json,pathlib,math,csv,tempfile,contextlib
from ctypes import c_int as I,c_uint as U,c_uint64 as H,c_void_p as P,c_char_p as S,c_float as F,c_bool as B,byref,sizeof
from pathlib import Path
class Active(c.Structure):
 _fields_=[('active',B),('origin',H)]
class Analog(c.Structure):
 _fields_=Active._fields_+[('x',F),('rest',F*6)]
class Digital(c.Structure):
 _fields_=Active._fields_+[('state',B),('change',B),('time',F)]
class Set(c.Structure):
 _fields_=[('set',H),('dev',H),('secondary',H),('pad',U),('prio',I)]
class Bone(c.Structure):
 _fields_=[('pos',F*4),('q',F*4)]
def check(err):
 if err: raise RuntimeError(err)
def manifest(folder):
 m={'action_sets':[dict(name='/actions/measure',usage='single')],'actions':[],'default_bindings':[dict(controller_type='frame_controller',binding_url='frame.json')]}
 b=dict(skeleton=[],sources=[])
 for side in ['left','right']:
  base='/actions/measure/in/'+side+'_'
  src='/user/hand/'+side+'/input/'
  m['actions'].append(dict(name=base+'hand',type='skeleton',skeleton='/skeleton/hand/'+side,requirement='optional'))
  b['skeleton'].append(dict(path=src+'skeleton/'+side,output=base+'hand'))
  for finger in ['trigger','grip']:
   for mode,key,typ in [('trigger','pull','vector1'),('button','touch','boolean'),('button','click','boolean')]:
    name=base+finger+'_'+key
    m['actions'].append(dict(name=name,type=typ,requirement='optional'))
    if key=='click': b['sources'][-1]['inputs'][key]=dict(output=name)
    else:b['sources'].append(dict(path=src+finger,mode=mode,inputs={key:dict(output=name)}))
 (folder/'frame.json').write_text(json.dumps(dict(controller_type='frame_controller',name='Frame diagnostic',bindings={'/actions/measure':b})))
 path=folder/'actions.json'
 path.write_text(json.dumps(m))
 return path
runtime=Path(json.loads((Path.home()/'.config/openvr/openvrpaths.vrpath').read_text())['runtime'][0])
lib=c.CDLL(str(runtime/'bin/linuxarm64/libopenvr_api.so'))
err=I()
lib.VR_InitInternal(byref(err),3)
check(err.value)
try:
 with tempfile.TemporaryDirectory(prefix='framecurl-link-') as tmp:
  lib.VR_GetGenericInterface.restype=c.POINTER(P)
  # SteamVR can expose several client interfaces. The 010 table predates the two eye queries.
  table=None
  for api,ref_slot,bones_slot in [('012',17,19),('011',17,19),('010',15,17)]:
   err.value=0
   candidate=lib.VR_GetGenericInterface(('FnTable:IVRInput_'+api).encode('ascii'),byref(err))
   if candidate and not err.value and all(candidate[i] for i in (0,1,2,4,9,ref_slot,bones_slot)):
    table=candidate;break
  if not table:raise RuntimeError('SteamVR 缺少可用的手骨输入接口（012 / 011 / 010）。')
  def func(idx,*args):return c.CFUNCTYPE(I,*args)(table[idx])
  check(func(0,S)(str(manifest(Path(tmp))).encode()))
  def handle(path,slot=2):
   h=H()
   check(func(slot,S,P)(path.encode(),byref(h)))
   return h.value
  aset=Set(handle('/actions/measure',1))
  import struct
  root=Path.home()/'.local/share/frame-finger-release/state/settings-ui'
  hands=[handle('/actions/measure/in/'+s+'_hand') for s in ['left','right']]
  active=func(9,H,P,U)
  update=func(4,P,U,U)
  bones=func(bones_slot,H,I,I,P,U)
  tick=0;mode=0;present=0
  sys.stdout.buffer.write(b'FrameCurl-1\n')
  sys.stdout.buffer.flush()
  while True:
   now=time.monotonic()
   if now>=tick:
    tick=now+.12
    try:
     ok,l,r,m=map(int,(root/'thumb.txt').read_text().split())
     status=(root/'curl-status.txt').read_text().split()
     present=int(next((v[6:] for v in status if v.startswith('hands=')),'3'))
     mode=m if ok and 0<=time.time()-(root/'thumb.txt').stat().st_mtime<1.6 else 0
    except (OSError,ValueError):mode=0
   flags=0
   a=(Bone*31)()
   b=(Bone*31)()
   if mode and update(byref(aset),sizeof(aset),1)==0:
    for j,h in enumerate(hands):
     if not present&(1<<j):continue
     status=Active()
     if active(h,byref(status),sizeof(status))==0 and status.active and bones(h,1,1,[a,b][j],31)==0:flags|=1<<j
   sys.stdout.buffer.write(struct.pack('<4sBBH',b'FC01',mode,flags,0)+bytes(a)+bytes(b))
   sys.stdout.buffer.flush()
   time.sleep(.009 if flags else .05)
except (BrokenPipeError,KeyboardInterrupt):pass
finally:lib.VR_ShutdownInternal()
