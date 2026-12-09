#[cfg(test)]
use std::io::Write;
use std::io::{Cursor, Read};
pub const MAX_INPUT: usize = 32_000_000;
const MAX_OUTPUT: usize = 2_000_000;
const MAX_ARCHIVE: u64 = 32_000_000;

fn archive(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>, String> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "Invalid Office archive")?;
    if z.len() > 1000 {
        return Err("Office archive has too many entries".into());
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| "Invalid archive entry")?;
        if f.encrypted() || f.size() > MAX_ARCHIVE || f.enclosed_name().is_none() {
            return Err("Unsupported archive entry".into());
        }
        total = total.checked_add(f.size()).ok_or("Archive size overflow")?;
        if total > MAX_ARCHIVE {
            return Err("Expanded archive exceeds 32 MB".into());
        }
    }
    Ok(z)
}
pub(crate) fn check_output(s: String) -> Result<String, String> {
    if s.trim().is_empty() {
        return Err("No extractable text. Use a document with a text layer.".into());
    }
    if s.len() > MAX_OUTPUT || s.chars().count() > 500_000 {
        return Err("Extracted text exceeds size limit".into());
    }
    Ok(s.replace('\0', ""))
}
pub fn extract(ext: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() > MAX_INPUT {
        return Err("Invalid input size".into());
    }
    let text = match ext {
        "txt" | "md" | "csv" => {
            String::from_utf8(bytes.to_vec()).map_err(|_| "Only UTF-8 text is supported")?
        }
        "pdf" => {
            if !bytes.starts_with(b"%PDF-") {
                return Err("Invalid PDF header".into());
            }
            pdf_extract::extract_text_from_mem(bytes).map_err(|_| "Unable to extract PDF text")?
        }
        "docx" => {
            let mut z = archive(bytes)?;
            let f = z
                .by_name("word/document.xml")
                .map_err(|_| "Missing Word document body")?;
            let mut xml = String::new();
            f.take(MAX_ARCHIVE + 1)
                .read_to_string(&mut xml)
                .map_err(|_| "Invalid Word XML")?;
            if xml.len() as u64 > MAX_ARCHIVE {
                return Err("Word XML exceeds limit".into());
            }
            let opts = roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 250_000,
                ..Default::default()
            };
            let d = roxmltree::Document::parse_with_options(&xml, opts)
                .map_err(|_| "Invalid Word XML")?;
            let mut s = String::new();
            for p in d.descendants().filter(|n| {
                n.has_tag_name((
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                    "p",
                ))
            }) {
                for t in p.descendants().filter(|n| {
                    n.has_tag_name((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "t",
                    ))
                }) {
                    if let Some(v) = t.text() {
                        s.push_str(v);
                    }
                }
                s.push('\n');
                if s.len() > MAX_OUTPUT {
                    return Err("Word text exceeds limit".into());
                }
            }
            s
        }
        "xlsx" => {
            use calamine::{open_workbook_from_rs, Reader, Xlsx};
            archive(bytes)?;
            let mut workbook: Xlsx<_> =
                open_workbook_from_rs(Cursor::new(bytes)).map_err(|_| "Invalid workbook")?;
            let names = workbook.sheet_names();
            if names.len() > 100 {
                return Err("Too many worksheets".into());
            }
            let mut s = String::new();
            let mut cells = 0usize;
            for name in names {
                let range = workbook
                    .worksheet_range(&name)
                    .map_err(|_| "Cannot read worksheet")?;
                s.push_str(&format!("Sheet: {name}\n"));
                for (i, row) in range.rows().enumerate() {
                    cells = cells.checked_add(row.len()).ok_or("Too many cells")?;
                    if cells > 100_000 {
                        return Err("Workbook exceeds 100,000 cells".into());
                    }
                    s.push_str(&format!("Row {}: ", i + 1));
                    for (j, cell) in row.iter().enumerate() {
                        if j > 0 {
                            s.push_str(" | ")
                        }
                        s.push_str(&cell.to_string());
                        if s.len() > MAX_OUTPUT {
                            return Err("Workbook text exceeds limit".into());
                        }
                    }
                    s.push('\n');
                }
            }
            s
        }
        _ => return Err("Unsupported document format".into()),
    };
    check_output(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_and_invalid_inputs() {
        assert_eq!(extract("txt", b"hello").unwrap(), "hello");
        assert!(extract("txt", &[255]).is_err());
        assert!(extract("pdf", b"not pdf").is_err());
        assert!(extract("docx", b"not zip").is_err());
        assert!(extract("xlsx", b"not zip").is_err());
        assert!(extract("exe", b"no").is_err());
    }
    #[test]
    fn docx_fixture() {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Invoice 42</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        let bytes = z.finish().unwrap().into_inner();
        assert_eq!(extract("docx", &bytes).unwrap().trim(), "Invoice 42");
    }
    #[test]
    fn text_pdf_fixture() {
        let stream = "BT /F1 12 Tf 25 90 Td (INVOICE 42) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj\n{object}\nendobj", index + 1).unwrap();
        }
        let xref = pdf.len();
        write!(pdf, "xref\n0 6\n0000000000 65535 f \n").unwrap();
        for offset in offsets {
            writeln!(pdf, "{offset:010} 00000 n ").unwrap();
        }
        writeln!(
            pdf,
            "trailer\n<< /Root 1 0 R /Size 6 >>\nstartxref\n{xref}\n%%EOF"
        )
        .unwrap();
        assert!(extract("pdf", &pdf).unwrap().contains("INVOICE 42"));
    }

    #[test]
    fn workbook_and_text_fixtures() {
        let files = [
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Ledger" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><dimension ref="A1:B1"/><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Invoice</t></is></c><c r="B1"><v>42</v></c></row></sheetData></worksheet>"#,
            ),
        ];
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, xml) in files {
            archive
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(xml.as_bytes()).unwrap();
        }
        let text = extract("xlsx", &archive.finish().unwrap().into_inner()).unwrap();
        assert!(text.contains("Sheet: Ledger"));
        assert!(text.contains("Invoice | 42"));
        assert_eq!(extract("csv", b"Invoice,42").unwrap(), "Invoice,42");
        assert_eq!(extract("md", b"# Invoice 42").unwrap(), "# Invoice 42");
        assert!(extract("txt", &vec![b'x'; MAX_INPUT + 1]).is_err());
    }
}
