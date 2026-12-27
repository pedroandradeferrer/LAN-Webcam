from pathlib import Path
import os,sys,asyncio,tempfile,win32api,win32process,time
sys.path.insert(0,str(Path('native/tests').resolve()))
from transport import Engine,exercise

async def probe(client,s,ws,pc,source,token,connect,codec):
    exe=Path('rust/target/release/lan-webcam-preview.exe')
    print('RUST_SIZE',exe.stat().st_size)
    p=await asyncio.create_subprocess_exec(str(exe),'--check',stdin=asyncio.subprocess.PIPE)
    handle=win32api.OpenProcess(0x410,False,p.pid)
    async def monitor():
        peak=0
        while p.returncode is None:
            try:
                info=win32process.GetProcessMemoryInfo(handle)
                peak=max(peak,info.get('PrivateUsage') or info['PagefileUsage'])
            except Exception:break
            await asyncio.sleep(.05)
        print('RUST_PEAK_MIB',round(peak/1048576,1))
    watch=asyncio.create_task(monitor())
    start=time.monotonic()
    try:
        p.stdin.write((s.url+'\n').encode())
        await p.stdin.drain()
        p.stdin.close()
        async with asyncio.timeout(8):
            while not s.clients:
                if p.returncode is not None:raise RuntimeError('viewer stopped')
                await asyncio.sleep(.05)
        done=asyncio.create_task(p.wait())
        for mode in (0,2):
            await s.action('effect',mode)
            try:
                code=await asyncio.wait_for(asyncio.shield(done),12)
                assert code==0,code
                t=win32process.GetProcessTimes(handle)
                print('RUST_CPU_PERCENT',round((t['KernelTime']+t['UserTime'])/1e7/(time.monotonic()-start)/os.cpu_count()*100,2))
                print('RUST_OK 15 RGB + 15 alpha Full HD')
                return
            except asyncio.TimeoutError:print('MODE',mode,'sequence',s.sequence,'clients',len(s.clients),'fault',s.video_fault)
        raise TimeoutError('No video')
    finally:
        if p.returncode is None:
            p.kill()
            await p.wait()
        await watch
        handle.Close()

with tempfile.TemporaryDirectory() as d:
    s=Engine('127.0.0.1/32',lambda *args:None,Path(d))
    asyncio.set_event_loop(s.loop)
    try:s.loop.run_until_complete(asyncio.wait_for(exercise(s,probe,'VP8'),60))
    finally:
        s.loop.run_until_complete(s.shutdown())
        s.loop.close()
