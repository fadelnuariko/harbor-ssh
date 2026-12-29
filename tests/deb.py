"""Build a .deb on Debian/Ubuntu. Run from workspace root."""
from pathlib import Path
import json, tempfile, subprocess

def run(*cmd):subprocess.run(cmd,check=True)
run('npm','--prefix','client/ui','run','build')
run('cargo','build','--locked','--release','-p','client')
config=json.loads(Path('client/tauri.conf.json').read_text())
name=config['productName'];version=config['version']
arch=subprocess.run(['dpkg','--print-architecture'],check=True,capture_output=True,text=True).stdout.strip()
control=f'''Package: harbor-ssh
Version: {version}
Architecture: {arch}
Maintainer: Fadel Nuariko <fadelnuariko@gmail.com>
Section: net
Priority: optional
Depends: libwebkit2gtk-4.1-0, libgtk-3-0
Description: {name} desktop client
 Lightweight SSH client with an encrypted personal vault.
'''
desktop=f'''[Desktop Entry]
Type=Application
Name={name}
Comment=SSH client with an encrypted personal vault
Exec=harbor-ssh
Icon=harbor-ssh
Terminal=false
Categories=Network;RemoteAccess;
'''
with tempfile.TemporaryDirectory(dir='target') as t:
    root=Path(t)/'harbor-ssh'
    run('install','-Dm755','target/release/client',root/'usr/bin/harbor-ssh')
    run('install','-Dm644','client/icons/icon.png',root/'usr/share/icons/hicolor/128x128/apps/harbor-ssh.png')
    for path,text in (('DEBIAN/control',control),('usr/share/applications/harbor-ssh.desktop',desktop)):
        file=root/path;file.parent.mkdir(mode=0o755,parents=True,exist_ok=True);file.write_text(text);file.chmod(0o644)
    run('dpkg-deb','--build','--root-owner-group',root,f'target/harbor-ssh_{version}_{arch}.deb')
