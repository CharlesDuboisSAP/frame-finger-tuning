"""Static pose collection and supervised retry tests. No SteamVR connection."""
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import Mock,patch
import reference


def load_session():
    spec=importlib.util.spec_from_file_location("session",Path(__file__).with_name("frame-standalone-session.py"))
    session=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(session)
    return session


def hand(side,pose):
    q=(1,0,0,0) if pose==1 else (0,1,0,0)
    return struct.pack("<8f",-.1 if side=="left" else .1,0,0,1,*q)*31


class ReferenceTests(unittest.TestCase):
    def test_staggered_readiness_and_order(self):
        cycle=iter(["left","right"])
        active=None
        def update():
            nonlocal active
            active=next(cycle)
            return 0
        def read(side,pose):
            return (0,hand(side,pose)) if side==active else (13,b'')
        with patch.object(reference.time,"sleep"):
            data,errors,count=reference.collect(update,read,2)
        self.assertEqual(count,2)
        self.assertFalse(errors)
        self.assertEqual(data,b''.join(hand(s,p) for s in ("left","right") for p in (1,2)))

    def test_one_bad_pose_never_publishes(self):
        def read(side,pose):
            return (16,b'') if side=="left" and pose==2 else (0,hand(side,pose))
        data,errors,_=reference.collect(lambda:0,read,1)
        self.assertIsNone(data)
        self.assertEqual(errors,{"left-open":0,"left-fist":16,"right-open":0,"right-fist":0})
        self.assertEqual(reference.collect(lambda:8,read,1)[1],{"update":8})

    def test_invalid_handle_uses_installed_poses(self):
        with tempfile.TemporaryDirectory() as d:
            data=b''.join(hand(s,p) for s in ("left","right") for p in (1,2))
            path=Path(d)/"reference.bin"
            def failed(report):
                report("left-open",3)
                return None
            with patch.object(reference,"capture",side_effect=failed), \
                 patch.object(reference,"installed_runtime",return_value=Path(d)), \
                 patch.object(reference,"runtime_poses",return_value=data) as fallback:
                self.assertEqual(reference.main(path),0)
                self.assertEqual(path.read_bytes(),data)
                fallback.assert_called_once_with(Path(d)/"resources/anims/hand_right_poses.glb")
            with patch.object(reference,"capture",return_value=None), \
                 patch.object(reference,"installed_runtime",return_value=Path(d)):
                self.assertEqual(reference.main(path),1)
                self.assertEqual(path.read_bytes(),data)

    def test_runtime_file_validation(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/"poses.glb"
            for corrupt in (b"bad",bytes(200),struct.pack("<4sIII4s",b"glTF",2,32,4,b"JSON")+b"null"+bytes(8)):
                path.write_bytes(corrupt)
                with self.assertRaises((ValueError,struct.error)):
                    reference.runtime_poses(path)

    def test_invalid_never_replaces_cache(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/"reference.bin"
            good=b''.join(hand(s,p) for s in ("left","right") for p in (1,2))
            reference.publish(path,good)
            for bad in (b'',bytes(3968),hand("left",1)*4,struct.pack("<f",float("nan"))+good[4:]):
                with self.assertRaises(ValueError):reference.publish(path,bad)
                self.assertEqual(path.read_bytes(),good)

    def test_background_failure_then_success(self):
        with tempfile.TemporaryDirectory() as d:
            session=load_session()
            session.BASE=Path(d)
            state=session.BASE/"settings-ui"
            state.mkdir()
            pending=state/"reference-pending"
            pending.touch()
            status=state/"curl-status.txt"
            status.write_text("linked=true refs_ready=false")
            clock=[0.]
            ui=Mock()
            ui.poll.return_value=None
            def spawn(*args,**kw):
                proc=Mock()
                proc.poll.return_value=0
                proc.returncode=int(clock[0]<2)
                if proc.returncode:
                    proc.communicate.return_value=(None,b"private data\nFFT1 ref-left-open 13 900 openvr\n")
                else:
                    reference.publish(state/"reference.bin",b''.join(hand(s,p) for s in ("left","right") for p in (1,2)))
                    status.write_text("linked=true refs_ready=true")
                    proc.communicate.return_value=(None,b"FFT1 ref-ready 0 50 ok\n")
                return proc
            with patch.object(session.time,"monotonic",side_effect=lambda:clock[0]), \
                 patch.object(session.time,"sleep",side_effect=lambda delay:clock.__setitem__(0,clock[0]+delay)), \
                 patch.object(session.subprocess,"Popen",side_effect=spawn) as worker:
                session.retry_references(ui,lambda:clock[0]>10,Path(d))
            self.assertEqual(worker.call_count,2)
            self.assertFalse(pending.exists())
            log=(state/"reference-status.txt").read_text()
            self.assertIn("ref-retry 2",log)
            self.assertIn("ref-ready",log)
            self.assertNotIn("private",log)

    def test_driver_ack_stops_retries_without_capture(self):
        with tempfile.TemporaryDirectory() as d:
            session=load_session()
            session.BASE=Path(d)
            state=session.BASE/"settings-ui"
            state.mkdir()
            (state/"reference-pending").touch()
            (state/"curl-status.txt").write_text("linked=true refs_ready=true")
            reference.publish(state/"reference.bin",b''.join(hand(s,p) for s in ("left","right") for p in (1,2)))
            ui=Mock()
            ui.poll.return_value=None
            with patch.object(session.time,"monotonic",side_effect=[0,2]),patch.object(session.subprocess,"Popen") as spawn:
                session.retry_references(ui,lambda:False,Path(d))
            spawn.assert_not_called()
            self.assertFalse((state/"reference-pending").exists())

    def test_worker_timeout_and_panel_exit(self):
        for expired in [True,False]:
            with self.subTest(timeout=expired),tempfile.TemporaryDirectory() as d:
                session=load_session()
                session.BASE=Path(d)
                state=session.BASE/"settings-ui"
                state.mkdir()
                (state/"reference-pending").touch()
                ui=Mock()
                ui.poll.side_effect=[None,0]
                proc=Mock()
                proc.poll.return_value=None
                proc.communicate.side_effect=[session.subprocess.TimeoutExpired("worker",.25),
                                              (None,b"FFT1 ref-init 0 25 ok\nprivate text\n")]
                with patch.object(session.time,"monotonic",side_effect=[0,2,11 if expired else 3,11,11]), \
                     patch.object(session.subprocess,"Popen",return_value=proc):
                    session.retry_references(ui,lambda:False,Path(d))
                proc.kill.assert_called_once()
                proc.wait.assert_called_once()
                self.assertTrue((state/"reference-pending").exists())
                if expired:
                    report=(state/"reference-status.txt").read_text()
                    self.assertIn("ref-worker 124 9000 timeout",report)
                    self.assertIn("ref-init 0 25 ok",report)
                    self.assertNotIn("private",report)

if __name__=="__main__":unittest.main()
