"""Desktop sign-in and sharing against a temporary local account server: python3 tests/account.py"""
import json,os,secrets,socket,subprocess,tempfile,time,urllib.request,pathlib
root=pathlib.Path(__file__).resolve().parents[1]
subprocess.run(['cargo','build','--locked','-p','sync-server'],cwd=root,check=True)
binary=root/'target/debug'/('sync-server.exe' if os.name=='nt' else 'sync-server')
with socket.socket() as s:
    s.bind(('127.0.0.1',0));port=s.getsockname()[1]
url=f'http://127.0.0.1:{port}'
code=secrets.token_hex(32);pw=secrets.token_hex(16);email='owner@example.test'
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as d:
    p=subprocess.Popen([binary],cwd=d,env=dict(os.environ,HARBOR_JWT=secrets.token_hex(32),HARBOR_SETUP=code,HARBOR_PORT=str(port)))
    try:
        for _ in range(80):
            if p.poll() is not None:raise SystemExit('account API failed to start')
            try:urllib.request.urlopen(url+'/api/status',timeout=5);break
            except OSError:time.sleep(.05)
        def call(path,token='',**data):
            req=urllib.request.Request(url+'/api/'+path,data=json.dumps(data).encode(),headers={'Content-Type':'application/json','Authorization':'Bearer '+token})
            return json.load(urllib.request.urlopen(req,timeout=10))
        owner=call('setup',code=code,organization='Harbor',name='Owner',email=email,password=pw)['token']
        peer='peer@example.test';peerpw=secrets.token_hex(16)
        call('join',code=call('invite',owner,email=peer)['code'],name='Rekan',email=peer,password=peerpw)
        env=dict(os.environ,TEST_ACCOUNT_URL=url,TEST_ACCOUNT_EMAIL=email,TEST_ACCOUNT_PASSWORD=pw,TEST_MEMBER_EMAIL=peer,TEST_MEMBER_PASSWORD=peerpw)
        for name in ('account','team'):
            test=subprocess.run(['cargo','test','--locked','-p','client',name+'::tests::live','--','--ignored','--exact'],cwd=root,env=env,stdout=subprocess.PIPE,text=True)
            print(test.stdout)
            if test.returncode or '1 passed' not in test.stdout:raise SystemExit(f'Desktop {name} test did not pass')
        print('PASS desktop sign-in, wrong password, unreachable server, stale session')
        print('PASS device keys, share, receive and open, wrong device, update, key replacement, withdraw')
    finally:p.terminate();p.wait()
