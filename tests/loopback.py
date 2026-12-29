"""uv run --with bcrypt --with asyncssh==2.25.0 python tests/loopback.py"""
import asyncio, os, tempfile, pathlib, asyncssh

class Server(asyncssh.SSHServer):
    def password_auth_supported(self): return True
    def public_key_auth_supported(self): return True
    def validate_password(self,user,password): return (user,password)==('demo','fixture')
    def validate_public_key(self,user,key): return user=='demo' and key==identity.convert_to_public()

class Shell(asyncssh.SSHServerSession):
    def connection_made(self,chan): self.chan=chan
    def pty_requested(self,term,size,modes): return term=='xterm-256color' and size[:2]==(80,24)
    def shell_requested(self): return True
    def terminal_size_changed(self,w,h,*args): self.chan.write(f'{w}x{h}\n')
    def data_received(self,data,datatype):
        if data.strip()=='probe':
            self.chan.write('pong ✓\n')
            self.chan.exit(0)

class Fixture(Server):
    def session_requested(self): return Shell()

async def main():
    host=asyncssh.generate_private_key('ssh-ed25519')
    async with asyncssh.listen('127.0.0.1',0,server_factory=Fixture,server_host_keys=[host],line_editor=False) as listener:
        with tempfile.TemporaryDirectory() as d:
            key=pathlib.Path(d)/'testkey'
            identity.write_private_key(key,passphrase='unlock')
            env=dict(os.environ,TEST_PORT=str(listener.get_port()),TEST_KEY=str(key),TEST_PIN=host.get_fingerprint())
            p=await asyncio.create_subprocess_exec('cargo','test','-p','client','loopback::loopback','--','--ignored','--exact','--nocapture',env=env,stdout=asyncio.subprocess.PIPE)
            output=(await p.stdout.read()).decode()
            print(output)
            if '1 passed' not in output: raise SystemExit('SSH integration did not pass')
            status=await p.wait()
            if status: raise SystemExit(status)

identity=asyncssh.generate_private_key('ssh-ed25519')
asyncio.run(main())
