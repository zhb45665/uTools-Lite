use windows::{
    core::{Result, HSTRING},
    Globalization::Language,
    Graphics::Imaging::*,
    Media::Ocr::OcrEngine,
    Storage::StorageFile,
    Win32::System::WinRT::*,
};
fn main() -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let path = std::path::absolute(std::env::args_os().nth(1).unwrap()).unwrap();
    let stream = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?
        .get()?
        .OpenReadAsync()?
        .get()?;
    let d = BitmapDecoder::CreateAsync(&stream)?.get()?;
    for lang in ["zh-Hans-CN", "en-US"] {
        let Ok(e) =
            OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(lang))?)
        else {
            continue;
        };
        for mode in [
            BitmapInterpolationMode::Linear,
            BitmapInterpolationMode::Cubic,
            BitmapInterpolationMode::NearestNeighbor,
            BitmapInterpolationMode::Fant,
        ] {
            for scale in [15, 20, 25, 30, 35, 40, 50] {
                let t = BitmapTransform::new()?;
                t.SetScaledWidth(d.PixelWidth()? * scale / 10)?;
                t.SetScaledHeight(d.PixelHeight()? * scale / 10)?;
                t.SetInterpolationMode(mode)?;
                let b = d
                    .GetSoftwareBitmapTransformedAsync(
                        BitmapPixelFormat::Bgra8,
                        BitmapAlphaMode::Ignore,
                        &t,
                        ExifOrientationMode::RespectExifOrientation,
                        ColorManagementMode::DoNotColorManage,
                    )?
                    .get()?;
                println!(
                    "{} {} {} {}",
                    lang,
                    mode.0,
                    scale,
                    e.RecognizeAsync(&b)?.get()?.Text()?
                );
            }
        }
    }
    Ok(())
}
