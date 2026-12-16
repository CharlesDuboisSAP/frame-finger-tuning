"""Offline lifecycle tests. SteamVR and controller hardware are mocked.
Run on Linux with: python3 scripts/test-manage-head.py path/to/FrameFingerTuning-ARM64.tar.gz
"""
from pathlib import Path
import sys, os, json, hashlib, tempfile, subprocess, importlib.util, io, types, unittest
from unittest.mock import patch

spec=importlib.util.spec_from_file_location('manage',Path(__file__).with_name('manage-head.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
package=Path(sys.argv.pop(1)).read_bytes();checksum=hashlib.sha256(package).hexdigest()
class Lifecycle(unittest.TestCase):
    def setUp(self):
        temp=tempfile.TemporaryDirectory();self.addCleanup(temp.cleanup)
        self.home=Path(temp.name);root=self.home/'.local/share/frame-finger-release';state=root/'state/settings-ui';driver=root/'frame_finger_correction'
        self.active=True;self.open=False;self.stream=False;self.restarts=0;self.installs=0;self.ref_error=False
        patches=dict(HOME=self.home,ROOT=root,STATE=state,DRIVER=driver,LIB=driver/'bin/linuxarm64/driver_frame_finger_correction.so',DISABLED=state/'pc-disabled.json',supported=lambda:None,active=lambda:self.active,streaming=lambda:self.stream,loaded=lambda f:self.open,panels=lambda:[],registrations=lambda: int(m.LIB.is_file()),call=self.command)
        for k,v in patches.items():
            obj=patch.object(m,k,v);obj.start();self.addCleanup(obj.stop)
        for obj in [patch.object(m.sp,'run',side_effect=self.helper),patch.object(m.time,'sleep',return_value=None)]:obj.start();self.addCleanup(obj.stop)
    def helper(self,args,**kwargs):
        self.assertEqual(args[1],'enable');self.assertEqual(args[2],m.ROOT/'dashboard.vrmanifest')
        return subprocess.CompletedProcess(args,0)
    def command(self,*args,**kwargs):
        if args[0]=='sh':
            self.installs+=1
            if self.ref_error:return subprocess.CompletedProcess(args,1,stderr=b'reference data missing')
            folder=Path(args[1]).parent;body=(folder/'payload.json').read_bytes();rid=hashlib.sha256(body).hexdigest();dest=m.ROOT/'releases'/rid;dest.mkdir(parents=True,exist_ok=True)
            for name in [*json.loads(body),'payload.json']:(dest/name).write_bytes((folder/name).read_bytes())
            m.STATE.mkdir(parents=True,exist_ok=True);m.LIB.parent.mkdir(parents=True,exist_ok=True)
            m.LIB.write_bytes((dest/'driver_frame_finger_standalone.so').read_bytes());(m.ROOT/'selection.json').write_text(json.dumps({'current':rid}));(m.ROOT/'dashboard.vrmanifest').touch();(m.STATE/'curl-mode.txt').write_text('13');(m.STATE/'reference.bin').write_bytes(bytes(3968));self.open=False
        elif args[0]=='python3':
            self.assertEqual(args[2],'uninstall');m.LIB.unlink();(m.ROOT/'selection.json').unlink();m.LIB.parent.rmdir();m.LIB.parent.parent.rmdir();m.DRIVER.rmdir();self.open=False
        elif args[:3]==('systemctl','--user','restart'):
            self.restarts+=1;self.open=m.LIB.is_file();(m.STATE/'curl-status.txt').write_text('linked=true');(m.STATE/'ui-heartbeat.txt').touch()
            for n in ['curl-status.txt','ui-heartbeat.txt']:os.utime(m.STATE/n,(m.time.time()+.1,m.time.time()+.1))
        elif args[:3]==('systemctl','--user','start'):self.active=True
        else:raise AssertionError(args)
        return subprocess.CompletedProcess(args,0)
    def run_action(self,op,approved=False,h=checksum):
        with patch.object(sys,'stdin',types.SimpleNamespace(buffer=io.BytesIO(package))):return m.manage(op,approved,h)
    def test_lifecycle(self):
        self.assertEqual(self.run_action('query')['version'],'none');self.active=False
        self.assertEqual(self.run_action('install')['version'],m.VERSION);self.assertTrue(self.active)
        (m.STATE/'preferences.txt').write_text('test-data')
        self.assertTrue(self.run_action('install')['unchanged']);self.assertEqual((self.installs,self.restarts),(1,1))
        self.run_action('disable');self.run_action('disable');self.assertEqual((m.STATE/'curl-mode.txt').read_text().strip(),'0')
        self.run_action('enable');self.assertEqual((m.STATE/'curl-mode.txt').read_text().strip(),'13');self.assertFalse(m.DISABLED.exists())
        self.assertEqual(self.run_action('uninstall')['version'],'none');self.assertEqual(self.restarts,3);self.assertEqual((m.STATE/'preferences.txt').read_text(),'test-data');self.assertEqual(self.run_action('uninstall')['version'],'none')
    def test_stream_guard(self):
        self.stream=True
        with self.assertRaisesRegex(m.Problem,'stream'):self.run_action('install')
        self.assertFalse(self.installs);self.run_action('install',True)
        with self.assertRaisesRegex(m.Problem,'stream'):self.run_action('uninstall')
        with self.assertRaisesRegex(m.Problem,'stream'):self.run_action('disable')
        self.assertTrue(m.LIB.exists());self.assertFalse(m.DISABLED.exists());self.run_action('uninstall',True)
    def test_bad_data(self):
        with self.assertRaisesRegex(m.Problem,'archive'):self.run_action('install',h='0'*64)
        self.ref_error=True
        with self.assertRaisesRegex(m.Problem,'reference'):self.run_action('install')
        self.assertEqual(self.restarts,0);self.ref_error=False;self.run_action('install');m.LIB.write_bytes(b'invalid')
        with self.assertRaisesRegex(m.Problem,'incomplete'):self.run_action('query')
    def test_downgrade(self):
        self.run_action('install')
        with patch.object(m,'VERSION','0.0.1'),self.assertRaisesRegex(m.Problem,'newer'):self.run_action('install')
        self.assertEqual(self.restarts,1)
if __name__=='__main__':unittest.main(verbosity=2)
