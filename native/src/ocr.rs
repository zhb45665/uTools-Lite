use std::path::PathBuf;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::{
    core::{Result, HSTRING},
    ApplicationModel::DataTransfer::Clipboard,
    Globalization::Language,
    Media::Ocr::OcrEngine,
    Storage::StorageFile,
    Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
};
pub fn engine() -> Result<OcrEngine> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let zh = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN"))?;
    OcrEngine::TryCreateFromLanguage(&zh)
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
}
pub fn read(
    engine: &OcrEngine,
    file: Option<PathBuf>,
) -> Result<(String, Option<eframe::egui::ColorImage>)> {
    let stream = match file {
        Some(path) => StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?
            .get()?
            .OpenReadAsync()?
            .get()?,
        None => Clipboard::GetContent()?
            .GetBitmapAsync()?
            .get()?
            .OpenReadAsync()?
            .get()?,
    };
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    let max = OcrEngine::MaxImageDimension()?;
    if w > max || h > max {
        return Ok((
            format!("图片超过系统 OCR 上限（单边 {max} 像素），请截取较小区域。"),
            None,
        ));
    }
    use windows::Graphics::Imaging::*;
    let bitmap = if h < 180 && w <= max / 3 {
        let transform = BitmapTransform::new()?;
        transform.SetScaledWidth(w * 3)?;
        transform.SetScaledHeight(h * 3)?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Linear)?;
        decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Ignore,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?
    } else {
        decoder.GetSoftwareBitmapAsync()?.get()?
    };
    let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
    let mut result = Vec::new();
    for line in lines {
        result.push(clean(&line.Text()?.to_string()))
    }
    if result.len() == 1 && h < 180 && w <= max / 3 && result[0].contains(" ， ") {
        if let Ok(reference) = numeric_reference(&decoder, w, h) {
            result[0] = confirm_decimal(&result[0], &reference);
        }
    }
    let preview = (|| -> Result<_> {
        let pixels = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Straight,
                &BitmapTransform::new()?,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?
            .DetachPixelData()?;
        Ok(eframe::egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            &pixels,
        ))
    })()
    .ok();
    Ok((result.join("\n"), preview))
}
// Only correct ambiguous punctuation when both engines agree on all digits.
fn confirm_decimal(line: &str, reference: &str) -> String {
    let words: Vec<_> = line.split(' ').collect();
    let mut out = line.to_owned();
    for trio in words.windows(3) {
        if trio[1] != "，"
            || trio[0].is_empty()
            || trio[2].len() != 2
            || !trio[0]
                .bytes()
                .chain(trio[2].bytes())
                .all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let decimal = format!("{}.{}", trio[0], trio[2]);
        if reference.split_whitespace().any(|s| s == decimal)
            && line.matches(&trio.join(" ")).count() == 1
        {
            out = out.replacen(&trio.join(" "), &decimal, 1);
        }
    }
    out
}
fn numeric_reference(decoder: &BitmapDecoder, w: u32, h: u32) -> Result<String> {
    use windows::Graphics::Imaging::*;
    let en = OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from("en-US"))?)?;
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(w * 2)?;
    t.SetScaledHeight(h * 2)?;
    let b = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &t,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .get()?;
    Ok(en.RecognizeAsync(&b)?.get()?.Text()?.to_string())
}
#[test]
fn decimal_requires_matching_digits() {
    assert_eq!(
        confirm_decimal("金额 75 ， 09 元", "75.09"),
        "金额 75.09 元"
    );
    assert_eq!(confirm_decimal("75 ， 09", "175.09"), "75 ， 09");
    assert_eq!(confirm_decimal("1 ， 234", "1.234"), "1 ， 234");
}
fn clean(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    let han = |c: char| ('\u{3400}'..='\u{9fff}').contains(&c);
    while let Some(c) = chars.next() {
        if c == ' '
            && out.chars().next_back().is_some_and(han)
            && chars.peek().is_some_and(|c| han(*c))
        {
            continue;
        }
        out.push(c);
    }
    out
}
#[test]
fn spaces() {
    assert_eq!(clean("订 单 编 号 AB 1024"), "订单编号 AB 1024");
}
