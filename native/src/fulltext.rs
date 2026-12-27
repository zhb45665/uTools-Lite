use crate::{
    desktop::{send, Event},
    query::{self, Query},
};
use eframe::egui::Context;
use std::{
    collections::HashSet,
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
};
use tantivy::{
    collector::TopDocs,
    query::{BooleanQuery, Occur, TermQuery},
    schema::*,
    tokenizer::NgramTokenizer,
    Index, IndexReader, TantivyDocument, Term,
};
type Hit = (PathBuf, String);
pub enum Request {
    Build(Vec<PathBuf>, bool),
    Find(String),
}
pub fn spawn(ctx: Context, tx: Sender<Event>) -> Sender<Request> {
    let (input, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut library = None;
        let mut last = String::new();
        loop {
            let Ok(first) = rx.recv() else { return };
            let mut build = None;
            for req in std::iter::once(first).chain(rx.try_iter()) {
                match req {
                    Request::Build(d, o) => build = Some((d, o)),
                    Request::Find(q) => last = q,
                }
            }
            if let Some((dirs, ocr)) = build {
                library = None;
                let state = if dirs.is_empty() {
                    "未选择全文目录".to_string()
                } else {
                    match Library::build(&dirs, ocr) {
                        Ok((lib, status)) => {
                            library = Some(lib);
                            status
                        }
                        Err(e) => format!("索引失败：{e}"),
                    }
                };
                send(&tx, &ctx, Event::Library(state));
            }
            let rows = library
                .as_ref()
                .map(|l| l.search(&last))
                .unwrap_or_default();
            send(&tx, &ctx, Event::Body(last.clone(), rows));
        }
    });
    input
}
pub fn safe(path: &Path) -> bool {
    matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && path.is_absolute()
        && path.components().count() > 2
        && path.components().all(|v| {
            let n = v.as_os_str().to_string_lossy().to_lowercase();
            !n.starts_with('.')
                && ![
                    "appdata",
                    "windows",
                    "program files",
                    "program files (x86)",
                    "programdata",
                    "node_modules",
                    "target",
                    "$recycle.bin",
                    "system volume information",
                    "utools native",
                    "utools-lite",
                ]
                .contains(&n.as_str())
                && ![
                    "密码",
                    "密钥",
                    "凭据",
                    "password",
                    "vault",
                    "secret",
                    "token",
                    "credential",
                    "private_key",
                    "id_rsa",
                ]
                .iter()
                .any(|x| n.contains(x))
        })
}
pub fn folder(path: &Path) -> bool {
    safe(path)
        && path.is_dir()
        && path.ancestors().filter(|a| a.parent().is_some()).all(|a| {
            a.symlink_metadata()
                .is_ok_and(|m| m.file_attributes() & 0x406 == 0)
        })
}
fn docx(path: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut file = zip.by_name("word/document.xml").ok()?;
    if file.size() > 4_000_000 {
        return None;
    }
    let mut xml = String::new();
    file.read_to_string(&mut xml).ok()?;
    let mut reader = quick_xml::Reader::from_str(&xml);
    let mut result = String::new();
    use quick_xml::events::Event::*;
    loop {
        match reader.read_event().ok()? {
            Text(t) => result.push_str(&t.decode().ok()?),
            End(e) if e.local_name().as_ref() == b"p" => result.push('\n'),
            Eof => break,
            _ => {}
        }
    }
    Some(result)
}
fn decode(bytes: &[u8]) -> Option<String> {
    if let Some((enc, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc
            .decode_without_bom_handling_and_without_replacement(&bytes[skip..])
            .map(|s| s.into_owned());
    }
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes)
        .ok()
        .map(str::to_owned)
        .or_else(|| {
            encoding_rs::GB18030
                .decode_without_bom_handling_and_without_replacement(bytes)
                .map(|s| s.into_owned())
        })
}
fn extract(
    p: &Path,
    ext: &str,
    ocr: bool,
    engine: &mut Option<windows::Media::Ocr::OcrEngine>,
) -> Option<String> {
    match ext {
        "pdf" => std::panic::catch_unwind(|| pdf_extract::extract_text(p))
            .ok()?
            .ok(),
        "docx" => docx(p),
        "txt" | "md" | "csv" | "html" | "rs" | "js" | "ts" | "py" | "java" | "cpp" | "h" | "c"
        | "go" | "css" => decode(&fs::read(p).ok()?),
        _ if ocr && query::image(ext) => {
            if engine.is_none() {
                *engine = crate::ocr::engine().ok();
            }
            crate::ocr::read(engine.as_ref()?, Some(p.to_owned()))
                .ok()
                .map(|v| v.0)
        }
        _ => None,
    }
}
struct Library {
    reader: IndexReader,
    body: Field,
    path: Field,
    names: Vec<(PathBuf, String)>,
    original: Field,
}
impl Library {
    fn build(dirs: &[PathBuf], ocr: bool) -> tantivy::Result<(Self, String)> {
        let mut schema = Schema::builder();
        let path = schema.add_text_field("path", STORED);
        let original = schema.add_text_field("original", STORED);
        let opts = TextFieldIndexing::default()
            .set_tokenizer("pairs")
            .set_index_option(IndexRecordOption::Basic);
        let body = schema.add_text_field(
            "body",
            TextOptions::default()
                .set_stored()
                .set_indexing_options(opts),
        );
        let index = Index::create_in_ram(schema.build());
        index
            .tokenizers()
            .register("pairs", NgramTokenizer::new(1, 2, false)?);
        let mut writer = index.writer_with_num_threads::<TantivyDocument>(1, 20_000_000)?;
        let mut names = vec![];
        let mut engine = None;
        let mut bytes = 0;
        let mut count = 0;
        let mut capped = false;
        let mut dirs: Vec<_> = dirs.iter().filter(|p| folder(p)).cloned().collect();
        let mut seen = HashSet::new();
        'scan: while let Some(dir) = dirs.pop() {
            if !seen.insert(dir.clone()) {
                continue;
            }
            let Ok(list) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in list.flatten() {
                let p = entry.path();
                if !safe(&p) {
                    continue;
                }
                let Ok(m) = entry.metadata() else { continue };
                if m.file_attributes() & 0x406 != 0 {
                    continue;
                }
                if bytes >= 64 * 1024 * 1024 || count >= 10000 {
                    capped = true;
                    break 'scan;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if names.len() < 50000 && name.chars().any(|c| ('一'..='鿿').contains(&c)) {
                    names.push((p.clone(), query::phonetic(&name)));
                }
                if m.is_dir() {
                    dirs.push(p);
                    continue;
                }
                if m.len() > 8 * 1024 * 1024 {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();

                let Some(mut text) = extract(&p, &ext, ocr, &mut engine) else {
                    continue;
                };
                if text.trim().is_empty() {
                    continue;
                }
                if text.len() > 524288 {
                    let mut end = 524288;
                    while !text.is_char_boundary(end) {
                        end -= 1
                    }
                    text.truncate(end);
                }
                bytes += text.len();
                count += 1;
                let mut doc = TantivyDocument::default();
                doc.add_text(path, p.to_string_lossy());
                doc.add_text(body, text.to_lowercase());
                doc.add_text(original, text);
                writer.add_document(doc)?;
            }
        }
        writer.commit()?;
        let reader = index.reader()?;
        Ok((
            Self {
                reader,
                body,
                path,
                names,
                original,
            },
            format!(
                "已索引 {count} 篇正文{}",
                if capped { "（达到上限）" } else { "" }
            ),
        ))
    }
    fn search(&self, s: &str) -> Vec<Hit> {
        let q = Query::parse(s);
        if q.raw.is_some() || q.terms.is_empty() || s.len() > 512 {
            return vec![];
        }
        let mut hits = vec![];
        if !q.body && q.terms.iter().all(|t| t.is_ascii() && t.len() >= 2) {
            for (p, py) in &self.names {
                if q.terms.iter().all(|t| py.contains(t)) && q.accepts(p) && p.exists() {
                    hits.push((p.clone(), String::new()));
                    if hits.len() >= 60 {
                        break;
                    }
                }
            }
        }
        let mut grams = HashSet::new();
        for word in &q.terms {
            let chars: Vec<_> = word.chars().collect();
            for part in chars.windows(chars.len().min(2)) {
                grams.insert(part.iter().collect::<String>());
            }
        }
        let query = BooleanQuery::new(
            grams
                .into_iter()
                .take(64)
                .map(|g| {
                    (
                        Occur::Must,
                        Box::new(TermQuery::new(
                            Term::from_field_text(self.body, &g),
                            IndexRecordOption::Basic,
                        )) as Box<dyn tantivy::query::Query>,
                    )
                })
                .collect(),
        );
        let reader = self.reader.searcher();
        let Ok(docs) = reader.search(&query, &TopDocs::with_limit(400)) else {
            return hits;
        };
        for (_, addr) in docs {
            let Ok(doc) = reader.doc::<TantivyDocument>(addr) else {
                continue;
            };
            let get = |f| doc.get_first(f).and_then(|v| v.as_str()).unwrap_or("");
            let path = PathBuf::from(get(self.path));
            let text = get(self.body);
            if !q.terms.iter().all(|t| text.contains(t)) || !q.accepts(&path) || !path.is_file() {
                continue;
            }
            let pos = text.find(&q.terms[0]).unwrap_or_default();
            let start = text[..pos]
                .char_indices()
                .rev()
                .nth(18)
                .map_or(0, |(i, _)| i);
            let original = get(self.original);
            let excerpt = original
                .get(start..)
                .unwrap_or(&text[start..])
                .chars()
                .take(170)
                .collect::<String>()
                .replace(['\n', '\r', '\t'], " ");
            hits.push((path, excerpt));
            if hits.len() >= 200 {
                break;
            }
        }
        hits
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore]
    fn live_documents() {
        let path = PathBuf::from(std::env::var_os("UTOOLS_INITIAL_DOCUMENTS").unwrap());
        assert!(folder(&path));
        let t = std::time::Instant::now();
        let (lib, status) = Library::build(&[path], false).unwrap();
        println!("{} / {:?}", status, t.elapsed());
        for s in [
            "内容:合同",
            "内容:项目",
            "内容:测试",
            "内容:the",
            "内容:2025",
            "内容:的",
        ] {
            let t = std::time::Instant::now();
            let hits = lib.search(s);
            println!("count={} {:?}", hits.len(), t.elapsed());
        }
    }
    #[test]
    fn text_encodings() {
        assert_eq!(decode(&[0xd6, 0xd0, 0xce, 0xc4]).as_deref(), Some("中文"));
        assert_eq!(decode(&[255, 254, 0x2d, 0x4e]).as_deref(), Some("中"));
    }
    #[test]
    fn fixture() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("search-{}", std::process::id()));
        assert!(!safe(&dir));
        let dir = std::env::current_dir()
            .unwrap()
            .join(format!("search-fixture-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let p = dir.join("合同清单.md");
        fs::write(&p, "项目验收后，付款方式为转账。 Rust Desktop").unwrap();
        let secret = dir.join("密码.txt");
        fs::write(&secret, "不能命中").unwrap();
        let (lib, _) = Library::build(std::slice::from_ref(&dir), false).unwrap();
        assert_eq!(lib.search("内容:付款方式")[0].0, p);
        assert!(lib.search("内容:付款方式 ext:pdf").is_empty());
        assert_eq!(lib.search("htqd")[0].0, p);
        assert_eq!(lib.search("rust desktop").len(), 1);
        assert!(lib.search("不能命中").is_empty());
        assert_eq!(lib.search("内容:desktop")[0].1.contains("Desktop"), true);
        fs::remove_file(p).unwrap();
        fs::remove_file(secret).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
