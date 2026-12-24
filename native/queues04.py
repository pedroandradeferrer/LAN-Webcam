"""Adapter for pinned aiortc 1.18.0, installed before the decoder starts."""
import asyncio
import queue

class Decoded(asyncio.Queue):
    async def put(self,item):
        # Decoder schedules puts from another thread. Never leave pending puts.
        if self.full():
            self.get_nowait()
            self.task_done()
        self.put_nowait(item)

class Encoded(queue.Queue):
    def __init__(self,on_overflow):
        super().__init__(16)
        self.failed=False
        self.on_overflow=on_overflow

    def put(self,item,block=True,timeout=None):
        if item is None:
            # aiortc joins the decoder synchronously after sending this sentinel.
            self.failed=True
            while True:
                try:self.get_nowait()
                except queue.Empty:break
            super().put(None,False)
        elif not self.failed:
            try:super().put(item,False)
            except queue.Full:
                self.failed=True
                self.on_overflow()

def install(pc,track,on_overflow):
    receiver=next(r for r in pc.getReceivers() if r.track is track)
    if (receiver._RTCRtpReceiver__decoder_thread is not None or
        not receiver._RTCRtpReceiver__decoder_queue.empty() or not track._queue.empty()):
        raise RuntimeError('Decoder already active')
    receiver._RTCRtpReceiver__decoder_queue=Encoded(on_overflow)
    track._queue=Decoded(2 if track.kind=='video' else 8)
