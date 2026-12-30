"""Desktop sign-in and sharing against a temporary local account server: python3 tests/account.py
Set HARBOR_OLD_SERVER to an account server binary from before device sessions to also check that the desktop still signs in to it."""
import json,os,secrets,socket,subprocess,tempfile,time,urllib.request,pathlib
root=pathlib.Path(__file__).resolve().parents[1]
subprocess.run(['cargo','build','--locked','-p','sync-server'],cwd=root,check=True)
binary=root/'target/debug'/('sync-server.exe' if os.name=='nt' else 'sync-server')
old=os.environ.get('HARBOR_OLD_SERVER')
pw=secrets.token_hex(16);email='owner@example.test'
def start(binary,d):
    """Starts an account server with an owner and returns the process, its address and a request helper."""
    with socket.socket() as s:
        s.bind(('127.0.0.1',0));port=s.getsockname()[1]
    url=f'http://127.0.0.1:{port}';code=secrets.token_hex(32)
    p=subprocess.Popen([binary],cwd=d,env=dict(os.environ,HARBOR_JWT=secrets.token_hex(32),HARBOR_SETUP=code,HARBOR_PORT=str(port)))
    def call(path,token='',**data):
        req=urllib.request.Request(url+'/api/'+path,data=json.dumps(data).encode(),headers={'Content-Type':'application/json','Authorization':'Bearer '+token})
        return json.load(urllib.request.urlopen(req,timeout=10))
    try:
        for _ in range(80):
            if p.poll() is not None:raise SystemExit('account API failed to start')
            try:urllib.request.urlopen(url+'/api/status',timeout=5);break
            except OSError:time.sleep(.05)
        owner=call('setup',code=code,organization='Harbor',name='Owner',email=email,password=pw)['token']
    except BaseException:
        p.terminate();p.wait();raise
    return p,url,lambda path,**data:call(path,owner,**data)
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d,tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as legacy:
    servers=[start(binary,d)]
    try:
        p,url,call=servers[0]
        peer='peer@example.test';peerpw=secrets.token_hex(16)
        call('join',code=call('invite',email=peer)['code'],name='Rekan',email=peer,password=peerpw)
        env=dict(os.environ,TEST_ACCOUNT_URL=url,TEST_ACCOUNT_EMAIL=email,TEST_ACCOUNT_PASSWORD=pw,TEST_MEMBER_EMAIL=peer,TEST_MEMBER_PASSWORD=peerpw)
        env.pop('TEST_OLD_ACCOUNT_URL',None)
        if old:
            servers.append(start(pathlib.Path(old).resolve(),legacy));env['TEST_OLD_ACCOUNT_URL']=servers[1][1]
        for name in ('account','team'):
            test=subprocess.run(['cargo','test','--locked','-p','client',name+'::tests::live','--','--ignored','--exact'],cwd=root,env=env,stdout=subprocess.PIPE,text=True)
            print(test.stdout)
            if test.returncode or '1 passed' not in test.stdout:raise SystemExit(f'Desktop {name} test did not pass')
        print('PASS desktop sign-in, wrong password, unreachable server, token renewal, resume, sign-out of one device')
        print('PASS sign-in to a server without device sessions' if old else 'SKIP server without device sessions (HARBOR_OLD_SERVER not set)')
        print('PASS device keys, share, receive and open, wrong device, update, key replacement, withdraw')
    finally:
        for s in servers:s[0].terminate();s[0].wait()
