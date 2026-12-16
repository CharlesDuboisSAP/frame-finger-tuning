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
 with tempfile.TemporaryDirectory(prefix='framecurl-') as tmp:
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
  data=b''
  for i in range(160):
   data=b''
   func(4,P,U,U)(byref(aset),sizeof(aset),1)
   for side in ['left','right']:
    h=handle('/actions/measure/in/'+side+'_hand')
    for pose in [1,2]:
     a=(Bone*31)()
     rc=func(ref_slot,H,I,I,P,U)(h,1,pose,a,31)
     if rc:break
     data+=bytes(a)
   if len(data)==3968:break
   time.sleep(.1)
  if len(data)!=3968:raise RuntimeError('OpenVR reference data missing: '+str(rc))
  for i in range(4):
   hand=(Bone*31).from_buffer_copy(data,i*992)
   for b in hand:
    if not 0.98<sum(z*z for z in b.q)<1.02:raise RuntimeError('bad reference')
   print(i,[round(math.degrees(2*math.acos(min(1,abs(hand[j].q[0]))))) for j in (7,8,9,12,13,14)])
  if len(sys.argv)>1:Path(sys.argv[1]).write_bytes(data)
finally:lib.VR_ShutdownInternal()
