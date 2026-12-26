import sys, tempfile, asyncio, pathlib, json, hashlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
import statistics, csv
HOUR="--hour" in sys.argv
import av, cv2, numpy as np
from aiortc import VideoStreamTrack
import guard
from engine import Engine
from aiohttp import ClientSession,Fingerprint
from aiortc import RTCPeerConnection,RTCConfiguration,RTCSessionDescription
from media import ASSETS

class IconTrack(VideoStreamTrack):
    """Send a public test image through the real local WebRTC connection."""
    async def recv(self):
        pts,base=await self.next_timestamp()
        if not hasattr(self,'image'):
            self.image=cv2.resize(cv2.imread(str(ASSETS/'icon.png')),(1920,1080))
        frame=av.VideoFrame.from_ndarray(self.image,format='bgr24')
        frame.pts,frame.time_base=pts,base
        return frame

async def verify_video(client,s,ws):
    rows=[]
    start=s.loop.time()
    modes=[0,1,2]*20 if HOUR else [0,1,2,0,1,2,0]
    duration=60 if HOUR else 8
    async with client.ws_connect('http://127.0.0.1:8272/stream',origin='http://127.0.0.1:8272') as viewer:
        await viewer.send_str(s.keys.obs)
        while not s.clients:await asyncio.sleep(.01)
        for index,mode in enumerate(modes):
            await ws.send_json(dict(type='health'))
            samples=[]
            next_sample=s.loop.time()
            last_frame=next_sample
            await s.action('effect',mode)
            assert await viewer.receive_str()=='clear'
            started=s.loop.time()
            count=0
            peak=0
            while s.loop.time()-started<duration or count<15:
                while True:
                    await viewer.send_str('next')
                    packet=(await viewer.receive()).data
                    if isinstance(packet,bytes):break
                    assert packet=='wait'
                n=int.from_bytes(packet[:4],'little')
                assert bool(n)==(mode==2)
                image=cv2.imdecode(np.frombuffer(packet[4:4+n if n else None],np.uint8),1)
                assert image.shape==(1080,1920,3)
                now=s.loop.time()
                assert now-last_frame<12 and not ws.closed
                last_frame=now
                if now>=next_sample:
                    samples.append(guard.usage()/guard.MIB)
                    next_sample=now+1
                count+=1
                peak=max(peak,guard.usage())
                assert not s.video_fault and peak<guard.SOFT
            elapsed=s.loop.time()-started
            assert count/elapsed>=1
            rows.append([index+1,mode,round(elapsed,2),count,round(statistics.median(samples),2),round(peak/guard.MIB,2)])
            print('1080p mode',mode,'frames',count,'peak sampled MiB',peak//guard.MIB,'end MiB',guard.usage()//guard.MIB)

    if HOUR:
        assert len(rows)==60 and sum(r[2] for r in rows)>=3599.7 and s.loop.time()-start>=3600
        with open('memory.csv','w',newline='') as out:
            writer=csv.writer(out)
            writer.writerow(['minute','mode','seconds','frames','median_private_MiB','sampled_peak_MiB'])
            writer.writerows(rows)
        for mode in range(3):
            values=[r[4] for r in rows if r[1]==mode][2:]
            delta=statistics.median(values[-4:])-statistics.median(values[:4])
            slope=statistics.linear_regression(range(len(values)),values).slope/3
            print('TREND',mode,'delta MiB',delta,'MiB/min',slope)
            assert delta<24 and slope<0.40, 'Possible sustained growth'
        print('TOTAL',sum(r[3] for r in rows),'frames',s.loop.time()-start,'seconds')

async def drain(ws):
    async for msg in ws:
        if msg.type.name=='ERROR':raise ConnectionError()

async def stream(ws,codec):
    pc=RTCPeerConnection(RTCConfiguration(iceServers=[]))
    source=IconTrack()
    transceiver=pc.addTransceiver(source,direction='sendonly')
    if codec:
        from aiortc import RTCRtpSender
        transceiver.setCodecPreferences([c for c in RTCRtpSender.getCapabilities('video').codecs
                                        if c.mimeType=='video/'+codec])
    offer=await pc.createOffer()
    await pc.setLocalDescription(offer)
    await ws.send_json(dict(type='offer',sdp=offer.sdp))
    for line in pc.localDescription.sdp.splitlines():
        if line.startswith('a=candidate:'):await ws.send_json(dict(type='ice',candidate=line[2:]))
    answer=await ws.receive_json()
    assert answer['type']=='answer',answer['type']
    await pc.setRemoteDescription(RTCSessionDescription(answer['sdp'],'answer'))
    for i in range(80):
        if pc.connectionState=='connected':break
        await asyncio.sleep(.1)
    assert pc.connectionState=='connected',pc.connectionState
    print('ICE + DTLS OK')
    return pc,source

async def exercise(s,probe=None,codec=None):
    await s.start()
    base=f'https://{s.ip}:8273'
    ssl=Fingerprint(bytes.fromhex(s.keys.fingerprint))
    async with ClientSession() as client:
        async with client.get(base+'/LAN-Webcam-0.4.0.apk',ssl=ssl) as response:
            assert await response.read()==(ASSETS/'LAN-Webcam-0.4.0.apk').read_bytes()
        print('Download OK')
        async with client.ws_connect('http://127.0.0.1:8272/stream',origin='http://127.0.0.1:8272') as viewer:
            await viewer.send_str(s.keys.obs)
            await viewer.send_str('next')
            assert await viewer.receive_str()=='wait'
        async def connect(token):
            ws=await client.ws_connect(base+'/socket',origin=base,ssl=ssl)
            await ws.send_json({'token':token})
            return ws
        bad=await connect('000000')
        assert (await bad.receive()).data==1008
        ws=await connect(s.pin)
        assert (await ws.receive_json())['type']=='waiting'
        await s.action('accept',2)
        token=(await ws.receive_json())['device']
        assert token
        pc,source=await stream(ws,codec)
        if probe:
            try:await probe(client,s,ws,pc,source,token,connect,codec)
            finally:
                await ws.close()
                await pc.close()
            return
        reader=asyncio.create_task(drain(ws))
        try:await verify_video(client,s,ws)
        finally:
            await ws.close()
            await reader
        await pc.close()
        for _ in range(50):
            if not s.active:break
            await asyncio.sleep(.05)
        if HOUR:
            await asyncio.sleep(5)
            assert not s.active and not s.pc and not s.tracks and s.latest is None and s.packet is None
            print('AFTER disconnect MiB',guard.usage()//guard.MIB)
        ws=await connect(token)
        assert (await ws.receive_json())['type']=='ready'
        print('Autorização persistente OK')
        stopping=asyncio.create_task(s.stop_video(ValueError(),'test.failure'))
        assert (await ws.receive_json())['type']=='terminate'
        await ws.close()
        await stopping
        assert s.video_fault and s.pc is None and s.latest is None and s.packet is None
        rejected=await connect(token)
        assert (await rejected.receive()).data==1008
        print('Bloqueio após falha OK')

if __name__=='__main__':
    temp=tempfile.TemporaryDirectory()
    d=temp.name
    s=Engine('127.0.0.1/32',lambda k,v:print(k,v) if k=='error' else None,pathlib.Path(d))
    asyncio.set_event_loop(s.loop)
    try:s.loop.run_until_complete(asyncio.wait_for(exercise(s),4000 if HOUR else 100))
    finally:
        s.loop.run_until_complete(s.shutdown());s.loop.close()
        print((pathlib.Path(guard.log.handlers[0].baseFilename)).read_text(encoding='utf8')[-1800:])
        temp.cleanup()
