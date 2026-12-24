//! The Windows side: the WinRT calls (OCR, picture decoding, the capture frame) are safe in the
//! `windows` crate; the Win32 calls that are not live in `win32`.

// The only unsafe code in Hardpoint: Win32 window and GDI calls, each with its reason.
#[allow(unsafe_code)]
mod win32;

use windows::Globalization::Language;
use windows::Graphics::Capture::Direct3D11CaptureFramePool;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap,
};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::{Buffer, DataWriter, InMemoryRandomAccessStream};
use windows::core::{Array, HSTRING};

use crate::CaptureError;
use crate::image::Bgra;
use crate::panel::{self, Line, Rect, Word};

/// How long the capture frame may take to arrive.
const FRAME_WAIT_MS: u64 = 1000;

fn failed(e: windows::core::Error) -> CaptureError {
    CaptureError::Failed(e.message())
}

pub fn running_game_exe() -> Option<String> {
    win32::running_exe_path(crate::GAME_EXE)
}

pub fn capture_contract(title: &str) -> Result<String, CaptureError> {
    let window = win32::find_game_window(crate::GAME_EXE, title)?;
    let image = match win32::print_window(&window) {
        Ok(image) if !image.is_blank() => image,
        // PrintWindow saw nothing (some fullscreen modes): try the capture frame.
        _ => {
            let image = graphics_capture(&window)?;
            if image.is_blank() {
                return Err(CaptureError::Blank);
            }
            image
        }
    };
    read(&image)
}

pub fn read_picture(bytes: &[u8]) -> Result<String, CaptureError> {
    let bitmap = decode(bytes).map_err(|_| CaptureError::BadPicture)?;
    let image = to_bgra(&bitmap).map_err(failed)?;
    read(&image)
}

fn read(image: &Bgra) -> Result<String, CaptureError> {
    let language = Language::CreateLanguage(&HSTRING::from("en-US")).map_err(failed)?;
    if !OcrEngine::IsLanguageSupported(&language).map_err(failed)? {
        return Err(CaptureError::NoOcrLanguage);
    }
    let engine =
        OcrEngine::TryCreateFromLanguage(&language).map_err(|_| CaptureError::NoOcrLanguage)?;
    let max_side = OcrEngine::MaxImageDimension().map_err(failed)?;
    panel::read_contract(image, max_side, |img| ocr(&engine, img).map_err(failed))
}

fn ocr(engine: &OcrEngine, image: &Bgra) -> windows::core::Result<Vec<Line>> {
    let buffer = CryptographicBuffer::CreateFromByteArray(&image.pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        image.width as i32,
        image.height as i32,
        BitmapAlphaMode::Ignore,
    )?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let lines = result.Lines()?;
    let mut out = Vec::with_capacity(lines.Size()? as usize);
    for i in 0..lines.Size()? {
        let words = lines.GetAt(i)?.Words()?;
        let mut line = Line::default();
        for j in 0..words.Size()? {
            let word = words.GetAt(j)?;
            let r = word.BoundingRect()?;
            line.words.push(Word {
                text: word.Text()?.to_string_lossy(),
                rect: Rect {
                    x: r.X,
                    y: r.Y,
                    w: r.Width,
                    h: r.Height,
                },
            });
        }
        out.push(line);
    }
    Ok(out)
}

fn decode(bytes: &[u8]) -> windows::core::Result<SoftwareBitmap> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.FlushAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    decoder
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore)?
        .join()
}

fn to_bgra(bitmap: &SoftwareBitmap) -> windows::core::Result<Bgra> {
    let bitmap = SoftwareBitmap::Convert(bitmap, BitmapPixelFormat::Bgra8)?;
    let (w, h) = (bitmap.PixelWidth()? as u32, bitmap.PixelHeight()? as u32);
    let buffer = Buffer::Create(w * h * 4)?;
    bitmap.CopyToBuffer(&buffer)?;
    let mut bytes = Array::<u8>::new();
    CryptographicBuffer::CopyToByteArray(&buffer, &mut bytes)?;
    Bgra::new(w, h, bytes.to_vec()).ok_or_else(|| {
        windows::core::Error::new(windows::core::HRESULT(-1), "unexpected picture size")
    })
}

/// One frame of the window from `Windows.Graphics.Capture`. Windows draws its yellow border
/// round the window while the frame is taken; an unpackaged app cannot turn that off.
fn graphics_capture(window: &win32::GameWindow) -> Result<Bgra, CaptureError> {
    let (item, device) = win32::capture_item(window).map_err(failed)?;
    let frame = (|| {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.StartCapture()?;
        let started = std::time::Instant::now();
        let frame = loop {
            if let Ok(frame) = pool.TryGetNextFrame() {
                break Some(frame);
            }
            if started.elapsed().as_millis() as u64 > FRAME_WAIT_MS {
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let bitmap = match &frame {
            Some(f) => Some(SoftwareBitmap::CreateCopyFromSurfaceAsync(&f.Surface()?)?.join()?),
            None => None,
        };
        session.Close()?;
        pool.Close()?;
        Ok::<_, windows::core::Error>(bitmap)
    })()
    .map_err(failed)?;
    let bitmap = frame.ok_or(CaptureError::Blank)?;
    to_bgra(&bitmap).map_err(failed)
}
