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

import time
from collections import deque
from aiortc.codecs import is_keyframe
import guard


class Encoded(queue.Queue):
    """One producer (RTP loop), one consumer (decoder). Neither waits on overflow."""
    def __init__(self,kind,on_overflow):
        super().__init__(16)
        self.kind=kind
        self.on_overflow=on_overflow
        self.closed=False
        self.waiting=False
        self.since=self.resume_pts=None
        self.dropped=self.overflows=self.recovered=0
        self.recent=deque(maxlen=6)
        self.started=None
        self.worker_ms=0
        self.high=0

    def get(self,block=True,timeout=None):
        # Only the worker calls get. Count decode + delivery, excluding idle time.
        if self.started is not None:
            self.worker_ms=(time.monotonic()-self.started)*1000
        item=super().get(block,timeout)
        self.started=time.monotonic()
        self.task_done()
        return item

    def discard_pending(self):
        while True:
            try:super().get(False)
            except queue.Empty:return
            self.task_done()
            self.dropped+=1

    def put(self,item,block=True,timeout=None):
        if self.closed:return
        if item is None:
            self.closed=True
            self.discard_pending()
            super().put(None,False)
            return
        if self.waiting:
            codec,frame=item
            if not is_keyframe(codec,frame.data):
                self.dropped+=1
                return
            self.waiting=False
            self.resume_pts=frame.timestamp
        try:
            super().put(item,False)
            self.high=max(self.high,self.qsize())
        except queue.Full:
            now=time.monotonic()
            self.overflows+=1
            self.discard_pending()
            if self.kind=='video':
                self.dropped+=1
                self.waiting=True
                self.resume_pts=None
                if self.since is None:self.since=now
                while self.recent and now-self.recent[0]>30:self.recent.popleft()
                self.recent.append(now)
            else:
                super().put(item,False)
            guard.log.warning('decoder.queue kind=%s high=%d dropped=%d worker_ms=%.1f overflows=%d',
                              self.kind,self.high,self.dropped,self.worker_ms,self.overflows)
            self.on_overflow(self)

    def accept(self,pts):
        if self.since is None:return True
        if self.waiting or pts is None or self.resume_pts is None or pts<self.resume_pts:return False
        self.recovered+=1
        guard.log.info('decoder.recovered ms=%.1f depth=%d worker_ms=%.1f',
                       (time.monotonic()-self.since)*1000,self.qsize(),self.worker_ms)
        self.since=self.resume_pts=None
        return True


def install(pc,track,on_overflow):
    receiver=next(r for r in pc.getReceivers() if r.track is track)
    if (receiver._RTCRtpReceiver__decoder_thread is not None or
        not receiver._RTCRtpReceiver__decoder_queue.empty() or not track._queue.empty()):
        raise RuntimeError('Decoder already active')

    def recover(buffer):
        if track.kind=='video':
            # aiortc 1.18.0 consumes this event on the next RTP packet, requests
            # a rate-limited RTCP PLI and rejects dependent pictures until a keyframe.
            receiver._RTCRtpReceiver__decoder_error.set()
        on_overflow(buffer)

    receiver._RTCRtpReceiver__decoder_queue=Encoded(track.kind,recover)
    track._queue=Decoded(2 if track.kind=='video' else 8)
    return receiver._RTCRtpReceiver__decoder_queue
