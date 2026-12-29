# uv run --with playwright python sync-server/tests/ui.py target/debug/sync-server
import subprocess,sys,os,tempfile,secrets,pathlib,socket,time,urllib.request
from playwright.sync_api import sync_playwright
with socket.socket() as s:
    s.bind(('127.0.0.1',0));port=s.getsockname()[1]
url=f'http://127.0.0.1:{port}'
code=secrets.token_hex(32);pwd=secrets.token_hex(20);old=secrets.token_hex(20)
with tempfile.TemporaryDirectory() as d,sync_playwright() as pw:
    browser=pw.chromium.launch(channel='chrome',headless=True)
    server=subprocess.Popen([pathlib.Path(sys.argv[1]).resolve()],cwd=d,env=dict(os.environ,HARBOR_SETUP=code,HARBOR_JWT=secrets.token_hex(32),HARBOR_PORT=str(port)))
    try:
        for _ in range(80):
            try: urllib.request.urlopen(url+'/api/status');break
            except OSError: time.sleep(.05)
        def register(href,user):
            p=browser.new_page();p.set_default_timeout(5000);p.goto(href);p.wait_for_selector('#name')
            if user=='Owner':p.fill('#code',code);p.fill('#org','Harbor Test')
            else:assert '#join' not in p.url
            p.fill('#name',user);p.fill('#auth [name=email]',user.lower()+'@example.test');p.fill('#secret',old if user=='Member' else pwd);p.click('#submitAuth');p.wait_for_selector('#dashboard');return p
        a=register(url,'Owner');a.fill('#invite input','member@example.test');a.locator('#invite input').press('Enter');a.wait_for_selector('#link');link=a.input_value('#link');assert link.startswith(url+'/#join=')
        m=register(link,'Member');assert not m.is_visible('#management')
        # A new member must see that the account is ready, not a form asking for another password.
        m.get_by_text('Akun berhasil dibuat dan Anda sudah masuk.').wait_for();m.get_by_text('Akun Anda sudah aktif').wait_for()
        assert m.inner_text('#origin')==url and not m.is_visible('#password')
        m.click('#security summary');m.fill('#password [name=password]',old);m.fill('#password [name=new_password]',pwd);m.click('#password button')
        m.get_by_text('Kata sandi diubah. Silakan masuk kembali.').wait_for();m.fill('#auth [name=email]','member@example.test');m.fill('#secret',pwd);m.click('#submitAuth')
        m.wait_for_selector('#dashboard');assert not m.is_visible('#password') and m.inner_text('#notice')==''
        import base64,json,uuid
        def call(page,path,data=None):
            token=page.evaluate('token');req=urllib.request.Request(url+'/api/'+path,data=json.dumps(data).encode() if data is not None else None,headers={'Content-Type':'application/json','Authorization':'Bearer '+token})
            return json.load(urllib.request.urlopen(req))
        b=lambda n:base64.b64encode(secrets.token_bytes(n)).decode();ok,mk=b(32),b(32)
        a.get_by_text('Belum ada server yang dibagikan.').wait_for();m.get_by_text('Anda belum membagikan server.').wait_for()
        call(a,'device',dict(key=ok));call(m,'device',dict(key=mk));mid=call(m,'me')['id'];oid=call(a,'me')['id']
        # An ordinary member sees and withdraws only what it shared itself.
        call(m,'share',dict(id=str(uuid.uuid4()),base=0,label='Milik anggota',key=mk,grants=[dict(account=oid,key=ok,encapped=b(32),sealed=b(64))]))
        m.click('#refreshServers');m.get_by_text('Milik anggota').wait_for();assert m.locator('#servers .nested').count()==1 and not m.is_visible('#management')
        a.click('#refreshServers');a.get_by_text('Dibagikan oleh Member').wait_for()
        m.on('dialog',lambda dialog:dialog.accept());m.locator('#servers .nested button').click();m.get_by_text('Anda belum membagikan server.').wait_for();assert not call(a,'shares')
        a.click('#refresh');a.wait_for_selector('#members select');a.on('dialog',lambda dialog:dialog.accept());a.select_option('#members select','admin');a.get_by_text('Akun diperbarui.').wait_for();m.click('#logout');m.wait_for_selector('#auth');m.fill('#auth [name=email]','member@example.test');m.fill('#secret',pwd);m.click('#submitAuth');m.wait_for_selector('#management')
        a.get_by_text('Belum ada server yang dibagikan.').wait_for()
        call(a,'share',dict(id=str(uuid.uuid4()),base=0,label='Produksi',key=ok,grants=[dict(account=mid,key=mk,encapped=b(32),sealed=b(64))]))
        a.click('#refresh');a.get_by_text('Produksi').wait_for();assert a.locator('#servers .nested').count()==1
        a.locator('#servers .nested button').click();a.get_by_text('Belum ada server yang dibagikan.').wait_for();assert not call(m,'shares')
        print('PASS Chrome setup, invite, join, member landing, password change, member share list and revoke, promotion, re-login, access list, revoke')
    finally:browser.close();server.terminate();server.wait()
