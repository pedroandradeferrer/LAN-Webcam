import asyncio as aio, hashlib, ipaddress, json, secrets, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from aiohttp import web, WSMsgType
import aioice.ice
from aiortc import RTCPeerConnection, RTCConfiguration, RTCSessionDescription
from aiortc.mediastreams import MediaStreamError
from aiortc.sdp import candidate_from_sdp
from av import AudioResampler
from media import ASSETS, Effects
from identity import Identity
import guard, queues04

class Discovery(aio.DatagramProtocol):
    def __init__(self,server):self.server=server
    def connection_made(self,t):self.transport=t
    def datagram_received(self,data,addr):
        s=self.server
        if ipaddress.ip_address(addr[0]) in s.net and data==('LANWC1 '+s.keys.id).encode():
            self.transport.sendto(data+b' '+s.ip.encode(),addr)

class Engine:
    def __init__(self,cidr,event,folder=None):
        iface=ipaddress.ip_interface(cidr)
        self.net,self.ip=iface.network,str(iface.ip)
        self.event=event
        self.keys=Identity(self.ip,folder)
        self.loop=aio.new_event_loop()
        self.effect=0
        self.generation=0
        self.pool=ThreadPoolExecutor(1)
        self.fx=Effects()
        self.frame_ready=aio.Event()
        self.preview_visible=True
        self.clients=set()
        self.active=self.pending=self.pc=self.latest=self.transport=None
        self.video_fault=False
        self.memory_pause=False
        self.disconnecting=None
        self.tracks=set()
        self.runners=[]
        self.worker=self.monitor=None
        self.closing=False
        self.errors=0
        self.retry=0
        self.rate=10000
        self.video_queue=None
        self.effective_rate=self.rate
        self.pin=''
        self.deadline=0
        self.packet=None
        self.sequence=0
        self.url='http://127.0.0.1:8272/#'+self.keys.obs

    def renew(self):
        self.pin=self.keys.fixed or str(100000+secrets.randbelow(900000))
        self.deadline=time.monotonic()+120
        self.event('pin',(self.pin,bool(self.keys.fixed),bool(self.keys.trust)))

    def command(self,cmd,value=None):
        return aio.run_coroutine_threadsafe(self.action(cmd,value),self.loop)

    async def action(self,cmd,value=None):
        if self.video_fault:return
        try:await aio.wait_for(self._action(cmd,value),4)
        except Exception as exc:await self.stop_video(exc,'command')

    async def _action(self,cmd,value):
        if self.memory_pause:return
        if cmd=='renew':self.renew()
        if cmd=='fixed':
            self.keys.fixed='' if self.keys.fixed else str(100000+secrets.randbelow(900000))
            self.keys.save('pin',self.keys.fixed)
            self.renew()
        if cmd=='forget':
            self.keys.trust=''
            self.keys.save('trusted','')
            self.renew()
            await self.action('stop')
        if cmd=='accept' and self.pending and not self.pending.done():self.pending.set_result(value)
        if cmd=='effect':
            self.generation+=1
            self.effect=value
            self.latest=self.packet=None
            await self.blank()
        if cmd=='rate':self.rate=self.effective_rate=value
        ws=self.active
        if not ws:return
        if cmd=='stop':
            if self.pending and not self.pending.done():self.pending.set_result(0)
            await ws.send_json(dict(type='terminate'))
            await ws.close()
        if cmd=='adjust':await ws.send_json(dict(type='adjust',key=value[0],value=str(value[1])))
        if cmd=='rate':await ws.send_json(dict(type='profile',rate=value))

    async def phone(self,req):
        remote=req.remote
        if ipaddress.ip_address(remote) not in self.net or req.headers.get('Origin')!='https://'+self.ip+':8273':raise web.HTTPForbidden()
        ws=web.WebSocketResponse(max_msg_size=65536,heartbeat=40,receive_timeout=100)
        await ws.prepare(req)
        try:
            hello=await aio.wait_for(ws.receive_json(),8)
            if not isinstance(hello,dict):return ws
            token=hello.get('token','')
            if not isinstance(token,str) or not token or len(token)>100:return ws
            now=time.monotonic()
            resume=bool(self.keys.trust) and secrets.compare_digest(self.keys.trust,hashlib.sha256(token.encode()).hexdigest())
            reason=None
            if self.video_fault or self.memory_pause or self.closing:reason=b'busy'
            elif self.active:reason=b'busy'
            elif not resume:
                if now<self.retry:reason=b'slow'
                elif not secrets.compare_digest(token.encode(),self.pin.encode()) or (not self.keys.fixed and now>=self.deadline):
                    self.errors+=1
                    reason=b'trust' if len(token)==43 else b'pin'
                    if self.errors>=5:self.errors=0;self.retry=now+60;reason=b'slow'
            if reason:
                await ws.close(code=1008,message=reason)
                return ws
            self.errors=0
            self.active=ws
            if not resume:
                self.pending=self.loop.create_future()
                await ws.send_json(dict(type='waiting'))
                self.event('request',remote)
                choice=await aio.wait_for(self.pending,75)
                self.pending=None
                if not choice:return ws
            device=None
            if not resume and choice==2:
                device=secrets.token_urlsafe(32)
                self.keys.trust=hashlib.sha256(device.encode()).hexdigest()
                self.keys.save('trusted',self.keys.trust)
            self.event('connecting',remote)
            await ws.send_json(dict(type='ready',device=device))
            candidates=0
            async for item in ws:
                if self.video_fault or self.disconnecting is ws:break
                if item.type==WSMsgType.ERROR:raise ws.exception() or ConnectionError()
                if item.type!=WSMsgType.TEXT:break
                m=json.loads(item.data)
                kind=m['type']
                if kind=='offer' and not self.pc:await aio.wait_for(self.offer(ws,m['sdp']),15)
                elif kind=='ice' and self.pc:
                    candidates+=1
                    if candidates>64:raise ValueError()
                    line=m['candidate']
                    if len(line)>1024 or not line.startswith('candidate:'):continue
                    c=candidate_from_sdp(line[10:])
                    if c.type=='host' and c.protocol.lower()=='udp' and c.ip==remote and 0<c.port<65536:
                        c.sdpMid=self.mid
                        await self.pc.addIceCandidate(c)
                elif kind in ('health','controls','unsupported'):self.event(kind,m)
        except (ConnectionError,TimeoutError) as error:
            if self.active is ws:guard.record('disconnect',error)
        except Exception as error:
            if self.active is ws:await self.stop_video(error,'signal')
        finally:
            if self.active is ws:
                self.pending=None
                await self.release_media()
                self.event('end',None)
                await self.blank()
                self.active=None
                if self.disconnecting is ws:self.disconnecting=None
                if not self.video_fault and not self.closing:
                    if self.memory_pause:self.event('pause',None)
                    else:self.renew()
        return ws

    async def offer(self,ws,sdp):
        media=[l for l in sdp.splitlines() if l.startswith('m=')]
        if len(media)>2 or sum(l.startswith('m=video ') for l in media)!=1 or any(not l.startswith(('m=video ','m=audio ')) for l in media) or 'a=candidate:' in sdp:raise ValueError()
        self.mid=next(l[6:] for l in sdp.splitlines() if l.startswith('a=mid:'))
        self.effective_rate=self.rate
        pc=self.pc=RTCPeerConnection(RTCConfiguration(iceServers=[]))
        @pc.on('track')
        def track(t):
            def overflow(buffer):
                if self.pc is not pc or t.kind!='video' or self.video_fault:return
                self.generation+=1
                self.latest=self.packet=None
                self.event('stats','Recuperando vídeo…')
                if len(buffer.recent) in (2,4,6):
                    lower=max(1500,int(self.effective_rate*.65))
                    if lower<self.effective_rate:
                        self.effective_rate=lower
                        task=aio.create_task(self.reduce_rate(ws,pc,lower))
                        self.tracks.add(task)
                        task.add_done_callback(self.tracks.discard)
            buffer=queues04.install(pc,t,overflow)
            if t.kind=='video':self.video_queue=buffer
            task=aio.create_task(self.receive(t,pc,buffer))
            self.tracks.add(task)
            task.add_done_callback(self.tracks.discard)
        @pc.on('connectionstatechange')
        async def state():
            if self.pc is pc and pc.connectionState=='failed':
                guard.record('ice',ConnectionError())
                await ws.close()
        await pc.setRemoteDescription(RTCSessionDescription(sdp=sdp,type='offer'))
        for tr in pc.getTransceivers():tr.direction='recvonly'
        await pc.setLocalDescription(await pc.createAnswer())
        await ws.send_json(dict(type='answer',sdp=pc.localDescription.sdp))
        await ws.send_json(dict(type='profile',rate=self.rate))

    async def reduce_rate(self,ws,pc,rate):
        if self.pc is not pc or rate!=self.effective_rate:return
        try:
            await aio.wait_for(ws.send_json(dict(type='profile',rate=rate)),2)
            guard.log.info('decoder.rate target_kbps=%d',rate)
        except (ConnectionError,TimeoutError) as exc:guard.record('decoder.rate',exc)

    async def receive(self,track,pc,buffer):
        start=time.monotonic()
        count=0
        try:
            audio=AudioResampler(format='s16',layout='mono',rate=48000) if track.kind=='audio' else None
            while self.pc is pc:
                f=await aio.wait_for(track.recv(),20) if audio is None else await track.recv()
                if self.pc is not pc or self.video_fault or self.disconnecting is self.active:return
                if track.kind=='audio':
                    if self.clients:
                        for block in audio.resample(f):
                            data=b'AUD0'+block.to_ndarray().tobytes()
                            for client in tuple(self.clients):
                                if not client.closed:
                                    try:await aio.wait_for(client.send_bytes(data),.25)
                                    except Exception as exc:
                                        guard.record('obs.audio',exc)
                                        self.clients.discard(client)
                                        await self.cleanup(client.close(),'obs.close')
                    continue
                if self.video_fault or self.pc is not pc:return
                if min(f.width,f.height)<=0 or max(f.width,f.height)>1920 or f.width*f.height>1920*1080:
                    await self.stop_video(ValueError("frame dimensions"))
                    return
                if not buffer.accept(f.pts):continue
                self.latest=(pc,f)
                self.frame_ready.set()
                count+=1
                elapsed=time.monotonic()-start
                if elapsed>=1:
                    cap=f' • alvo {self.effective_rate} kbps' if self.effective_rate!=self.rate else ''
                    self.event('stats',f'{f.width} × {f.height}     •     {count/elapsed:.0f} FPS'+cap)
                    count=0;start=time.monotonic()
        except Exception as exc:
            if self.pc is pc and self.active and not self.active.closed:
                if isinstance(exc,(TimeoutError,ConnectionError)) or isinstance(exc,MediaStreamError):
                    await self.disconnect_session('receive.'+track.kind)
                else:await self.stop_video(exc,'receive.'+track.kind)

    async def cleanup(self,operation,stage):
        try:await aio.wait_for(operation,2)
        except Exception as exc:
            guard.record(stage,exc)
            if stage in ('peer.close','buffers.reset') and not self.video_fault:await self.stop_video(exc,stage)

    async def release_media(self):
        self.generation+=1
        pc,self.pc=self.pc,None
        self.video_queue=None
        self.latest=self.packet=None
        tasks=self.tracks-{aio.current_task()}
        self.tracks.clear()
        for task in tasks:task.cancel()
        if tasks:await aio.gather(*tasks,return_exceptions=True)
        if pc:
            await self.cleanup(pc.close(),'peer.close')
            await self.cleanup(self.loop.run_in_executor(self.pool,self.fx.close),'buffers.reset')

    async def disconnect_session(self,reason):
        # phone() owns cleanup. Keep the listener, OBS clients and credentials.
        ws=self.active
        if not ws or self.disconnecting is ws or self.video_fault:return
        self.disconnecting=ws
        self.generation+=1
        self.latest=self.packet=None
        guard.log.warning('session.end reason=%s',reason)
        if self.pending and not self.pending.done():self.pending.set_result(0)
        if not self.memory_pause:
            self.event('error','Transmissão interrompida. Reconecte pelo celular.')
        if not ws.closed:
            await self.cleanup(ws.send_json(dict(type='terminate')),'phone.notify')
            await self.cleanup(ws.close(),'phone.close')

    async def stop_video(self,exc,stage='video'):
        if self.video_fault:return
        self.video_fault=True
        self.latest=self.packet=None
        guard.record(stage,exc)
        message="Vídeo bloqueado • "+type(exc).__name__
        if stage=='memory' and isinstance(exc,MemoryError) and exc.args:
            state='antes da conexão' if self.active is None else 'durante a conexão'
            message=f'Limite preventivo de memória {state} ({exc.args[0]} de {guard.SOFT//guard.MIB} MiB)'
        try:self.event("fault",message)
        except Exception as err:guard.record('fault.ui',err)
        if self.pending and not self.pending.done():self.pending.set_result(0)
        ws=self.active
        await self.release_media()
        if ws and not ws.closed:
            await self.cleanup(ws.send_json(dict(type='terminate')),'phone.notify')
            await self.cleanup(ws.close(),'phone.close')
        await aio.gather(*(self.cleanup(c.close(),'obs.close') for c in tuple(self.clients)))
        self.clients.clear()

    async def watch(self):
        sample=0
        while not self.video_fault:
            try:
                size=guard.usage()
                if sample%60==0:
                    guard.log.info('private_mib=%d tracks=%d viewers=%d',size//guard.MIB,len(self.tracks),len(self.clients))
                sample+=1
                if size>=guard.SOFT and not self.memory_pause:
                    self.memory_pause=True
                    guard.log.warning('memory.pause private_mib=%d',size//guard.MIB)
                    self.latest=self.packet=None
                    self.event('pause',None)
                    await self.disconnect_session('memory.soft')
                elif self.memory_pause and self.active is None and size<480*guard.MIB:
                    self.memory_pause=False
                    guard.log.info('memory.resume private_mib=%d',size//guard.MIB)
                    self.renew()
                    self.event('error','Memória liberada. Reconecte pelo celular.')
            except Exception as exc:
                await self.stop_video(exc,'memory')
                return
            buf=getattr(self,'video_queue',None)
            if buf is not None:
                if sample%20==0:
                    guard.log.info('decoder depth=%d high=%d worker_ms=%.1f recovered=%d',
                                   buf.qsize(),buf.high,buf.worker_ms,buf.recovered)
                if buf.since is not None and time.monotonic()-buf.since>=10:
                    await self.disconnect_session('decoder.recovery')
            await aio.sleep(.5)

    async def frames(self):
        next_preview=0
        while True:
            await self.frame_ready.wait()
            self.frame_ready.clear()
            if self.latest is None:continue
            pc,frame=self.latest
            self.latest=None
            mode=self.effect
            generation=self.generation
            send=bool(self.clients)
            now=time.monotonic()
            preview=self.preview_visible and now>=next_preview
            if not send and not preview:
                frame=pc=None
                continue
            if preview:next_preview=now+.060
            def render(frame=frame,mode=mode,generation=generation,send=send,preview=preview):
                return self.fx.render(frame.to_ndarray(format='bgr24'),mode,send,generation,preview=preview)
            try:
                image,packet=await aio.wait_for(self.loop.run_in_executor(self.pool,render),10)
                if not self.video_fault and self.pc is pc and generation==self.generation:
                    if image is not None and self.preview_visible:self.event('image',image)
                    self.packet=packet
                    self.sequence+=1
            except Exception as exc:
                await self.stop_video(exc)
                return
            finally:
                render=frame=image=packet=pc=None

    async def blank(self):
        for client in tuple(self.clients):
            if not client.closed:await self.cleanup(client.send_str('clear'),'obs.clear')

    async def viewer(self,req):
        if req.headers.get('Origin')!='http://127.0.0.1:8272':raise web.HTTPForbidden()
        ws=web.WebSocketResponse(max_msg_size=256,heartbeat=30)
        await ws.prepare(req)
        try:
            if not secrets.compare_digest((await ws.receive_str(timeout=5)).encode(),self.keys.obs.encode()):return ws
            if self.video_fault or self.closing or len(self.clients)>=4:return ws
            self.clients.add(ws)
            self.event('obs',len(self.clients))
            last=None
            async for msg in ws:
                if msg.data=='decode-error':
                    guard.record('obs.decode',ValueError())
                    break
                if msg.data!='next' or self.video_fault:break
                for _ in range(25):
                    if ws.closed or self.packet is not None and self.sequence!=last:break
                    await aio.sleep(.005)
                if self.packet is None or self.sequence==last:
                    await aio.wait_for(ws.send_str("wait"),1)
                    continue
                if ws.closed:break
                last=self.sequence
                await aio.wait_for(ws.send_bytes(self.packet),1)
        except Exception as exc:
            if ws in self.clients:guard.record('obs.video',exc)
        finally:
            self.clients.discard(ws)
            self.event('obs',len(self.clients))
        return ws

    async def start(self):
        guard.protect()
        # Only the selected LAN address may be advertised as an ICE candidate.
        aioice.ice.get_host_addresses=lambda use_ipv4,use_ipv6:[self.ip] if use_ipv4 else []
        async def apk(request):
            if ipaddress.ip_address(request.remote) not in self.net:raise web.HTTPForbidden()
            return web.FileResponse(ASSETS/'LAN-Webcam-0.4.0.apk',headers={'Content-Type':'application/vnd.android.package-archive'})
        async def source(request):return web.FileResponse(ASSETS/'obs.html',headers={'Cache-Control':'no-store'})
        self.runners=[]
        for addr,port,tls,routes in [(self.ip,8273,self.keys.tls,[('/socket',self.phone),('/LAN-Webcam-0.4.0.apk',apk)]),('127.0.0.1',8272,None,[('/',source),('/stream',self.viewer)])]:
            app=web.Application()
            for route,handler in routes:app.router.add_get(route,handler)
            runner=web.AppRunner(app,access_log=None,shutdown_timeout=1)
            await runner.setup()
            self.runners.append(runner)
            await web.TCPSite(runner,addr,port,ssl_context=tls).start()
        try:self.transport,_=await self.loop.create_datagram_endpoint(lambda:Discovery(self),local_addr=(self.ip if self.ip=='127.0.0.1' else '0.0.0.0',8274))
        except OSError:self.event('error','Descoberta indisponível • use IP e PIN')
        self.worker=aio.create_task(self.frames())
        self.monitor=aio.create_task(self.watch())
        self.renew()

    async def shutdown(self):
        self.closing=True
        if self.transport:self.transport.close()
        if self.active:await self.cleanup(self.active.close(),'phone.close')
        await self.release_media()
        for ws in tuple(self.clients):await self.cleanup(ws.close(),'obs.close')
        tasks=[t for t in (self.worker,self.monitor) if t]
        for task in tasks:task.cancel()
        await aio.gather(*tasks,return_exceptions=True)
        for runner in self.runners:await self.cleanup(runner.cleanup(),'server.close')
        await self.cleanup(self.loop.run_in_executor(self.pool,self.fx.close),'effects.close')
        self.pool.shutdown(wait=False)
    def run(self):
        aio.set_event_loop(self.loop)
        self.loop.set_exception_handler(lambda loop,context:loop.create_task(
            self.stop_video(context.get('exception') or RuntimeError(),'asyncio')))
        try:
            self.loop.run_until_complete(self.start())
            self.loop.run_forever()
        except Exception as e:
            guard.record('startup',e)
            self.event('fault','Falha ao iniciar receptor')
        finally:
            try:self.loop.run_until_complete(self.shutdown())
            finally:self.loop.close()
