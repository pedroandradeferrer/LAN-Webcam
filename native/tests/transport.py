import sys, tempfile, asyncio, pathlib, json, hashlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from desktop import networks
from engine import Engine
from aiohttp import ClientSession,Fingerprint
from aiortc import RTCPeerConnection,RTCConfiguration,RTCSessionDescription
from media import ASSETS

async def exercise(s):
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
        pc=RTCPeerConnection(RTCConfiguration(iceServers=[]))
        pc.addTransceiver('video',direction='sendonly')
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
        print('ICE + DTLS OK (sem mídia)')
        await ws.close()
        await pc.close()
        for _ in range(50):
            if not s.active:break
            await asyncio.sleep(.05)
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

with tempfile.TemporaryDirectory() as d:
    s=Engine('127.0.0.1/32',lambda k,v:print(k,v) if k=='error' else None,pathlib.Path(d))
    asyncio.set_event_loop(s.loop)
    try:s.loop.run_until_complete(asyncio.wait_for(exercise(s),25))
    finally:s.loop.run_until_complete(s.shutdown());s.loop.close()
