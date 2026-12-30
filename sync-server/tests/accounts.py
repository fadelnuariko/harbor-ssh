import base64,json,os,secrets,socket,subprocess,sys,tempfile,time,urllib.request,urllib.error,pathlib,sqlite3,uuid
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
        # A device session renews the one-hour token and survives logout, until it is closed or the password, role or status of the account changes.
        device=lambda:call('session/open',email=m['email'],password=newpw)
        renew=lambda refresh,expected=200:call('session/renew',expected=expected,refresh=refresh)
        call('session/open',expected=401,email=m['email'],password='wrong');call('session/open',expected=400,email=m['email'])
        dev=device();other=device()['refresh'];assert call('me',dev['token'])['id']==mid
        again=renew(dev['refresh']);assert call('me',again['token'])['id']==mid and 'refresh' not in again
        renew('x'*72,401);call('session/renew',expected=400,email=m['email']);call('session/other',expected=400,refresh=other)
        call('session/close',refresh=other);renew(other,401);call('session/close',refresh=other);renew(dev['refresh'])
        call('logout',again['token']);call('me',again['token'],401);assert call('me',renew(dev['refresh'])['token'])['id']==mid
        dev=dev['refresh'];call('password',login(newpw),password=newpw,new_password=pw);renew(dev,401)
        call('password',login(pw),password=pw,new_password=newpw)
        dev=device()['refresh'];call('member',owner,id=mid,role='member',active=False);renew(dev,401)
        call('member',owner,id=mid,role='member',active=True);renew(dev,401)
        held=[device()['refresh'] for _ in range(11)];renew(held[0],401);renew(held[1]);renew(held[10])
        user=login(newpw);b=lambda n:base64.b64encode(secrets.token_bytes(n)).decode()
        ok,mk,sid=b(32),b(32),str(uuid.uuid4())
        g=lambda account,key,size=64:dict(account=account,key=key,encapped=b(32),sealed=b(size))
        put=lambda token,expected,grants,base=0,key=ok,id=sid:call('share',token,expected,id=id,base=base,label='Web',key=key,grants=grants)
        assert {x['id'] for x in call('devices',user)}=={oid,mid};call('device',owner,key=ok);call('device',owner,key=ok)
        call('device',owner,409,key=b(32));call('device',owner,400,key=b(31))
        put(owner,409,[g(mid,mk)]);call('device',user,key=mk)
        assert {x['id']:x['key'] for x in call('devices',owner)}=={oid:ok,mid:mk}
        # A member shares its own server; only the member may replace it, the member or a manager may withdraw it.
        own=str(uuid.uuid4());assert put(user,200,[g(oid,ok)],key=mk,id=own)['version']==1
        assert [x['id'] for x in call('access',user)]==[own] and [x['id'] for x in call('access',owner)]==[own]
        assert [(x['id'],x['sender']['id']) for x in call('shares',owner)]==[(own,mid)] and not call('shares',user)
        put(owner,409,[g(mid,mk)],id=own);put(owner,409,[g(mid,mk)],base=1,id=own)
        assert put(user,200,[g(oid,ok)],key=mk,base=1,id=own)['version']==2 and call('shares',owner)[0]['sender']['id']==mid
        call('unshare',user,id=own);assert not call('access',user) and not call('shares',owner)
        put(user,200,[g(oid,ok)],key=mk,id=own);call('unshare',owner,id=own,account=oid);assert not call('access',user)
        many=[str(uuid.uuid4()) for _ in range(200)]
        for x in many:put(user,200,[g(oid,ok)],key=mk,id=x)
        put(user,429,[g(oid,ok)],key=mk,id=own);assert put(user,200,[g(oid,ok)],key=mk,base=1,id=many[0])['version']==2
        for x in many:call('unshare',user,id=x)
        assert not call('access',owner)
        put(owner,409,[g(mid,mk)],key=mk);put(owner,409,[g(mid,ok)])
        put(owner,400,[g(mid,mk)],id='x');put(owner,400,[]);put(owner,400,[g(mid,mk,8193)])
        big=g(mid,mk,8000);assert put(owner,200,[big,g(oid,ok)])['version']==1;put(owner,409,[big])
        got=call('shares',user);assert len(got)==1 and [got[0][k] for k in ('id','label','version','key','encapped','sealed')]==[sid,'Web',1,ok,big['encapped'],big['sealed']]
        assert got[0]['sender']['id']==oid and [x['id'] for x in call('shares',owner)]==[sid]
        assert not call('access',user);acc=call('access',owner)
        assert len(acc)==1 and {x['id'] for x in acc[0]['accounts']}=={mid,oid} and big['sealed'] not in json.dumps(acc)
        put(owner,409,[g(mid,mk)],base=5);assert put(owner,200,[g(mid,mk)],base=1)['version']==2 and not call('shares',owner)
        call('unshare',user,403,id=sid,account=mid);call('unshare',owner,id=sid,account=mid)
        assert not call('shares',user) and not call('access',owner);call('unshare',owner,409,id=sid)
        put(owner,200,[g(mid,mk)]);mk=b(32);call('device',user,key=mk,replace=True);assert not call('shares',user) and not call('access',owner)
        put(owner,200,[g(mid,mk)]);call('member',owner,id=mid,role='member',active=False);assert not call('access',owner)
        put(owner,409,[g(mid,mk)]);call('member',owner,id=mid,role='member',active=True)
        put(owner,200,[g(mid,mk),g(oid,ok)]);call('unshare',owner,id=sid);assert not call('access',owner)
        last=g(mid,mk);put(owner,200,[last]);renew(held[10],401);kept=device()['refresh']
        p.terminate();p.wait();p=start();assert call('me',login(newpw))['organization']=='Harbor'
        assert call('shares',login(newpw))[0]['sealed']==last['sealed'];assert call('me',renew(kept)['token'])['id']==mid
        assert all(x.encode() not in f.read_bytes() for f in pathlib.Path(d).glob('*.sqlite*') for x in (pw,newpw,code,secret,invite,kept))
        print('PASS bootstrap, auth, roles, invitations, suspension, password, logout, device sessions, sharing, restart, storage')
    finally:p.terminate();p.wait()
