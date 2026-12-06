use crate::converter::ConversionError;
use std::fs;
use std::path::Path;
use svg2pdf::usvg;

pub fn convert_svg_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let svg_data = fs::read(input_path)?;

    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();

    let tree = usvg::Tree::from_data(&svg_data, &options).map_err(|e| {
        ConversionError::ConversionFailed(format!(
            "Failed to parse SVG '{}': {e}",
            input_path.display()
        ))
    })?;

    let pdf_bytes = svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions::default(),
    )
    .map_err(|e| {
        ConversionError::ConversionFailed(format!(
            "Failed to render SVG '{}' to PDF: {e}",
            input_path.display()
        ))
    })?;

    fs::write(output_path, pdf_bytes)?;
    Ok(())
}
