//! Offline Windows OCR using installed OS language packs, within the bounded parser process.
#[cfg(windows)]
mod native {
 use windows::{Data::Pdf::{PdfDocument,PdfPageRenderOptions},Graphics::Imaging::{BitmapDecoder,BitmapPixelFormat,BitmapAlphaMode},Media::Ocr::OcrEngine,Storage::Streams::{DataWriter,InMemoryRandomAccessStream},Win32::System::WinRT::{RoInitialize,RoUninitialize,RO_INIT_MULTITHREADED}};
 use windows::core::Result;
 struct Apartment;
 impl Apartment{fn new()->Result<Self>{unsafe{RoInitialize(RO_INIT_MULTITHREADED)?;}Ok(Self)}}
 impl Drop for Apartment{fn drop(&mut self){unsafe{RoUninitialize()}}}
 fn stream(bytes:&[u8])->Result<InMemoryRandomAccessStream>{
  let stream=InMemoryRandomAccessStream::new()?;
  let writer=DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
  writer.WriteBytes(bytes)?;writer.StoreAsync()?.join()?;writer.FlushAsync()?.join()?;
  writer.DetachStream()?;stream.Seek(0)?;Ok(stream)
 }
 fn bitmap_text(engine:&OcrEngine,stream:&InMemoryRandomAccessStream)->std::result::Result<String,String>{
  stream.Seek(0).map_err(|e|e.to_string())?;
  let decoder=BitmapDecoder::CreateAsync(stream).and_then(|a|a.join()).map_err(|_|"Invalid image data")?;
  let limit=OcrEngine::MaxImageDimension().map_err(|_|"OCR unavailable")?.min(4096);
  let w=decoder.PixelWidth().map_err(|_|"Invalid image dimensions")?;
  let h=decoder.PixelHeight().map_err(|_|"Invalid image dimensions")?;
  if w==0||h==0||w>limit||h>limit{return Err(format!("Image exceeds OCR dimension limit ({limit}px)"))}
  let bitmap=decoder.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8,BitmapAlphaMode::Ignore).and_then(|a|a.join()).map_err(|_|"Cannot decode image")?;
  let result=engine.RecognizeAsync(&bitmap).and_then(|a|a.join()).map_err(|_|"Windows OCR failed")?;
  Ok(result.Text().map_err(|_|"Cannot read OCR result")?.to_string())
 }
 pub fn recognize(ext:&str,bytes:&[u8])->std::result::Result<String,String>{
  let _apartment=Apartment::new().map_err(|_|"Cannot initialize Windows OCR")?;
  let engine=OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_|"No installed Windows OCR language pack")?;
  let input=stream(bytes).map_err(|_|"Cannot load OCR input")?;
  if ext!="ocr-pdf"{return bitmap_text(&engine,&input)}
  if !bytes.starts_with(b"%PDF-"){return Err("Invalid PDF header".into())}
  let pdf=PdfDocument::LoadFromStreamAsync(&input).and_then(|a|a.join()).map_err(|_|"Cannot render PDF; encrypted or invalid document")?;
  let count=pdf.PageCount().map_err(|_|"Cannot read page count")?;
  if count==0||count>20{return Err("OCR requires a PDF of 1–20 pages".into())}
  let max=OcrEngine::MaxImageDimension().map_err(|_|"OCR unavailable")?.min(2200);
  let mut text=String::new();
  for i in 0..count{
   let page=pdf.GetPage(i).map_err(|_|"Cannot open page")?;
   let size=page.Size().map_err(|_|"Cannot measure page")?;
   if !size.Width.is_finite()||!size.Height.is_finite()||size.Width<=0.||size.Height<=0.{return Err("Invalid PDF page dimensions".into())}
   let scale=max as f32/size.Width.max(size.Height);
   let options=PdfPageRenderOptions::new().map_err(|_|"Cannot set rendering options")?;
   options.SetDestinationWidth((size.Width*scale).max(1.) as u32).map_err(|_|"Cannot set page width")?;
   options.SetDestinationHeight((size.Height*scale).max(1.) as u32).map_err(|_|"Cannot set page height")?;
   let output=InMemoryRandomAccessStream::new().map_err(|_|"Cannot allocate PDF image")?;
   page.RenderWithOptionsToStreamAsync(&output,&options).and_then(|a|a.join()).map_err(|_|"PDF page rendering failed")?;
   let found=bitmap_text(&engine,&output)?;
   if !found.trim().is_empty(){text.push_str(&format!("Page {}\n{}\n\n",i+1,found));}
   if text.len()>2_000_000{return Err("OCR output exceeds limit".into())}
  }
  if text.trim().is_empty(){return Err("No text recognized in PDF".into())}Ok(text)
 }
}
pub fn recognize(ext:&str,bytes:&[u8])->Result<String,String>{
 #[cfg(windows)] {native::recognize(ext,bytes)}
 #[cfg(not(windows))] {let _=(ext,bytes);Err("OCR is supported on Windows only".into())}
}
