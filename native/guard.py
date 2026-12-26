"""Limits for the Windows receiver. Never start media without a verified Job."""
import os
import sys
import logging
import logging.handlers
from pathlib import Path

MIB=1024**2
HARD=768*MIB
SOFT=560*MIB
_job=None
log=logging.getLogger('lanwebcam04')

def configure_log(folder=None):
    root=folder or Path(os.environ['LOCALAPPDATA'])/'LanWebcamNative'
    root.mkdir(parents=True,exist_ok=True)
    if not log.handlers:
        handler=logging.handlers.RotatingFileHandler(root/'receiver.log',maxBytes=512*1024,
                                                     backupCount=3,encoding='utf-8')
        handler.setFormatter(logging.Formatter('%(asctime)s %(levelname)s %(message)s'))
        log.addHandler(handler)
        log.setLevel(logging.INFO)
        log.propagate=False

def protect():
    global _job
    if _job is not None:return
    configure_log()
    import win32api,win32job
    import uuid
    job=win32job.CreateJobObject(None,'LANWebcam-'+uuid.uuid4().hex)
    info=win32job.JobObjectExtendedLimitInformation
    limits=win32job.QueryInformationJobObject(job,info)
    flags=win32job.JOB_OBJECT_LIMIT_PROCESS_MEMORY|win32job.JOB_OBJECT_LIMIT_JOB_MEMORY
    limits['BasicLimitInformation']['LimitFlags']=flags
    limits['ProcessMemoryLimit']=HARD
    limits['JobMemoryLimit']=HARD
    win32job.SetInformationJobObject(job,info,limits)
    process=win32api.GetCurrentProcess()
    win32job.AssignProcessToJobObject(job,process)
    actual=win32job.QueryInformationJobObject(job,info)
    if (not win32job.IsProcessInJob(process,job) or
        actual['BasicLimitInformation']['LimitFlags'] & flags != flags or
        any(actual[k]!=HARD for k in ('JobMemoryLimit','ProcessMemoryLimit'))):
        raise RuntimeError('Job Object não confirmado')
    if not 0<usage()<SOFT:raise MemoryError()
    _job=job
    log.info('startup version=0.4.3 hard_mib=%d soft_mib=%d',HARD//MIB,SOFT//MIB)

def usage():
    import win32api,win32process
    counters=win32process.GetProcessMemoryInfo(win32api.GetCurrentProcess())
    return counters.get('PrivateUsage') or counters['PagefileUsage']

def record(stage,exc):
    # Never include exception text, locals, credentials, SDP, images or addresses.
    try:
        tb=exc.__traceback__
        where=[]
        while tb:
            where.append('%s:%d'%(Path(tb.tb_frame.f_code.co_filename).name,tb.tb_lineno))
            tb=tb.tb_next
        log.error('stage=%s exception=%s stack=%s',stage,type(exc).__name__,' > '.join(where[-8:]))
    except Exception:
        pass

def bootstrap():
    try:protect()
    except Exception as exc:
        record('startup.limit',exc)
        raise SystemExit('Limite de memória indisponível. Receptor bloqueado.') from None

def supervise(loop):
    """Only for the standalone desktop process. No dependency on Qt timers."""
    import threading,time
    done=threading.Event()
    last=time.monotonic()
    def beat():
        nonlocal last
        last=time.monotonic()
        if not done.is_set():loop.call_later(1,beat)
    def monitor():
        while not done.wait(1):
            if time.monotonic()-last>20:
                record('watchdog.loop',TimeoutError())
                os._exit(71)
    try:loop.call_soon_threadsafe(beat)
    except RuntimeError:
        if loop.is_closed():return None
        raise
    threading.Thread(target=monitor,daemon=True,name='receiver-watchdog').start()
    return done

def checkpoint(stage):
    if _job is not None:
        log.info('startup_stage=%s private_mib=%d',stage,usage()//MIB)
