const fs=require('node:fs'),path=require('node:path')
const dir=process.env.UTOOLS_MIGRATION_FIXTURE
if (!dir || !path.basename(dir).startsWith("migration-")) throw new Error('missing fixture directory')
const dest=path.join(dir,'uTools Lite','data')
fs.mkdirSync(dest,{recursive:true})
fs.writeFileSync(path.join(dir,'fixture-only'),'test')
require('sql.js')().then(SQL=>{
 const db=new SQL.Database()
 db.run('CREATE TABLE app_state(namespace TEXT,key TEXT,value_json TEXT,updated_at INTEGER, PRIMARY KEY(namespace,key)); CREATE TABLE plugin_files(plugin_id TEXT,path TEXT,content TEXT,updated_at INTEGER,PRIMARY KEY(plugin_id,path))')
 db.run('INSERT INTO app_state VALUES(?,?,?,?)',['todo','items',JSON.stringify({version:1,items:[{title:'买牛奶'}]}),Date.now()])
 db.run('INSERT INTO app_state VALUES(?,?,?,?)',['app','settings','{"theme":"dark"}',Date.now()])
 for(const [plugin,file,data] of [['notes','n-42.md','正文'],['calc-paper','paper.txt','12+9']]){
 db.run('INSERT INTO plugin_files VALUES(?,?,?,?)',[plugin,file,data,Date.now()])
 }
 fs.writeFileSync(path.join(dest,'utools-lite.db'),db.export())
 db.close()
})
