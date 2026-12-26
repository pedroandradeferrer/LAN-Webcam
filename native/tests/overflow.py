"""Hold a real decoder briefly while RTP reception continues, only in CI."""
import asyncio,sys,tempfile,threading,time
from pathlib import Path
from unittest.mock import patch
import aiortc.rtcrtpreceiver as rtc
import cv2,numpy as np

baseline='--baseline' in sys.argv
if baseline:
    sys.path.insert(0,str(Path('reference/native').resolve()))
    import engine,guard
from transport import exercise,Engine,guard,stream

pause=threading.Event()
resume=threading.Event()
real_decoder=rtc.get_decoder

def delayed(codec):
    decoder=real_decoder(codec)
    class Wrapper:
        def decode(self,frame):
            if pause.is_set():
                pause.clear()
                resume.wait(2)
            return decoder.decode(frame)
    return Wrapper()

async def until(condition):
    async with asyncio.timeout(7):
        while not condition():await asyncio.sleep(.01)

async def probe(client,s,ws,pc,source,token,connect,codec):
    server=s.pc
    receiver=server.getReceivers()[0]
    q=receiver._RTCRtpReceiver__decoder_queue
    assert q.maxsize==16
    rates=[]
    async def read():
        async for msg in ws:
            if msg.type.name=='TEXT' and msg.json()['type']=='profile':
                rates.append(msg.json()['rate'])
    reader=asyncio.create_task(read())
    try:
        async with client.ws_connect('http://127.0.0.1:8272/stream',origin='http://127.0.0.1:8272') as viewer:
            await viewer.send_str(s.keys.obs)
            await until(lambda:s.packet is not None and rates)
            if not baseline:await s.action('rate',1500)
            with patch.object(receiver,'_send_rtcp_pli',wraps=receiver._send_rtcp_pli) as pli:
                for cycle in range(4):
                    if cycle==2:await s.action('rate',10000)
                    previous=pli.await_count
                    resume.clear()
                    pause.set()
                    try:
                        await until(lambda:q.failed if baseline else q.overflows>cycle)
                    finally:resume.set()
                    if baseline:
                        await until(lambda:s.video_fault)
                        await asyncio.sleep(.2)
                        assert 'stage=decoder.queue exception=BufferError' in Path(guard.log.handlers[0].baseFilename).read_text()
                        print('BASELINE BufferError confirmed, blocked=',s.video_fault)
                        return
                    start=time.monotonic()
                    color=220 if cycle%2==0 else 30
                    source.image[:128,:128]=color
                    await until(lambda:q.recovered>cycle)
                    assert pli.await_count>previous
                    delivered=0
                    async with asyncio.timeout(6):
                        while delivered<15:
                            await viewer.send_str('next')
                            packet=(await viewer.receive()).data
                            if packet=='wait':continue
                            assert isinstance(packet,bytes)
                            frame=cv2.imdecode(np.frombuffer(packet[4:],np.uint8),1)
                            assert frame.shape==(1080,1920,3)
                            if abs(frame[32:96,32:96].mean()-color)<12:delivered+=1
                    assert not s.video_fault and s.pc is server and pc.connectionState=='connected'
                    assert s.active and not ws.closed and q.high==16 and guard.usage()<guard.SOFT
                    if cycle==1:assert rates[-1]==1500
                    print('RECOVERY',cycle+1,'pli',pli.await_count-previous,'fresh',delivered,
                          'ms_to_15',round((time.monotonic()-start)*1000),'rate',rates[-1],
                          'depth',q.high,'drops',q.dropped,'MiB',guard.usage()//guard.MIB)
                assert 1500<=rates[-1]<10000 and rates[-1]==s.effective_rate
                assert min(rates)>=1500
            # Withhold keyframes for longer than the recovery window.
            with patch('queues04.is_keyframe',return_value=False):
                resume.clear()
                pause.set()
                try:await until(lambda:q.overflows>=5)
                finally:resume.set()
                async with asyncio.timeout(18):
                    while s.active is not None:await asyncio.sleep(.05)
            assert not s.video_fault and s.pc is None and not s.tracks
            assert s.monitor and not s.monitor.done() and not viewer.closed
            assert await viewer.receive_str(timeout=3)=='clear'
            again=await connect(token)
            assert (await again.receive_json())['type']=='ready'
            newpc,_=await stream(again,codec)
            try:
                await until(lambda:s.packet is not None)
                await viewer.send_str('next')
                packet=await viewer.receive_bytes(timeout=3)
                assert cv2.imdecode(np.frombuffer(packet[4:],np.uint8),1).shape==(1080,1920,3)
                assert s.pc is not server and s.active and not s.video_fault
                print('REJOIN OK',codec,'same receiver and OBS viewer, fresh 1080p')
            finally:
                await again.close()
                await newpc.close()
    finally:
        resume.set()
        reader.cancel()
        await asyncio.gather(reader,return_exceptions=True)

with tempfile.TemporaryDirectory() as folder,patch.object(rtc,'get_decoder',delayed):
    s=Engine('127.0.0.1/32',lambda *args:None,Path(folder))
    asyncio.set_event_loop(s.loop)
    try:s.loop.run_until_complete(asyncio.wait_for(exercise(s,probe,sys.argv[1]),65))
    finally:
        s.loop.run_until_complete(s.shutdown())
        s.loop.close()
        for line in Path(guard.log.handlers[0].baseFilename).read_text().splitlines()[-26:]:
            if 'decoder.' in line:print(line)
