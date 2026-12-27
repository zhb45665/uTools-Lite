use crate::store::Db;
use serde_json::json;
#[test]
fn migration() {
    let Some(root) = std::env::var_os("UTOOLS_MIGRATION_FIXTURE") else {
        return;
    };
    assert_eq!(std::env::var_os("APPDATA").unwrap(), root);
    let app = std::path::PathBuf::from(root);
    assert!(app.join("fixture-only").is_file());
    let old = app.join("uTools Lite/data/utools-lite.db");
    let before = std::fs::read(&old).unwrap();
    let db = Db::open().unwrap();
    assert_eq!(db.folder, app.join("uTools Native/data"));
    assert_eq!(
        db.state("todo", "items").unwrap()["items"][0]["title"],
        "买牛奶"
    );
    assert_eq!(db.body("42").unwrap(), "正文");
    assert_eq!(db.state("app", "settings").unwrap()["theme"], "dark");
    assert_eq!(db.read("calc-paper", "paper.txt").unwrap().unwrap(), "12+9");
    db.put("app", "settings", &json!({"theme":"light"}))
        .unwrap();
    drop(db);
    assert_eq!(
        Db::open().unwrap().state("app", "settings").unwrap()["theme"],
        "light"
    );
    assert_eq!(std::fs::read(old).unwrap(), before);
}
