"""Build a local ad-hoc signed macOS bundle. Run from workspace root."""
from pathlib import Path
import json, tempfile, subprocess, shutil, plistlib, os

def run(*cmd):subprocess.run(cmd,check=True)
run('npm','--prefix','client/ui','run','build')
run('cargo','build','--locked','--release','-p','client','-j','5')
config=json.loads(Path('client/tauri.conf.json').read_text())
name=config['productName']
with tempfile.TemporaryDirectory(dir='target') as t:
    tmp=Path(t);app=tmp/(name+'.app');contents=app/'Contents';resources=contents/'Resources';resources.mkdir(parents=True)
    mac=contents/'MacOS';mac.mkdir();shutil.copy2('target/release/client',mac/'HarborSSH')
    icons=tmp/'AppIcon.iconset';icons.mkdir()
    for size in [16,32,128,256,512]:
        for scale in (1,2):
            px=str(size*scale);suffix='' if scale==1 else '@2x'
            subprocess.run(['sips','-z',px,px,'client/icons/icon.png','--out',icons/f'icon_{size}x{size}{suffix}.png'],check=True,stdout=subprocess.DEVNULL)
    run('iconutil','-c','icns',icons,'-o',resources/'AppIcon.icns')
    info=dict(CFBundleName=name,CFBundleDisplayName=name,CFBundlePackageType='APPL',CFBundleExecutable='HarborSSH',CFBundleIconFile='AppIcon',CFBundleIdentifier=config['identifier'],CFBundleShortVersionString=config['version'],CFBundleVersion='1',NSHighResolutionCapable=True,NSLocalNetworkUsageDescription='Connect directly to SSH hosts you select on your local network.')
    (contents/'Info.plist').write_bytes(plistlib.dumps(info));run('plutil','-lint',contents/'Info.plist')
    run('codesign','--force','--sign','-',app);run('codesign','--verify','--deep','--strict',app)
    dest=Path('target/release')/app.name
    if dest.exists():dest.rename(tmp/'previous.app')
    app.rename(dest)
    run('ditto','-c','-k','--keepParent',dest,'target/Harbor-SSH-macOS-arm64.zip')
