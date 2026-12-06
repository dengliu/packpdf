use crate::pdf::PdfError;
use lopdf::{Document, Object, ObjectId};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Copies inheritable PDF page attributes (`MediaBox`, `CropBox`, `Resources`, `Rotate`)
/// from ancestor `/Pages` nodes down to individual `/Page` dictionaries so flattening
/// the page tree across merged documents never drops inherited resources or page bounds.
fn materialize_inherited_page_attrs(doc: &mut Document, page_id: ObjectId) {
    let inheritable = [b"MediaBox".as_slice(), b"CropBox", b"Resources", b"Rotate"];

    let mut missing: Vec<&[u8]> = Vec::new();
    if let Ok(Object::Dictionary(page_dict)) = doc.get_object(page_id) {
        for key in inheritable {
            if !page_dict.has(key) {
                missing.push(key);
            }
        }
    }
    if missing.is_empty() {
        return;
    }

    // Walk up /Parent chain to resolve inherited values
    let mut found: Vec<(&[u8], Object)> = Vec::new();
    let mut current_id = page_id;
    let mut hops = 0usize;
    while !missing.is_empty() && hops < 32 {
        hops += 1;
        let parent_id = match doc.get_object(current_id) {
            Ok(Object::Dictionary(d)) => d.get(b"Parent").ok().and_then(|o| o.as_reference().ok()),
            _ => None,
        };
        let Some(pid) = parent_id else { break };
        if let Ok(Object::Dictionary(parent_dict)) = doc.get_object(pid) {
            missing.retain(|key| {
                if let Ok(val) = parent_dict.get(key) {
                    found.push((*key, val.clone()));
                    false
                } else {
                    true
                }
            });
        }
        current_id = pid;
    }

    if let Ok(Object::Dictionary(page_dict)) = doc.get_object_mut(page_id) {
        for (key, val) in found {
            page_dict.set(key, val);
        }
    }
}

/// Lossless pure-Rust PDF merger using `lopdf`.
/// Preserves exact vectors, fonts, and page bounds without re-distilling content streams.
pub fn merge_pdfs_rust(pdf_paths: &[PathBuf], output_path: &Path) -> Result<usize, PdfError> {
    if pdf_paths.is_empty() {
        return Err(PdfError::InvalidInput("No PDF files provided to merge".to_string()));
    }

    // Single PDF fast-path: validate & copy directly
    if pdf_paths.len() == 1 {
        let doc = Document::load(&pdf_paths[0])
            .map_err(|e| PdfError::Pdf(format!("Failed to load '{}': {e}", pdf_paths[0].display())))?;
        let page_count = doc.get_pages().len();
        if page_count == 0 {
            return Err(PdfError::Pdf(format!(
                "PDF '{}' contains no pages",
                pdf_paths[0].display()
            )));
        }
        std::fs::copy(&pdf_paths[0], output_path)?;
        return Ok(page_count);
    }

    let mut max_id = 1u32;
    let mut merged = Document::with_version("1.5");
    let mut all_page_ids: Vec<ObjectId> = Vec::new();

    for path in pdf_paths {
        let mut doc = Document::load(path)
            .map_err(|e| PdfError::Pdf(format!("Failed to parse '{}': {e}", path.display())))?;

        if doc.is_encrypted() {
            return Err(PdfError::Pdf(format!(
                "PDF '{}' is encrypted and requires Ghostscript fallback",
                path.display()
            )));
        }

        // Collect pages in document order before renumbering
        let pages_map: BTreeMap<u32, ObjectId> = doc.get_pages();
        if pages_map.is_empty() {
            return Err(PdfError::Pdf(format!(
                "PDF '{}' contains zero pages",
                path.display()
            )));
        }
        let ordered_page_ids: Vec<ObjectId> = pages_map.into_values().collect();
        for &pid in &ordered_page_ids {
            materialize_inherited_page_attrs(&mut doc, pid);
        }

        doc.renumber_objects_with(max_id);
        let offset = max_id - 1;
        max_id = doc.max_id + 1;

        for orig_id in ordered_page_ids {
            all_page_ids.push((orig_id.0 + offset, orig_id.1));
        }

        // Copy all non-Catalog / non-Pages structural objects so page resources stay intact
        for (obj_id, obj) in doc.objects {
            if let Object::Dictionary(ref dict) = obj {
                if let Ok(type_name) = dict.get(b"Type").and_then(Object::as_name) {
                    if type_name == b"Catalog" || type_name == b"Pages" {
                        continue;
                    }
                }
            }
            merged.objects.insert(obj_id, obj);
        }
    }

    let pages_id = (max_id, 0);
    max_id += 1;
    let catalog_id = (max_id, 0);

    // Point every merged Page object to the new unified root Pages dictionary
    for &pid in &all_page_ids {
        if let Ok(Object::Dictionary(page_dict)) = merged.get_object_mut(pid) {
            page_dict.set(b"Parent", Object::Reference(pages_id));
        }
    }

    let kids: Vec<Object> = all_page_ids.iter().copied().map(Object::Reference).collect();
    let total_pages = kids.len();

    let mut pages_dict = lopdf::Dictionary::new();
    pages_dict.set(b"Type", Object::Name(b"Pages".to_vec()));
    pages_dict.set(b"Kids", Object::Array(kids));
    pages_dict.set(b"Count", Object::Integer(total_pages as i64));
    merged.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let mut catalog_dict = lopdf::Dictionary::new();
    catalog_dict.set(b"Type", Object::Name(b"Catalog".to_vec()));
    catalog_dict.set(b"Pages", Object::Reference(pages_id));
    merged.objects.insert(catalog_id, Object::Dictionary(catalog_dict));

    merged.max_id = catalog_id.0;
    merged.trailer.set(b"Root", Object::Reference(catalog_id));
    merged.prune_objects();
    merged.renumber_objects();

    merged
        .save(output_path)
        .map_err(|e| PdfError::Pdf(format!("Failed to write merged PDF: {e}")))?;

    Ok(total_pages)
}

pub fn count_pdf_pages(path: &Path) -> usize {
    Document::load(path).map(|d| d.get_pages().len()).unwrap_or(0)
}
