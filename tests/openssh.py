"""python3 tests/openssh.py

Starts a throwaway OpenSSH sshd on loopback as the current user and opens a real shell through the client.
"""
import getpass, os, pathlib, shutil, socket, subprocess, tempfile, time

sshd=shutil.which('sshd') or '/usr/sbin/sshd'
if os.name=='nt' or not os.path.exists(sshd): raise SystemExit('needs OpenSSH sshd; run on macOS or Linux')
with tempfile.TemporaryDirectory() as d:
    d=pathlib.Path(d)
    for name in ('host','user'): subprocess.run(['ssh-keygen','-q','-t','ed25519','-N','','-f',d/name],check=True)
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        port=s.getsockname()[1]
    (d/'config').write_text(f'Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host\nAuthorizedKeysFile {d}/user.pub\nPidFile {d}/pid\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\n')
    pin=subprocess.run(['ssh-keygen','-lf',d/'host.pub'],check=True,capture_output=True,text=True).stdout.split()[1]
    server=subprocess.Popen([sshd,'-D','-e','-f',d/'config'],stderr=(d/'log').open('wb'))
    try:
        for _ in range(50):
            try: socket.create_connection(('127.0.0.1',port),1).close(); break
            except OSError: time.sleep(.1)
        else: raise SystemExit('sshd did not start:\n'+(d/'log').read_text())
        env=dict(os.environ,TEST_PORT=str(port),TEST_KEY=str(d/'user'),TEST_PIN=pin,TEST_USER=getpass.getuser())
        p=subprocess.run(['cargo','test','--locked','-p','client','loopback::openssh','--','--ignored','--exact','--nocapture'],env=env,stdout=subprocess.PIPE,text=True)
        print(p.stdout)
        if p.returncode or '1 passed' not in p.stdout: raise SystemExit('OpenSSH integration did not pass:\n'+(d/'log').read_text())
    finally:
        server.terminate()
        server.wait()
