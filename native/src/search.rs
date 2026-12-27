use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Tool(usize),
    Copy(String),
    Clip,
    Capture,
    Open(PathBuf),
}
#[derive(Clone, Debug)]
pub struct Item(pub String, pub Action);

fn scan(dir: &Path, out: &mut Vec<Item>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        if kind.is_dir() {
            if let Ok(meta) = e.metadata() {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 == 0 {
                    scan(&path, out)
                }
            }
        } else if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lnk") || s.eq_ignore_ascii_case("exe"))
        {
            if let Some(name) = path.file_stem() {
                out.push(Item(
                    name.to_string_lossy().into_owned(),
                    Action::Open(path.clone()),
                ))
            }
        }
    }
}
pub fn index() -> Vec<Item> {
    let mut items = vec![];
    for root in ["APPDATA", "ProgramData"] {
        if let Some(path) = env::var_os(root) {
            scan(
                &PathBuf::from(path).join(r"Microsoft\Windows\Start Menu\Programs"),
                &mut items,
            )
        }
    }
    items.sort_by_key(|i| i.0.to_lowercase());
    items
}
pub fn find(items: &[Item], query: &str) -> Vec<Item> {
    let q = query.trim().to_lowercase();
    let mut results = vec![];
    let parsed = crate::query::Query::parse(query);
    if parsed.body || !parsed.ext.is_empty() || parsed.week || parsed.raw.is_some() {
        return results;
    }
    let normalized = q
        .split_whitespace()
        .next()
        .unwrap_or("")
        .replace(['\'', '’'], "");
    let first = normalized.as_str();
    if let Some(value) = crate::convert::calc(&q) {
        results.push(Item(
            format!("=  {value}    ·    回车复制"),
            Action::Copy(value),
        ));
    }
    for (i, (name, keywords, _)) in TOOLS.iter().enumerate() {
        if name.to_lowercase().contains(first)
            || keywords
                .split_whitespace()
                .any(|word| word.starts_with(first))
        {
            results.push(Item(name.to_string(), Action::Tool(i)))
        }
    }
    for (title, action, keywords) in [
        ("截图识别", Action::Capture, "ocr 截图 文字识别"),
        ("识别剪贴板图片", Action::Clip, "ocr 粘贴 剪贴板 文字识别"),
    ] {
        if title.contains(&q) || keywords.contains(&q) {
            results.push(Item(title.into(), action))
        }
    }
    let mut hits: Vec<_> = items
        .iter()
        .filter_map(|i| i.0.to_lowercase().find(&q).or_else(||{
            if !q.is_ascii() || !matches!(i.1,Action::Open(ref path) if path.extension().is_some_and(|e|e.eq_ignore_ascii_case("lnk"))){return None}
            use pinyin::ToPinyin;
            let py:Vec<_>=i.0.as_str().to_pinyin().flatten().map(|p|p.plain()).collect();
            let short:String=py.iter().filter_map(|p|p.chars().next()).collect();
            (short.contains(&q)||py.concat().contains(&q)).then_some(100)
        }).map(|pos| (pos, i)))
        .collect();
    hits.sort_by_key(|h| h.0);
    results.extend(hits.into_iter().take(30).map(|(_, item)| item.clone()));
    results
}
#[test]
fn ranks_and_filters() {
    let apps = [
        Item("MyEditor".into(), Action::Open("a".into())),
        Item("Edit".into(), Action::Open("b".into())),
    ];
    assert_eq!(find(&apps, " EDIT ")[0].0, "Edit");
    assert_eq!(find(&apps, "ocr").len(), 3);
    assert_eq!(find(&apps, "j'son")[0].1, Action::Tool(2));
    assert_eq!(find(&apps, "粘贴")[0].1, Action::Clip);
    assert!(find(&apps, "unknown").is_empty());
}
pub const TOOLS: [(&str, &str, &str); 11] = [
    ("金额大写", "金额 大写 amount 人民币", "人民币票据格式转换"),
    (
        "计算稿纸",
        "paper 稿纸 计算 calc",
        "每行输入算式，自动计算结果",
    ),
    ("JSON 处理", "json 格式化", "格式化、压缩、校验和转义"),
    ("随手笔记", "notes note 笔记", "本地 Markdown 笔记"),
    (
        "OCR 文字识别",
        "ocr 文字识别 图片识别",
        "中文、英文与数字离线识别",
    ),
    (
        "密码本",
        "密码 服务器 password",
        "加密保存本地账号与服务器凭据",
    ),
    (
        "时间戳转换",
        "time timestamp 时间",
        "本地时间与 Unix 时间戳互转",
    ),
    ("待办事项", "todo 待办 清单", "计划、记录与完成"),
    ("软件管理", "winget 软件 软件更新", "本机 WinGet 软件包管理"),
    (
        "中英翻译",
        "翻译 中译英 英译中 translate fy translation",
        "自动识别中文和英文，在线互译",
    ),
    ("系统设置", "settings 设置", "外观、快捷键与本地数据"),
];
