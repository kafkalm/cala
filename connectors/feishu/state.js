import {DatabaseSync} from 'node:sqlite';
export function openState(path) {
  const db=new DatabaseSync(path);
  db.exec(`PRAGMA journal_mode=WAL;
    CREATE TABLE IF NOT EXISTS cache(k TEXT PRIMARY KEY,v TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS inbox(id TEXT PRIMARY KEY,body TEXT,status TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS commands(id TEXT PRIMARY KEY,message TEXT UNIQUE NOT NULL,chat TEXT NOT NULL,thread TEXT NOT NULL,
      phase TEXT NOT NULL,body TEXT NOT NULL,history TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS active_commands ON commands(phase);
    UPDATE commands SET phase='uncertain' WHERE phase IN ('sending','previewing');
    UPDATE inbox SET status='uncertain' WHERE status='processing';`);
  return {
    create(command){
      const {id,message,chat,thread}=command;
      return db.prepare("INSERT OR IGNORE INTO commands VALUES(?,?,?,?,'received',?,json_array(json_object('phase','received','at',?)))")
        .run(id,message,chat,thread,JSON.stringify(command),Date.now()).changes===1;
    },
    command(id){
      const row=db.prepare('SELECT body,phase,history FROM commands WHERE id=?').get(id);
      return row&&{...JSON.parse(row.body),phase:row.phase,history:JSON.parse(row.history)};
    },
    active(){
      return db.prepare("SELECT id FROM commands WHERE phase IN ('received','running') ORDER BY rowid").all().map(r=>this.command(r.id));
    },
    addFiles(id,files){
      db.prepare("UPDATE commands SET body=json_patch(body,?) WHERE id=? AND phase='running'").run(JSON.stringify({files}),id);
    },
    advance(id,phase,fields={}){
      if(phase!=='running')fields={...fields,files:null};
      db.prepare("UPDATE commands SET phase=?,body=json_patch(body,?),history=json_insert(history,'$[#]',json_object('phase',?,'at',?)) WHERE id=?")
        .run(phase,JSON.stringify(fields),phase,Date.now(),id);
    },
    get(k){const row=db.prepare('SELECT v FROM cache WHERE k=?').get(k);return row&&JSON.parse(row.v)},
    set(k,v){db.prepare('INSERT OR REPLACE INTO cache VALUES(?,?)').run(k,JSON.stringify(v))},
    enqueue(id,body){db.prepare("INSERT OR IGNORE INTO inbox VALUES(?,?,'queued')").run(id,JSON.stringify(body))},
    next(){return db.prepare("SELECT id,body FROM inbox WHERE status='queued' ORDER BY rowid LIMIT 1").get()},
    mark(id,status){db.prepare('UPDATE inbox SET status=?,body=CASE WHEN ? THEN NULL ELSE body END WHERE id=?').run(status,Number(status==='done'),id)}
  };
}
