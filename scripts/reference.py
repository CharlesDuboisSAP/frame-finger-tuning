"""Read static OpenVR hand references. No live gestures or dashboard state required."""
import ctypes as c
import json
import math
import os
import struct
import sys
import tempfile
import time
from ctypes import c_int as I, c_uint as U, c_uint64 as H, c_void_p as P, c_char_p as S, byref, sizeof
from pathlib import Path


class Set(c.Structure):
    _fields_ = [('set',H), ('dev',H), ('secondary',H), ('pad',U), ('prio',I)]


class Bone(c.Structure):
    _fields_ = [('pos',c.c_float*4), ('q',c.c_float*4)]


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


def usable(data):
    if len(data) != 3968:
        return False
    bones = list(struct.iter_unpack('<8f', data))
    for bone in bones:
        if not all(abs(x) < 2 for x in bone[:4]) or not .96 <= sum(x*x for x in bone[4:]) < 1.04:
            return False
    for i in (8, 70):
        a, b = bones[i][4:], bones[i+31][4:]
        dot = abs(sum(x*y for x,y in zip(a,b)))
        if dot >= math.cos(math.radians(32.5))*math.sqrt(sum(x*x for x in a)*sum(y*y for y in b)):
            return False
    return True


def publish(target, data):
    if not usable(data):
        raise ValueError('invalid pose')
    with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        except BaseException:
            f.close()
            tmp.unlink(missing_ok=True)
            raise
    try:
        os.replace(tmp, target)
    finally:
        tmp.unlink(missing_ok=True)


def collect(update, read, rounds=10):
    # Keep complete results across polls of this action set. A failure on one
    # hand must not be overwritten by a successful call for the other hand.
    poses, errors = {}, {}
    for attempt in range(1, rounds+1):
        if attempt > 1:
            time.sleep(.1)
        rc = update()
        if rc:
            errors['update'] = rc
            continue
        errors.pop('update', None)
        for side in ('left', 'right'):
            for pose, label in ((1,'open'), (2,'fist')):
                key = side+'-'+label
                if key in poses:
                    continue
                rc, data = read(side, pose)
                if rc:
                    errors[key] = rc
                else:
                    poses[key] = data
                    errors.pop(key, None)
        if len(poses) == 4:
            errors.pop('validate',None)
            data = b''.join(poses[key] for key in ('left-open','left-fist','right-open','right-fist'))
            if usable(data):
                return data, {}, attempt
            poses.clear()
            errors['validate'] = -1
    errors.update({key:0 for key in poses})
    return None, errors, rounds


def capture(report):
    runtime = Path(json.loads((Path.home()/'.config/openvr/openvrpaths.vrpath').read_text())['runtime'][0])
    lib = c.CDLL(str(runtime/'bin/linuxarm64/libopenvr_api.so'))
    err = I()
    lib.VR_InitInternal(byref(err), 3)
    report('init', err.value)
    if err.value:
        return None
    try:
        lib.VR_GetGenericInterface.restype = c.POINTER(P)
        with tempfile.TemporaryDirectory(prefix='framecurl-') as tmp:
            path = str(manifest(Path(tmp))).encode()
            # Older IVRInput_010 predates the two eye queries.
            for api, slot in [('012',17), ('011',17), ('010',15)]:
                err.value = 0
                table = lib.VR_GetGenericInterface(('FnTable:IVRInput_'+api).encode('ascii'), byref(err))
                ok = table and not err.value and all(table[i] for i in (0,1,2,4,slot))
                report('api'+api, 0 if ok else (err.value or -1))
                if not ok:
                    continue
                def func(index, *args):
                    return c.CFUNCTYPE(I,*args)(table[index])
                rc = func(0,S)(path)
                report('manifest', rc)
                if rc:
                    continue
                handles = {}
                for name, action, idx in [('set','/actions/measure',1),
                                          ('left','/actions/measure/in/left_hand',2),
                                          ('right','/actions/measure/in/right_hand',2)]:
                    h = H()
                    rc = func(idx,S,P)(action.encode(),byref(h))
                    if rc or not h.value:
                        report('handle-'+name, rc or -1)
                        break
                    handles[name] = h.value
                if len(handles) != 3:
                    continue
                action_set = Set(handles['set'])
                update = func(4,P,U,U)
                transform = func(slot,H,I,I,P,U)
                def read(side, pose):
                    bones = (Bone*31)()
                    rc = transform(handles[side],1,pose,bones,31)
                    return rc, bytes(bones)
                data, errors, attempts = collect(lambda: update(byref(action_set),sizeof(action_set),1),read)
                report('polls', attempts)
                if 'update' not in errors:
                    report('update', 0)
                for key, rc in errors.items():
                    report(key, rc)
                if data is not None:
                    for side in ('left','right'):
                        for pose in ('open','fist'):
                            report(side+'-'+pose,0)
                    return data
    finally:
        lib.VR_ShutdownInternal()
    return None


def main(target):
    started = time.monotonic()
    def report(key, code):
        elapsed = int((time.monotonic()-started)*1000)
        reason = 'ok' if not code or key=='polls' else 'invalid' if code==-1 else 'os' if key=='io' else 'openvr'
        print('FFT1 ref-'+key, code, elapsed, reason, file=sys.stderr, flush=True)
    try:
        data = capture(report)
        if data is None:
            return 1
        publish(target, data)
        report('ready', 0)
        return 0
    except (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError) as exc:
        report('io', getattr(exc, 'errno', None) or -1)
        return 1


if __name__ == '__main__':
    sys.exit(main(Path(sys.argv[1])))
