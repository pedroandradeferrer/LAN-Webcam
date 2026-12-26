"""Componentes da 0.4.3. Executar apenas em runner Windows descartável."""
from pathlib import Path
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch
import asyncio

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import av
import cv2
import numpy as np
from engine import Engine
from media import Effects, encode
import guard
from queues04 import Decoded, Encoded


class Components(unittest.TestCase):
    def test_encoded_overflow_once_and_shutdown(self):
        overflow = Mock()
        q = Encoded('video',overflow)
        for i in range(16):
            q.put(i)
        overflow.assert_not_called()
        q.put(16)
        overflow.assert_called_once_with(q)
        self.assertTrue(q.empty())
        self.assertFalse(q.accept(1))
        codec=SimpleNamespace(name='VP8')
        with patch('queues04.is_keyframe',side_effect=[False,True]):
            q.put((codec,SimpleNamespace(data=b'P',timestamp=20)))
            self.assertTrue(q.empty())
            q.put((codec,SimpleNamespace(data=b'I',timestamp=30)))
        self.assertFalse(q.accept(10))
        self.assertTrue(q.accept(30))
        self.assertEqual(q.recovered,1)
        q.put(None)
        q.put(18)
        self.assertIsNone(q.get_nowait())
        self.assertTrue(q.empty())

    def test_audio_keeps_latest(self):
        q=Encoded('audio',Mock())
        for i in range(17):q.put(i)
        self.assertEqual(q.get_nowait(),16)
        self.assertFalse(q.waiting)

    def test_memory_thresholds(self):
        self.assertGreater(guard.SOFT, 0)
        self.assertLess(guard.SOFT, guard.HARD)

    def test_av_to_obs(self):
        for h, w in ((32, 64), (64, 32)):
            rgb = np.full((h, w, 3), (225, 110, 20), dtype=np.uint8)
            frame = av.VideoFrame.from_ndarray(rgb, format="rgb24")
            raw = frame.reformat(format="yuv420p").to_ndarray(format="rgb24")
            np.testing.assert_allclose(Effects().process(raw, 0), rgb, atol=6)
            for transparent in (False, True):
                with self.subTest(height=h, transparent=transparent):
                    alpha = np.zeros((h, w), dtype=np.uint8)
                    alpha[:, w//2:] = 255
                    packet = encode(np.dstack((raw, alpha)) if transparent else raw)
                    length = int.from_bytes(packet[:4], "little")
                    self.assertEqual(bool(length), transparent)
                    end = 4 + length if length else len(packet)
                    bgr = cv2.imdecode(np.frombuffer(packet[4:end], np.uint8), cv2.IMREAD_COLOR)
                    np.testing.assert_allclose(bgr[:, :, ::-1], rgb, atol=9)
                    if transparent:
                        mask = cv2.imdecode(np.frombuffer(packet[end:], np.uint8), cv2.IMREAD_GRAYSCALE)
                        self.assertEqual(mask.shape, (256, 256))
                        self.assertEqual((mask[128, 0], mask[128, -1]), (0, 255))


class Faults(unittest.IsolatedAsyncioTestCase):
    async def test_decoded_keeps_newest(self):
        q = Decoded(2)
        async with asyncio.timeout(2):
            for i in range(100):
                await q.put(i)
            self.assertEqual(q.qsize(), 2)
            await q.put(None)
            self.assertEqual(q.get_nowait(), 99)
            self.assertIsNone(q.get_nowait())

    async def test_pause_then_resume(self):
        e=Engine.__new__(Engine)
        e.active=e.pending=e.pc=e.video_queue=None
        e.clients=e.tracks=set()
        e.event=Mock()
        e.renew=Mock()
        e.video_fault=e.memory_pause=False
        e.latest,e.packet=object(),b'old'
        with patch.object(guard,'usage',side_effect=[guard.SOFT,500*guard.MIB,479*guard.MIB]):
            task=asyncio.create_task(e.watch())
            try:
                await asyncio.sleep(.65)
                self.assertTrue(e.memory_pause)
                self.assertIsNone(e.packet)
                e.renew.assert_not_called()
                await asyncio.sleep(.6)
                self.assertFalse(e.memory_pause)
                self.assertFalse(e.video_fault)
                e.renew.assert_called_once()
            finally:
                task.cancel()
                await asyncio.gather(task,return_exceptions=True)

    async def test_fail_closed_once(self):
        with tempfile.TemporaryDirectory() as folder:
            e = Engine.__new__(Engine)
            e.generation = 0
            e.keys = SimpleNamespace(root=Path(folder))
            e.event = Mock()
            e.active = e.pending = None
            e.clients = set()
            e.tracks = set()
            e.video_fault = e.memory_pause = False
            e.latest, e.packet, e.pc = object(), b"previous", None
            await e.action("stop")
            with self.assertLogs(guard.log, "ERROR") as captured:
                await e.stop_video(ValueError("sensitive-marker"), stage="video")
                await e.stop_video(ValueError("second"))
            self.assertTrue(e.video_fault)
            self.assertIsNone(e.latest)
            self.assertIsNone(e.packet)
            self.assertEqual(sum(c.args[0] == "fault" for c in e.event.call_args_list), 1)
            log = " ".join(captured.output)
            self.assertIn("ValueError", log)
            self.assertNotIn("sensitive-marker", log)


if __name__ == "__main__":
    unittest.main()
