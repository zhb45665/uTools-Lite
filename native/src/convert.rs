pub fn amount(input: &str) -> Option<(String, String)> {
    let normalized: String = input
        .chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            _ => c,
        })
        .filter(|c| !c.is_whitespace() && !"￥¥,元".contains(*c))
        .collect();
    let n = normalized.trim_start_matches("人民币");
    let unsigned = n.strip_prefix(['-', '+']).unwrap_or(n);
    let (int, f) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if unsigned.is_empty()
        || unsigned == "."
        || !int.bytes().chain(f.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole = int.trim_start_matches('0');
    if whole.len() > 16 {
        return None;
    }
    let d = |i: usize| f.as_bytes().get(i).map_or(0, |&b| (b - b'0') as u64);
    let cents =
        whole.parse::<u64>().unwrap_or_default() * 100 + d(0) * 10 + d(1) + u64::from(d(2) >= 5);
    if cents >= 1_000_000_000_000_000_000 {
        return None;
    }
    let neg = n.starts_with('-') && cents > 0;
    let digits = ["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"];
    let integer = (cents / 100).to_string();
    let mut out = String::new();
    let mut zero = false;
    let mut section = false;
    for (i, b) in integer.bytes().enumerate() {
        let pos = integer.len() - 1 - i;
        if b == b'0' {
            zero = !out.is_empty()
        } else {
            if zero {
                out.push('零');
                zero = false
            }
            out.push_str(digits[(b - b'0') as usize]);
            out.push_str(["", "拾", "佰", "仟"][pos % 4]);
            section = true;
        }
        if pos % 4 == 0 && section {
            out.push_str(["", "万", "亿", "万亿"][pos / 4]);
            section = false
        }
    }
    if out.is_empty() {
        out.push('零')
    }
    if neg {
        out.insert(0, '负')
    }
    out.push('元');
    let a = (cents / 10 % 10) as usize;
    let b = (cents % 10) as usize;
    if a != 0 {
        out.push_str(digits[a]);
        out.push('角')
    }
    if b == 0 {
        out.push('整')
    } else {
        if a == 0 {
            out.push('零')
        }
        out.push_str(digits[b]);
        out.push('分')
    }
    let mut plain = String::new();
    if neg {
        plain.push('-')
    }
    for (i, c) in integer.chars().enumerate() {
        if i > 0 && (integer.len() - i) % 3 == 0 {
            plain.push(',')
        }
        plain.push(c)
    }
    Some((out, format!("{plain}.{a}{b}")))
}
pub fn calc(s: &str) -> Option<String> {
    if s.len() > 2048 || !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let expr = s
        .trim()
        .trim_end_matches('=')
        .replace('×', "*")
        .replace('÷', "/");
    let value = meval::eval_str(expr).ok()?;
    value.is_finite().then(|| value.to_string())
}
pub fn time(s: &str) -> Option<String> {
    use chrono::{Local, NaiveDateTime, TimeZone};
    let dt = if let Ok(n) = s.trim().parse::<i64>() {
        if n.unsigned_abs() >= 100_000_000_000 {
            Local.timestamp_millis_opt(n).single()?
        } else {
            Local.timestamp_opt(n, 0).single()?
        }
    } else {
        let mut input = s.trim().replace('T', " ").replace('/', "-");
        if input.len() == 10 {
            input.push_str(" 00:00:00")
        }
        if input.len() == 16 {
            input.push_str(":00")
        }
        Local
            .from_local_datetime(
                &NaiveDateTime::parse_from_str(&input, "%Y-%m-%d %H:%M:%S%.f").ok()?,
            )
            .single()?
    };
    Some(format!(
        "本地时间    {}\nUTC 时间    {}\n秒时间戳    {}\n毫秒时间戳    {}",
        dt.format("%F %T%.3f"),
        dt.to_utc().format("%F %T%.3f"),
        dt.timestamp(),
        dt.timestamp_millis()
    ))
}
// Validate the grammar but keep the original token spelling, including repeated keys.
pub fn json(input: &str, mode: &str) -> Result<String, String> {
    if input.len() > 2 * 1024 * 1024 {
        return Err("输入超过 2 MiB".into());
    }
    if mode == "转义" {
        return serde_json::to_string(input).map_err(|e| e.to_string());
    }
    if mode == "反转义" {
        return serde_json::from_str::<String>(input).map_err(|e| e.to_string());
    }
    let mut de = serde_json::Deserializer::from_str(input);
    use serde::Deserialize;
    serde::de::IgnoredAny::deserialize(&mut de)
        .and_then(|_| de.end())
        .map_err(|e| format!("第 {} 行，第 {} 列 · {e}", e.line(), e.column()))?;
    let indent = match mode {
        "压缩" => 0,
        "4 空格" => 4,
        _ => 2,
    };
    let mut out = String::new();
    let (mut depth, mut quoted, mut escape, mut last) = (0usize, false, false, ' ');
    for c in input.chars() {
        if out.len() > 8 * 1024 * 1024 {
            return Err("输出超过 8 MiB".into());
        }
        if quoted {
            out.push(c);
            if escape {
                escape = false
            } else if c == '\\' {
                escape = true
            } else if c == '"' {
                quoted = false;
                last = c
            }
            continue;
        }
        if c.is_whitespace() {
            continue;
        }
        let end = matches!(c, ']' | '}');
        if end {
            depth = depth.saturating_sub(1)
        }
        if indent > 0
            && (end || matches!(last, '[' | '{' | ','))
            && !(end && matches!(last, '[' | '{'))
        {
            out.push('\n');
            out.push_str(&" ".repeat(indent * depth));
        }
        out.push(c);
        if c == ':' && indent > 0 {
            out.push(' ')
        }
        if c == '"' {
            quoted = true
        }
        if matches!(c, '[' | '{') {
            depth += 1;
            if depth > 128 {
                return Err("嵌套超过 128 层".into());
            }
        }
        last = c;
    }
    Ok(out)
}
pub fn duplicates(s: &str) -> usize {
    use std::collections::HashSet;
    let mut seen: Vec<HashSet<String>> = vec![];
    let mut count = 0;
    let mut iter = s.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        match c {
            '{' => seen.push(HashSet::new()),
            '}' => {
                seen.pop();
            }
            '"' => {
                while let Some((end, t)) = iter.next() {
                    if t == '\\' {
                        iter.next();
                        continue;
                    }
                    if t == '"' {
                        while iter.peek().is_some_and(|(_, ch)| ch.is_whitespace()) {
                            iter.next();
                        }
                        if iter.peek().is_some_and(|(_, ch)| *ch == ':') {
                            if let (Some(set), Ok(key)) =
                                (seen.last_mut(), serde_json::from_str::<String>(&s[i..=end]))
                            {
                                if !set.insert(key) {
                                    count += 1
                                }
                            }
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    count
}
#[test]
fn conversions() {
    assert_eq!(amount("￥１,０００.０５").unwrap().0, "壹仟元零伍分");
    assert_eq!(amount("-99.995").unwrap().0, "负壹佰元整");
    assert_eq!(amount("100010001").unwrap().0, "壹亿零壹万零壹元整");
    assert_eq!(calc("2+2*2").unwrap(), "6");
    assert!(time("1700000000").unwrap().contains("1700000000000"));
    let raw = r#"{"id":9007199254740993,"id":"a b","o":{}}"#;
    assert_eq!(json(&json(raw, "2 空格").unwrap(), "压缩").unwrap(), raw);
    assert!(json("[}", "压缩").is_err());
    assert_eq!(duplicates(raw), 1);
}
