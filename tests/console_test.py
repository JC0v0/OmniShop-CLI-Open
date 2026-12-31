"""Synthetic console belonging only to this test. No keys in argv, environment or files."""
import ctypes as c, subprocess as sp, tempfile, pathlib, os, sys, json, time, secrets, shutil, sqlite3
from ctypes import wintypes as w
P=pathlib.Path
if __name__=='__main__' and len(sys.argv)==1:
    result=sp.run([sys.executable,'-I',str(P(__file__).resolve()),'isolated'],creationflags=sp.DETACHED_PROCESS,capture_output=True,timeout=90)
    sys.stdout.buffer.write(result.stdout);sys.stderr.buffer.write(result.stderr);sys.exit(result.returncode)
assert __name__=='__main__' and sys.argv[1:]==['isolated']
k=c.WinDLL('kernel32',use_last_error=True)
k.CreateFileW.restype=w.HANDLE
class Event(c.Structure):
    _fields_=[('kind',w.WORD),('down',w.BOOL),('repeat',w.WORD),('vk',w.WORD),('scan',w.WORD),('ch',w.WCHAR),('control',w.DWORD)]
assert c.sizeof(Event)==20
with tempfile.TemporaryDirectory(dir=P(__file__).resolve().parent) as d:
    folder=P(d);bin=P(__file__).resolve().parents[1];exe=folder/'omnishop.exe';lib=folder/'native'/'e_sqlcipher.dll'
    lib.parent.mkdir()
    shutil.copyfile(bin/exe.name,exe);shutil.copyfile(bin/"native"/lib.name,lib)
    env={k:os.environ[k] for k in ['SystemRoot','WINDIR']};env.update(PATH='',TEMP=d,TMP=d,USERPROFILE=d,LOCALAPPDATA=d,APPDATA=d)
    key=secrets.token_hex(32);bad=secrets.token_hex(32)
    def run(cmd,inputs,code):
        info=sp.STARTUPINFO();info.dwFlags|=sp.STARTF_USESHOWWINDOW;info.wShowWindow=0
        with sp.Popen([exe,*cmd.split()],stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.PIPE,env=env,cwd=d,creationflags=sp.CREATE_NEW_CONSOLE,startupinfo=info) as child:
            try:
                if inputs:
                    for _ in range(150):
                        if k.AttachConsole(child.pid):break
                        time.sleep(.01)
                    else:raise RuntimeError('private child console unavailable')
                    h=w.HANDLE(k.CreateFileW('CONIN$',0xc0000000,3,None,3,0,None));mode=w.DWORD()
                    for _ in range(250):
                        if k.GetConsoleMode(h,c.byref(mode)) and not mode.value&4:break
                        time.sleep(.01)
                    else:raise RuntimeError('no hidden prompt')
                    text=''.join(s+'\r' for s in inputs);events=(Event*len(text))()
                    for i,x in enumerate(text):events[i]=Event(1,1,1,13 if x=='\r' else ord(x.upper()),0,x,0)
                    n=w.DWORD();assert k.WriteConsoleInputW(h,events,len(events),c.byref(n)) and n.value==len(events)
                    k.CloseHandle(h);k.FreeConsole()
                out,err=child.communicate(timeout=12)
            finally:
                if child.poll() is None:child.kill()
            assert all(s.encode() not in out+err for s in [key,bad]);assert not err
            body=json.loads(out);got=body.get('error',{}).get('code','ok')
            assert got==code,(cmd,got,code)
            assert (child.returncode==0)==(code=='ok')
            print('PASS',cmd.split()[0:2],code,flush=True)
    db=folder/'data/auth223-v1/accounts.db'
    run('auth list',[],'vault_locked');assert not db.exists()
    run('auth init --unlock',[key,bad],'confirmation_mismatch');assert not db.exists()
    run('auth init --unlock',[key,key],'ok');before=db.read_bytes();assert not before.startswith(b'SQLite format 3\0') and key.encode() not in before
    with sqlite3.connect('file:'+db.as_posix()+'?mode=ro',uri=True) as cx:
        try:cx.execute('select * from sqlite_master').fetchall()
        except sqlite3.DatabaseError:pass
        else:raise AssertionError('readable by ordinary SQLite')
    cx.close()
    run('auth list --unlock',[key],'ok');run('auth list --unlock',[bad],'unlock_failed_or_corrupt');assert db.read_bytes()==before
    run('auth init --unlock',[bad,bad],'vault_already_exists');assert db.read_bytes()==before
    lib.unlink();run('auth list --unlock',[key],'sqlcipher_unavailable');assert db.read_bytes()==before
    lib.write_bytes(b'invalid');run('auth list --unlock',[key],'sqlcipher_unavailable');assert db.read_bytes()==before
    shutil.copyfile(bin/"native"/lib.name,lib);db.unlink();cx=sqlite3.connect(db);cx.execute('create table fixture(n)');cx.close();plain=db.read_bytes()
    run('auth list --unlock',[key],'plaintext_database_rejected');assert db.read_bytes()==plain
    db.unlink();(db.parent/'orphan-profile').mkdir();run('auth init --unlock',[key,key],'vault_recovery_required');assert not db.exists()
    print('PASS separate console, no echo, restart, no fallback, plaintext and wrong key preserved')
