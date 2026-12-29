"""Local macOS WebView test: uv run --with asyncssh==2.25.0 python tests/native.py"""
import asyncio, asyncssh, pathlib, tempfile, shutil, subprocess, os, json, secrets, socket, time, urllib.request
P=pathlib.Path
root=P(__file__).resolve().parents[1]
class Fixture(asyncssh.SSHServer):
    def password_auth_supported(self): return True
    def validate_password(self,user,password):return user=='demo' and password=='fixture'
    def session_requested(self):return Shell()
class Shell(asyncssh.SSHServerSession):
    def connection_made(self,chan): self.chan=chan
    def pty_requested(self,term,size,modes): return term=='xterm-256color'
    def shell_requested(self): return True
    def session_started(self): self.chan.write('READY\r\n')
    def terminal_size_changed(self,w,h,*args): self.chan.write(f'SIZE:{w}x{h}\r\n')
    def data_received(self,data,datatype):
        if data.strip()=='probe':self.chan.write('ANSWER ✓\r\n')
        if data.strip()=='exit':self.chan.exit(0)

def prepare(tmp):
    for f in ('Cargo.lock','Cargo.toml'):shutil.copy(root/f,tmp)
    for f in ('client','sync-server'):
        shutil.copytree(root/f,tmp/f,ignore=shutil.ignore_patterns('gen','dist','node_modules'))
    ui=tmp/'client/ui'
    (ui/'node_modules').symlink_to(root/'client/ui/node_modules',target_is_directory=True)
    src=tmp/'client/src/main.rs'
    text=src.read_text().replace('ipc::Channel, Manager, State','ipc::Channel, State');start=text.index('let dir = app');end=text.index('let store =',start)
    text=text[:start]+'let dir = std::env::current_dir().unwrap(); let _ = app;\n'+text[end:]
    text=text.replace('fn main() {','#[tauri::command] fn fixture()->Vec<String>{["PORT","PIN","STAGE","URL","EMAIL","PASSWORD"].iter().map(|k|std::env::var(k).unwrap()).collect()} #[tauri::command] fn outcome(result:String){println!("RESULT:{result}");std::process::exit(if result=="PASS" {0} else {1})}\nfn main() {').replace('generate_handler![','generate_handler![fixture,outcome,')
    text=text.replace('.manage(App::default())',r''' .setup(|a| { use tauri::Manager; let view=a.get_webview_window("main").unwrap();std::thread::spawn(move||{std::thread::sleep(std::time::Duration::from_secs(3)); let _=view.eval("window.__TAURI_INTERNALS__.invoke('trace',{line:location.href+' '+document.title+' '+document.querySelector('dialog')?.open+' '+document.querySelector('#status')?.textContent})");}); Ok(()) }).manage(App::default())''').replace('fn main() {','#[tauri::command] fn trace(line:String){eprintln!("TRACE {line}");if line=="two-tab sample" {let _=std::process::Command::new("ps").args(["-p",&std::process::id().to_string(),"-o","rss,pcpu,comm"]).status();}} fn main() {').replace('generate_handler![fixture,','generate_handler![trace,fixture,')
    src.write_text(text)
    conf=tmp/'client/tauri.conf.json';cfg=json.loads(conf.read_text());cfg['identifier']='internal.harbor.test';conf.write_text(json.dumps(cfg))
    with (ui/'src/main.ts').open('a') as f:f.write('\n'+(root/'tests/native.ts').read_text())
    subprocess.run(['npm','run','build'],cwd=ui,check=True)
    subprocess.run(['cargo','build','--locked','--target-dir',str(root/'target/native-test')],cwd=tmp,check=True)

def portal(tmp):
    """Temporary account server with an owner and one member, for the sharing stages."""
    subprocess.run(['cargo','build','--locked','-p','sync-server'],cwd=root,check=True)
    with socket.socket() as s:
        s.bind(('127.0.0.1',0));port=s.getsockname()[1]
    url=f'http://127.0.0.1:{port}';code=secrets.token_hex(32);data=tmp/'accounts';data.mkdir()
    p=subprocess.Popen([root/'target/debug/sync-server'],cwd=data,env=dict(os.environ,HARBOR_JWT=secrets.token_hex(32),HARBOR_SETUP=code,HARBOR_PORT=str(port)))
    def call(path,token='',**body):
        req=urllib.request.Request(url+'/api/'+path,data=json.dumps(body).encode(),headers={'Content-Type':'application/json','Authorization':'Bearer '+token})
        return json.load(urllib.request.urlopen(req,timeout=10))
    try:
        for _ in range(80):
            try:urllib.request.urlopen(url+'/api/status',timeout=5);break
            except OSError:time.sleep(.05)
        users={who:(who+'@example.test',secrets.token_hex(16)) for who in ('owner','member')}
        token=call('setup',code=code,organization='Harbor',name='Owner',email=users['owner'][0],password=users['owner'][1])['token']
        call('join',code=call('invite',token,email=users['member'][0])['code'],name='Member',email=users['member'][0],password=users['member'][1])
    except BaseException:
        p.terminate();p.wait();raise
    return p,url,users

async def main():
    with tempfile.TemporaryDirectory() as d:
        tmp=P(d);prepare(tmp)
        key=asyncssh.generate_private_key('ssh-ed25519')
        accounts,url,users=portal(tmp);(tmp/'member').mkdir()
        try:
            async with asyncssh.listen('127.0.0.1',0,server_factory=Fixture,server_host_keys=[key],line_editor=False) as server:
                # Only the ephemeral copy exposes this data through a test command.
                # Stages with a dash sign in; each account uses its own vault directory.
                for stage in ['first','reopen','member-join','owner-share','member-connect','owner-withdraw','member-empty','member-offer','owner-receive']:
                    who=stage.split('-')[0] if '-' in stage else 'owner'
                    env=dict(os.environ,PORT=str(server.get_port()),PIN=key.get_fingerprint(),STAGE=stage,URL=url,EMAIL=users[who][0],PASSWORD=users[who][1])
                    p=await asyncio.create_subprocess_exec(str(root/'target/native-test/debug/client'),cwd=tmp if who=='owner' else tmp/'member',env=env,stdout=(tmp/"result").open("wb"))
                    try: await asyncio.wait_for(p.wait(),20)
                    except asyncio.TimeoutError:
                        p.kill();await p.wait();raise
                    out=(tmp/'result').read_bytes();print(stage,out);assert p.returncode==0 and b'RESULT:PASS' in out
        finally:accounts.terminate();accounts.wait()
asyncio.run(main())
