from pathlib import Path
import sys,asyncio,tempfile
sys.path.insert(0,str(Path('native/tests').resolve()))
from transport import Engine,exercise

async def probe(client,s,ws,pc,source,token,connect,codec):
    exe=Path('rust/target/release/lan-webcam-preview.exe')
    print('RUST_SIZE',exe.stat().st_size)
    p=await asyncio.create_subprocess_exec(str(exe),'--check',stdin=asyncio.subprocess.PIPE)
    try:
        p.stdin.write((s.url+'\n').encode())
        await p.stdin.drain()
        p.stdin.close()
        for mode in (0,2,0,2):
            await s.action('effect',mode)
            try:
                code=await asyncio.wait_for(p.wait(),3)
                assert code==0,code
                print('RUST_OK 15 RGB + 15 alpha Full HD')
                return
            except asyncio.TimeoutError:pass
        raise TimeoutError('No video')
    finally:
        if p.returncode is None:
            p.kill()
            await p.wait()

with tempfile.TemporaryDirectory() as d:
    s=Engine('127.0.0.1/32',lambda *args:None,Path(d))
    asyncio.set_event_loop(s.loop)
    try:s.loop.run_until_complete(asyncio.wait_for(exercise(s,probe,'VP8'),45))
    finally:
        s.loop.run_until_complete(s.shutdown())
        s.loop.close()
