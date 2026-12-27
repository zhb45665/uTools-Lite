use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    fs,
    path::PathBuf,
    ptr,
};

type Handle = *mut c_void;
type Callback = unsafe extern "C" fn(Handle, i32, *mut *mut c_char, *mut *mut c_char) -> i32;
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open_v2(name: *const c_char, db: *mut Handle, flags: i32, vfs: *const c_char)
        -> i32;
    fn sqlite3_close(db: Handle) -> i32;
    fn sqlite3_errmsg(db: Handle) -> *const c_char;
    fn sqlite3_exec(
        db: Handle,
        sql: *const c_char,
        callback: Option<Callback>,
        arg: Handle,
        error: *mut *mut c_char,
    ) -> i32;
}
pub struct Db {
    handle: Handle,
    pub folder: PathBuf,
}
impl Drop for Db {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.handle);
        }
    }
}
unsafe extern "C" fn collect(
    arg: Handle,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let rows = &mut *(arg as *mut Vec<Vec<String>>);
    let mut row = vec![];
    for i in 0..count {
        let p = *values.add(i as usize);
        row.push(if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        });
    }
    rows.push(row);
    0
}
fn quote(v: &str) -> String {
    format!("'{}'", v.replace('\'', "''"))
}
pub fn now() -> i64 {
    chrono::Local::now().timestamp_millis()
}
pub fn id() -> String {
    format!("{:032x}", rand::random::<u128>())
}
impl Db {
    pub fn open() -> Result<Self, String> {
        let app = PathBuf::from(std::env::var_os("APPDATA").ok_or("未找到 APPDATA")?);
        let sandbox = std::env::var_os("UTOOLS_NATIVE_TEST_DIR");
        let dir = sandbox
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| app.join("uTools Native").join("data"));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join("utools-lite.db");
        if !file.exists() && sandbox.is_none() {
            let sources: Vec<_> = ["uTools Lite", "utools-lite"]
                .iter()
                .map(|s| app.join(s).join("data/utools-lite.db"))
                .filter(|p| p.is_file())
                .collect();
            if let Some(old) = sources
                .iter()
                .max_by_key(|p| p.metadata().ok().and_then(|m| m.modified().ok()))
            {
                let tmp = dir.join(format!("{}.tmp", id()));
                fs::copy(old, &tmp).map_err(|e| e.to_string())?;
                // Publish the fully copied file without replacing a concurrently created database.
                use std::os::windows::ffi::OsStrExt;
                #[link(name = "kernel32")]
                extern "system" {
                    fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
                }
                let wide = |path: &std::path::Path| {
                    path.as_os_str()
                        .encode_wide()
                        .chain([0])
                        .collect::<Vec<_>>()
                };
                if unsafe { MoveFileW(wide(&tmp).as_ptr(), wide(&file).as_ptr()) } == 0 {
                    let e = std::io::Error::last_os_error();
                    let _ = fs::remove_file(tmp);
                    if e.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(e.to_string());
                    }
                }
            }
        }
        let db = Self::connect(&file.to_string_lossy(), dir)?;
        if db.scalar("PRAGMA quick_check")?.as_deref() != Some("ok") {
            return Err("数据库副本校验失败".into());
        }
        Ok(db)
    }
    fn connect(path: &str, folder: PathBuf) -> Result<Self, String> {
        let mut handle = ptr::null_mut();
        let name = CString::new(path).map_err(|e| e.to_string())?;
        let status = unsafe { sqlite3_open_v2(name.as_ptr(), &mut handle, 6, ptr::null()) };
        if handle.is_null() {
            return Err("无法打开数据库".into());
        }
        let db = Self { handle, folder };
        if status != 0 {
            return Err(db.error());
        }
        db.exec("PRAGMA busy_timeout=2500;PRAGMA trusted_schema=OFF;CREATE TABLE IF NOT EXISTS app_state(namespace TEXT NOT NULL,key TEXT NOT NULL,value_json TEXT NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(namespace,key));CREATE TABLE IF NOT EXISTS plugin_files(plugin_id TEXT NOT NULL,path TEXT NOT NULL,content TEXT NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(plugin_id,path));")?;
        Ok(db)
    }
    fn error(&self) -> String {
        unsafe {
            CStr::from_ptr(sqlite3_errmsg(self.handle))
                .to_string_lossy()
                .into_owned()
        }
    }
    fn exec(&self, query: &str) -> Result<Vec<Vec<String>>, String> {
        let sql = CString::new(query).map_err(|_| "内容包含空字符")?;
        let mut rows: Vec<Vec<String>> = vec![];
        let status = unsafe {
            sqlite3_exec(
                self.handle,
                sql.as_ptr(),
                Some(collect),
                (&mut rows as *mut Vec<Vec<String>>).cast(),
                ptr::null_mut(),
            )
        };
        if status != 0 {
            return Err(self.error());
        }
        Ok(rows)
    }
    fn scalar(&self, sql: &str) -> Result<Option<String>, String> {
        Ok(self
            .exec(sql)?
            .into_iter()
            .next()
            .and_then(|r| r.into_iter().next()))
    }
    pub fn state(&self, ns: &str, k: &str) -> Result<Value, String> {
        let sql = format!(
            "SELECT value_json FROM app_state WHERE namespace={} AND key={}",
            quote(ns),
            quote(k)
        );
        self.scalar(&sql)?.map_or(Ok(Value::Null), |v| {
            serde_json::from_str(&v).map_err(|e| e.to_string())
        })
    }
    pub fn put(&self, ns: &str, k: &str, v: &Value) -> Result<(), String> {
        self.exec(&format!(
            "INSERT OR REPLACE INTO app_state VALUES({},{},{},{})",
            quote(ns),
            quote(k),
            quote(&v.to_string()),
            now()
        ))?;
        Ok(())
    }
    pub fn read(&self, plugin: &str, key: &str) -> Result<Option<String>, String> {
        self.scalar(&format!(
            "SELECT content FROM plugin_files WHERE plugin_id={} AND path={}",
            quote(plugin),
            quote(key)
        ))
    }
    pub fn write(&self, plugin: &str, key: &str, content: &str) -> Result<(), String> {
        self.exec(&format!(
            "INSERT OR REPLACE INTO plugin_files VALUES({},{},{},{})",
            quote(plugin),
            quote(key),
            quote(content),
            now()
        ))?;
        Ok(())
    }
    pub fn transaction(&self, job: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.exec("BEGIN IMMEDIATE")?;
        let r = job().and_then(|_| self.exec("COMMIT").map(|_| ()));
        if r.is_err() {
            let _ = self.exec("ROLLBACK");
        }
        r
    }
    pub fn notes(&self) -> Result<Vec<Value>, String> {
        serde_json::from_str(
            &self
                .read("notes", "notes.json")?
                .unwrap_or_else(|| "[]".into()),
        )
        .map_err(|e| e.to_string())
    }
    pub fn body(&self, key: &str) -> Result<String, String> {
        Ok(self
            .read("notes", &format!("n-{key}.md"))?
            .or(self.read("notes", &format!("n-{key}.txt"))?)
            .unwrap_or_default())
    }
    pub fn note(&self, key: &str, title: &str, body: Option<&str>) -> Result<(), String> {
        self.transaction(||{
 let mut notes=self.notes()?;
 notes.retain(|v|v["id"]!=key);
 let previous=self.body(key)?;
 if !previous.is_empty(){self.write("notes",&format!("n-{key}.prev.md"),&previous)?;}
 if let Some(text)=body{
 notes.insert(0,json!({"id":key,"title":title,"updatedAt":now(),"preview":text.chars().take(90).collect::<String>()}));
 self.write("notes",&format!("n-{key}.md"),text)?;
 }else{
 for ext in ["md","txt"]{self.exec(&format!("DELETE FROM plugin_files WHERE plugin_id='notes' AND path={}",quote(&format!("n-{key}.{ext}"))))?;}
 }
 self.write("notes","notes.json",&json!(notes).to_string())
 })
    }
}
#[test]
fn sqlite_roundtrip() {
    let db = Db::connect(":memory:", PathBuf::new()).unwrap();
    db.note("42", "测试", Some("It's 好")).unwrap();
    db.note("42", "改", Some("新内容")).unwrap();
    assert_eq!(
        db.read("notes", "n-42.prev.md").unwrap().unwrap(),
        "It's 好"
    );
    assert_eq!(db.notes().unwrap().len(), 1);
    let res = db.transaction(|| {
        db.put("todo", "items", &json!({"items":[]}))?;
        Err("撤销".into())
    });
    assert!(res.is_err());
    assert_eq!(db.state("todo", "items").unwrap(), Value::Null);
}
