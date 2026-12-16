//! Compression reporting: before/after sizes and what was done.

use serde::Serialize;

/// Preset chosen by the user. Plain-language names are used in UIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionPreset {
    /// Structural cleanup only; embedded raster images are untouched.
    Lossless,
    /// Downsample oversized images to ~150 dpi, JPEG quality ~78.
    Balanced,
    /// Downsample oversized images to ~96 dpi, JPEG quality ~62
    /// (suited to email/upload limits).
    High,
}

impl CompressionPreset {
    /// Target effective DPI for embedded images (Balanced/High only).
    pub fn target_dpi(self) -> u32 {
        match self {
            Self::Lossless => u32::MAX,
            Self::Balanced => 150,
            Self::High => 96,
        }
    }

    /// JPEG quality used when re-encoding downsampled images.
    pub fn jpeg_quality(self) -> u8 {
        match self {
            Self::Lossless => 100,
            Self::Balanced => 78,
            Self::High => 62,
        }
    }

    /// Short lowercase identifier (config files, JSON output).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lossless => "lossless",
            Self::Balanced => "balanced",
            Self::High => "high",
        }
    }
}

impl std::str::FromStr for CompressionPreset {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "lossless" | "lossless-only" => Ok(Self::Lossless),
            "balanced" | "recommended" => Ok(Self::Balanced),
            "high" | "high-compression" | "email" => Ok(Self::High),
            other => Err(format!(
                "unknown compression preset '{other}' (expected lossless, balanced, or high)"
            )),
        }
    }
}

/// What happened to a single embedded image during compression.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImageDecision {
    /// PDF object identifier as `"<num> <gen>"`.
    pub object: String,
    /// Original pixel dimensions.
    pub original_width: u32,
    /// Original pixel height.
    pub original_height: u32,
    /// Dimensions after downsampling (equal to original when skipped).
    pub final_width: u32,
    /// Final pixel height.
    pub final_height: u32,
    /// Encoded stream size before / after, in bytes.
    pub original_bytes: u64,
    /// Final encoded stream size in bytes.
    pub final_bytes: u64,
    /// Whether the image was actually re-encoded at a smaller size.
    pub downsampled: bool,
    /// Why the image was left alone, when it was.
    pub skipped_reason: Option<String>,
}

/// Result of a compression run, ready for UI display or `--json` output.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompressionReport {
    /// Preset that was applied.
    pub preset: CompressionPreset,
    /// Input size in bytes.
    pub original_bytes: u64,
    /// Output size in bytes.
    pub compressed_bytes: u64,
    /// Bytes saved (`original - compressed`; negative means it grew).
    pub saved_bytes: i64,
    /// Percent saved (0–100 for a shrink; negative if it grew).
    pub saved_percent: f64,
    /// Page count of the document.
    pub pages: usize,
    /// Embedded images that were considered for downsampling.
    pub images_considered: usize,
    /// Embedded images actually downsampled/re-encoded.
    pub images_downsampled: usize,
    /// True when image re-encoding did not beat structural-only output,
    /// so the structural result was kept instead. Guarantees the output
    /// is never larger than the lossless-structural result.
    pub structural_fallback: bool,
    /// Per-image decisions (empty for the Lossless preset).
    pub images: Vec<ImageDecision>,
}

impl CompressionReport {
    /// Build a report from raw measurements.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        preset: CompressionPreset,
        original_bytes: u64,
        compressed_bytes: u64,
        pages: usize,
        images: Vec<ImageDecision>,
        structural_fallback: bool,
    ) -> Self {
        let saved_bytes = original_bytes as i64 - compressed_bytes as i64;
        let saved_percent = if original_bytes == 0 {
            0.0
        } else {
            saved_bytes as f64 / original_bytes as f64 * 100.0
        };
        let images_downsampled = images.iter().filter(|i| i.downsampled).count();
        let images_considered = images.len();
        Self {
            preset,
            original_bytes,
            compressed_bytes,
            saved_bytes,
            saved_percent,
            pages,
            images_considered,
            images_downsampled,
            structural_fallback,
            images,
        }
    }
}
