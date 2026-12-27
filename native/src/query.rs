use std::path::Path;
#[derive(Default, Debug)]
pub struct Query {
    pub terms: Vec<String>,
    pub ext: String,
    pub body: bool,
    pub images: bool,
    pub week: bool,
    pub raw: Option<String>,
}
impl Query {
    pub fn parse(input: &str) -> Self {
        let mut q = Self::default();
        let mut s = input.trim();
        for prefix in ["内容:", "内容：", "content:", "图片:", "图片："] {
            if let Some(t) = s.strip_prefix(prefix) {
                q.body = true;
                q.images = prefix.starts_with("图片");
                s = t.trim();
                break;
            }
        }
        if let Some(t) = s.strip_prefix("everything:").filter(|_| !q.body) {
            q.raw = Some(t.to_string());
            return q;
        }
        if !q.body
            && (s.contains('"')
                || s.contains('|')
                || s.contains('*')
                || s.split_whitespace().any(|w| {
                    w.contains(':') && !w.starts_with("ext:") && !w.starts_with("content:")
                }))
        {
            q.raw = Some(s.to_owned());
            return q;
        }
        for w in s.split_whitespace() {
            let t = w.to_lowercase();
            if t == "本周修改" {
                q.week = true;
            } else if let Some(e) = t
                .strip_prefix("ext:")
                .or_else(|| t.strip_prefix('.'))
                .filter(|e| {
                    !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric() || c == ';')
                })
            {
                q.ext = e.into();
            } else if let Some(word) = t.strip_prefix("content:") {
                q.body = true;
                if !word.is_empty() {
                    q.terms.push(word.into());
                }
            } else {
                q.terms.push(t);
            }
        }
        if q.terms.len() > 1 && q.ext.is_empty() {
            let e = q.terms.last().unwrap().as_str();
            if matches!(
                e,
                "pdf"
                    | "txt"
                    | "docx"
                    | "doc"
                    | "xlsx"
                    | "xls"
                    | "ppt"
                    | "pptx"
                    | "png"
                    | "jpg"
                    | "md"
                    | "csv"
                    | "zip"
                    | "java"
                    | "rs"
                    | "py"
                    | "json"
            ) {
                q.ext = q.terms.pop().unwrap();
            }
        }
        q
    }
    pub fn everything(&self) -> String {
        if let Some(s) = &self.raw {
            return s.clone();
        }
        let mut parts = self.terms.clone();
        if !self.ext.is_empty() {
            parts.push(format!("ext:{}", self.ext));
        }
        if self.week {
            parts.push("dm:thisweek".into());
        }
        parts.join(" ")
    }
    pub fn accepts(&self, p: &Path) -> bool {
        let e = p.extension().and_then(|v| v.to_str()).unwrap_or("");
        if self.images && !image(e) {
            return false;
        }
        if !self.ext.is_empty() && !self.ext.split(';').any(|x| x.eq_ignore_ascii_case(e)) {
            return false;
        }
        if self.week {
            use chrono::{DateTime, Datelike, Local};
            let Ok(m) = p.metadata().and_then(|m| m.modified()) else {
                return false;
            };
            if DateTime::<Local>::from(m).iso_week() != Local::now().iso_week() {
                return false;
            }
        }
        true
    }
}
pub fn image(e: &str) -> bool {
    matches!(
        e.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "bmp" | "tiff"
    )
}
pub fn phonetic(name: &str) -> String {
    use pinyin::ToPinyin;
    let mut full = String::new();
    let mut short = String::new();
    for c in name.chars() {
        if let Some(p) = c.to_pinyin() {
            full.push_str(p.plain());
            short.push_str(&p.plain()[..1]);
        } else if c.is_ascii_alphanumeric() {
            full.push(c.to_ascii_lowercase());
            short.push(c.to_ascii_lowercase());
        }
    }
    format!("{full} {short}")
}
#[test]
fn syntax() {
    assert_eq!(Query::parse("合同 pdf").everything(), "合同 ext:pdf");
    assert_eq!(
        Query::parse("合同 2026 .pdf").everything(),
        "合同 2026 ext:pdf"
    );
    assert_eq!(
        Query::parse("ext:rs content:粘贴并翻译").terms,
        ["粘贴并翻译"]
    );
    assert!(Query::parse("内容：付款方式").body);
    assert!(Query::parse("图片:发票").images);
    assert_eq!(phonetic("合同2026"), "hetong2026 ht2026");
}
