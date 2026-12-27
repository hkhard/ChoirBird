//! LIB-10 / COND-18 on Windows: PDF pages for note recognition, rendered by
//! Windows' own PDF engine (Windows.Data.Pdf) to grey PNGs at 300 DPI,
//! longest side at most 4200 px, as `apple_convert::CgPdfPages` on the Mac.
//! `/Rotate` and the crop box are honoured by Windows itself. Checked by the
//! installed app in CI (tools/ci/windows_installed_check.ps1): a Tauri unit
//! test exe does not start on Windows (it lacks the app's manifest).
use crate::convert::PdfPages;
use windows::core::Result as WinResult;
use windows::Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions};
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};

pub struct WinPdfPages {
    pub dpi: f64,
    /// Longest side limit in pixels, to bound memory on large pages.
    pub max_side: f64,
}

impl Default for WinPdfPages {
    fn default() -> Self {
        WinPdfPages {
            dpi: 300.0,
            max_side: 4200.0,
        }
    }
}

impl PdfPages for WinPdfPages {
    fn pages(&self, pdf: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let doc = open(pdf).map_err(|e| format!("cannot read the PDF: {e}"))?;
        let n = doc.PageCount().map_err(|e| e.to_string())?;
        (0..n)
            .map(|i| {
                let page = doc
                    .GetPage(i)
                    .map_err(|e| format!("page {} missing: {e}", i + 1))?;
                let png = self
                    .render(&page)
                    .map_err(|e| format!("page {}: {e}", i + 1))?;
                grey(&png)
            })
            .collect()
    }
}

fn open(pdf: &[u8]) -> WinResult<PdfDocument> {
    let stream = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&stream)?;
    w.WriteBytes(pdf)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    stream.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

impl WinPdfPages {
    fn render(&self, page: &PdfPage) -> WinResult<Vec<u8>> {
        // The size as shown (rotated, cropped), in 1/96 inch.
        let size = page.Size()?;
        let (w, h) = (f64::from(size.Width), f64::from(size.Height));
        let mut scale = self.dpi / 96.0;
        let longest = w.max(h) * scale;
        if longest > self.max_side {
            scale *= self.max_side / longest;
        }
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((w * scale).round().max(1.0) as u32)?;
        options.SetDestinationHeight((h * scale).round().max(1.0) as u32)?;
        // A high-contrast desktop must not turn the page black.
        options.SetIsIgnoringHighContrast(true)?;
        let out = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&out, &options)?
            .join()?;
        let n = out.Size()? as u32;
        let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.join()?;
        let mut png = vec![0u8; n as usize];
        r.ReadBytes(&mut png)?;
        Ok(png)
    }
}

/// Windows writes colour PNGs; homr gets grey ones on every platform.
fn grey(png: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_luma8();
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}
