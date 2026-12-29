import sqlite3, pathlib
root=pathlib.Path(__file__).resolve().parents[1]
for name in ('client/team-cache.sql','sync-server/schema.sql'):
    db=sqlite3.connect(':memory:')
    file=root/name
    if file.exists(): db.executescript(file.read_text())
    tables={r[0] for r in db.execute("select name from sqlite_schema where type='table'")}
    assert 'team_items' in tables, name
    assert not {'secret','password','private_key','username','host','passphrase'} & {c[1] for t in tables for c in db.execute(f'pragma table_info({t})')}
    assert not list(db.execute('pragma foreign_key_check'))
    print(name,sorted(tables))
