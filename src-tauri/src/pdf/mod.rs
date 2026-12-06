pub mod compressor;
pub mod engine;
pub mod ghostscript;
pub mod merger;

use crate::converter::ConversionError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Conversion(#[from] ConversionError),

    #[error("PDF error: {0}")]
    Pdf(String),

    #[error("Ghostscript error: {0}")]
    Ghostscript(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CompressionQuality {
    Screen,
    #[default]
    Ebook,
    Printer,
    Prepress,
}

impl CompressionQuality {
    pub fn gs_setting(self) -> &'static str {
        match self {
            CompressionQuality::Screen => "/screen",
            CompressionQuality::Ebook => "/ebook",
            CompressionQuality::Printer => "/printer",
            CompressionQuality::Prepress => "/prepress",
        }
    }

    pub fn color_dpi(self) -> u32 {
        match self {
            CompressionQuality::Screen => 72,
            CompressionQuality::Ebook => 150,
            CompressionQuality::Printer | CompressionQuality::Prepress => 300,
        }
    }

    pub fn mono_dpi(self) -> u32 {
        match self {
            CompressionQuality::Screen => 150,
            CompressionQuality::Ebook => 300,
            CompressionQuality::Printer | CompressionQuality::Prepress => 600,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}
