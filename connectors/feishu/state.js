import {DatabaseSync} from 'node:sqlite';
export function openState(path) {
  const db=new DatabaseSync(path);
  db.exec(`PRAGMA journal_mode=WAL;
    CREATE TABLE IF NOT EXISTS cache(k TEXT PRIMARY KEY,v TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS inbox(id TEXT PRIMARY KEY,body TEXT,status TEXT NOT NULL);
    UPDATE inbox SET status='uncertain' WHERE status='processing';`);
  return {
    get(k){const row=db.prepare('SELECT v FROM cache WHERE k=?').get(k);return row&&JSON.parse(row.v)},
    set(k,v){db.prepare('INSERT OR REPLACE INTO cache VALUES(?,?)').run(k,JSON.stringify(v))},
    enqueue(id,body){db.prepare("INSERT OR IGNORE INTO inbox VALUES(?,?,'queued')").run(id,JSON.stringify(body))},
    next(){return db.prepare("SELECT id,body FROM inbox WHERE status='queued' ORDER BY rowid LIMIT 1").get()},
    mark(id,status){db.prepare('UPDATE inbox SET status=?,body=CASE WHEN ? THEN NULL ELSE body END WHERE id=?').run(status,Number(status==='done'),id)}
  };
}
