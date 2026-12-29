import json,os,secrets,socket,subprocess,sys,tempfile,time,urllib.request,urllib.error,pathlib,sqlite3
binary=pathlib.Path(sys.argv[1]).resolve()
with socket.socket() as s:
    s.bind(('127.0.0.1',0));port=s.getsockname()[1]
url=f'http://127.0.0.1:{port}/api/'
code=secrets.token_hex(32); secret=secrets.token_hex(32)
pw=secrets.token_hex(16);newpw=secrets.token_hex(16)
def call(endpoint,token='',expected=200,**data):
    headers={'Content-Type':'application/json','Authorization':'Bearer '+token}
    req=urllib.request.Request(url+endpoint,headers=headers,data=json.dumps(data).encode() if data or endpoint=='logout' else None)
    try: res=urllib.request.urlopen(req,timeout=10)
    except urllib.error.HTTPError as e:res=e
    body=res.read();assert res.status==expected,(endpoint,res.status,expected,body[:80]);return json.loads(body)
with tempfile.TemporaryDirectory() as d:
    def start():
        p=subprocess.Popen([binary],cwd=d,env=dict(os.environ,HARBOR_JWT=secret,HARBOR_SETUP=code,HARBOR_PORT=str(port)))
        for i in range(80):
            if p.poll() is not None:raise AssertionError('account API failed to start')
            try:call('status');return p
            except urllib.error.URLError:time.sleep(.05)
        p.kill();raise AssertionError('startup timeout')
    p=start()
    try:
        assert not call('status')['configured']
        a=dict(organization='Harbor',name='Owner',email='owner@example.test',password=pw)
        call('setup',expected=403,code='wrong',**a)
        owner=call('setup',code=code,**a)['token'];call('setup',expected=409,code=code,**a)
        assert call('status')['configured'];assert call('me',owner)['role']=='owner'
        call('members',expected=401);call('login',expected=401,email=a['email'],password='wrong')
        m=dict(name='Rekan',email='peer@example.test',password=pw)
        invite=call('invite',owner,email=m['email'])['code'];iid=call('invites',owner)[0]['id']
        call('revoke',owner,id=iid);call('join',expected=403,code=invite,**m)
        invite=call('invite',owner,email=m['email'])['code']
        call('join',expected=403,code=invite,**dict(m,email='other@example.test'))
        user=call('join',code=invite,**m)['token'];call('join',expected=403,code=invite,**m)
        assert not call('invites',owner);call('members',user,403)
        mid=call('me',user)['id'];oid=call('me',owner)['id']
        call('member',owner,403,id=oid,role='member',active=False)
        call('member',owner,id=mid,role='admin',active=True);call('me',user,401)
        login=lambda password:call('login',email=m['email'],password=password)['token']
        admin=login(pw);assert len(call('members',admin))==2
        call('member',admin,403,id=oid,role='member',active=False)
        call('member',owner,id=mid,role='member',active=False);call('me',admin,401)
        call('login',expected=401,email=m['email'],password=pw)
        call('member',owner,id=mid,role='member',active=True)
        user=login(pw);call('password',user,password=pw,new_password=newpw);call('me',user,401)
        user=login(newpw);call('logout',user);call('me',user,401)
        p.terminate();p.wait();p=start();assert call('me',login(newpw))['organization']=='Harbor'
        assert all(x.encode() not in f.read_bytes() for f in pathlib.Path(d).glob('*.sqlite*') for x in (pw,newpw,code,secret,invite))
        print('PASS bootstrap, auth, roles, invitations, suspension, password, logout, restart, storage')
    finally:p.terminate();p.wait()
