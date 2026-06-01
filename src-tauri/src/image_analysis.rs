use crate::wallpaper_library::{DominantColor, QualityFlag, QualityFlagCode};
use image::{imageops::FilterType, DynamicImage, GenericImageView, ImageReader};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_MIN_WIDTH: u32 = 1920;
const DEFAULT_MIN_HEIGHT: u32 = 1080;
const PHASH_SIZE: u32 = 8;

#[derive(Debug, Clone)]
pub struct ImageAnalysisOptions {
    pub min_width: u32,
    pub min_height: u32,
    pub expected_aspect_ratio: Option<f32>,
    pub aspect_ratio_tolerance: f32,
    pub known_content_hashes: HashSet<String>,
    pub known_perceptual_hashes: HashSet<String>,
    pub thumbnail_path: Option<PathBuf>,
}

impl Default for ImageAnalysisOptions {
    fn default() -> Self {
        Self {
            min_width: DEFAULT_MIN_WIDTH,
            min_height: DEFAULT_MIN_HEIGHT,
            expected_aspect_ratio: None,
            aspect_ratio_tolerance: 0.05,
            known_content_hashes: HashSet::new(),
            known_perceptual_hashes: HashSet::new(),
            thumbnail_path: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageAnalysis {
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: f32,
    pub dominant_colors: Vec<DominantColor>,
    pub content_hash: String,
    pub perceptual_hash: String,
    pub thumbnail_path: Option<PathBuf>,
    pub quality_flags: Vec<QualityFlag>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAnalysisFailure {
    pub flag: QualityFlag,
}

pub fn analyze_image(
    path: impl AsRef<Path>,
    options: &ImageAnalysisOptions,
) -> Result<ImageAnalysis, ImageAnalysisFailure> {
    let path = path.as_ref();

    if !is_supported_extension(path) {
        return Err(failure(
            QualityFlagCode::UnsupportedFormat,
            "File extension is not a supported wallpaper image format.",
        ));
    }

    let bytes = fs::read(path).map_err(|_| {
        failure(
            QualityFlagCode::UnreadableFile,
            "File could not be read from disk.",
        )
    })?;
    let content_hash = hash_bytes(&bytes);
    let image = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| {
            failure(
                QualityFlagCode::UnsupportedFormat,
                "Image format could not be detected.",
            )
        })?
        .decode()
        .map_err(|_| {
            failure(
                QualityFlagCode::UnreadableFile,
                "Image could not be decoded.",
            )
        })?;

    let (width, height) = image.dimensions();
    let aspect_ratio = width as f32 / height as f32;
    let perceptual_hash = average_hash(&image);
    let thumbnail_path = write_thumbnail(&image, options.thumbnail_path.as_deref())?;
    let mut quality_flags = Vec::new();

    if width < options.min_width || height < options.min_height {
        quality_flags.push(flag(
            QualityFlagCode::TooSmall,
            format!(
                "Image is {width}x{height}; minimum is {}x{}.",
                options.min_width, options.min_height
            ),
        ));
    }

    if let Some(expected) = options.expected_aspect_ratio {
        if (aspect_ratio - expected).abs() > options.aspect_ratio_tolerance {
            quality_flags.push(flag(
                QualityFlagCode::AspectMismatch,
                format!("Image aspect ratio {aspect_ratio:.3} does not match {expected:.3}."),
            ));
        }
    }

    if options.known_content_hashes.contains(&content_hash)
        || options.known_perceptual_hashes.contains(&perceptual_hash)
    {
        quality_flags.push(flag(
            QualityFlagCode::Duplicate,
            "Image matches an existing wallpaper hash.",
        ));
    }

    Ok(ImageAnalysis {
        width,
        height,
        aspect_ratio,
        dominant_colors: dominant_colors(&image),
        content_hash,
        perceptual_hash,
        thumbnail_path,
        quality_flags,
    })
}

pub fn generate_thumbnail(
    source_path: impl AsRef<Path>,
    thumbnail_path: impl AsRef<Path>,
) -> Result<PathBuf, ImageAnalysisFailure> {
    let bytes = fs::read(source_path.as_ref()).map_err(|_| {
        failure(
            QualityFlagCode::UnreadableFile,
            "File could not be read from disk.",
        )
    })?;
    let image = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| {
            failure(
                QualityFlagCode::UnsupportedFormat,
                "Image format could not be detected.",
            )
        })?
        .decode()
        .map_err(|_| {
            failure(
                QualityFlagCode::UnreadableFile,
                "Image could not be decoded.",
            )
        })?;
    write_thumbnail(&image, Some(thumbnail_path.as_ref()))?.ok_or_else(|| {
        failure(
            QualityFlagCode::UnreadableFile,
            "Thumbnail was not written.",
        )
    })
}

fn write_thumbnail(
    image: &DynamicImage,
    thumbnail_path: Option<&Path>,
) -> Result<Option<PathBuf>, ImageAnalysisFailure> {
    let Some(path) = thumbnail_path else {
        return Ok(None);
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| {
            failure(
                QualityFlagCode::UnreadableFile,
                "Thumbnail directory could not be created.",
            )
        })?;
    }

    image.thumbnail(512, 512).save(path).map_err(|_| {
        failure(
            QualityFlagCode::UnreadableFile,
            "Thumbnail could not be written.",
        )
    })?;

    Ok(Some(path.to_path_buf()))
}

fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("sha256:{hex}")
}

fn average_hash(image: &DynamicImage) -> String {
    let grayscale = image
        .resize_exact(PHASH_SIZE, PHASH_SIZE, FilterType::Triangle)
        .to_luma8();
    let pixels = grayscale
        .pixels()
        .map(|pixel| pixel[0] as u32)
        .collect::<Vec<_>>();
    let average = pixels.iter().sum::<u32>() / pixels.len() as u32;
    let mut bits = 0u64;

    for (index, value) in pixels.iter().enumerate() {
        if *value >= average {
            bits |= 1 << index;
        }
    }

    format!("ahash:{bits:016x}")
}

fn dominant_colors(image: &DynamicImage) -> Vec<DominantColor> {
    let sample = image.resize_exact(32, 32, FilterType::Triangle).to_rgb8();
    let mut buckets: HashMap<(u8, u8, u8), u32> = HashMap::new();

    for pixel in sample.pixels() {
        let bucket = (quantize(pixel[0]), quantize(pixel[1]), quantize(pixel[2]));
        *buckets.entry(bucket).or_insert(0) += 1;
    }

    let mut ranked = buckets.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|(_, left_count), (_, right_count)| right_count.cmp(left_count));
    ranked
        .into_iter()
        .take(5)
        .map(|((red, green, blue), _)| DominantColor {
            hex: format!("#{red:02x}{green:02x}{blue:02x}"),
            red,
            green,
            blue,
        })
        .collect()
}

fn quantize(value: u8) -> u8 {
    (value / 32) * 32
}

fn is_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "avif"
                    | "bmp"
                    | "gif"
                    | "hdr"
                    | "ico"
                    | "jpg"
                    | "jpeg"
                    | "png"
                    | "pnm"
                    | "qoi"
                    | "tga"
                    | "tif"
                    | "tiff"
                    | "webp"
            )
        })
        .unwrap_or(false)
}

fn failure(code: QualityFlagCode, message: impl Into<String>) -> ImageAnalysisFailure {
    ImageAnalysisFailure {
        flag: flag(code, message),
    }
}

fn flag(code: QualityFlagCode, message: impl Into<String>) -> QualityFlag {
    QualityFlag {
        code,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use tempfile::tempdir;

    fn write_test_image(path: &Path, width: u32, height: u32, color: [u8; 4]) {
        let image = ImageBuffer::from_fn(width, height, |_x, _y| Rgba(color));
        image.save(path).expect("save test image");
    }

    #[test]
    fn analyzes_valid_image_and_writes_thumbnail() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("wallpaper.png");
        let thumb = dir.path().join("thumb.png");
        write_test_image(&source, 2400, 1350, [24, 48, 36, 255]);

        let analysis = analyze_image(
            &source,
            &ImageAnalysisOptions {
                thumbnail_path: Some(thumb.clone()),
                ..Default::default()
            },
        )
        .expect("analysis");

        assert_eq!(analysis.width, 2400);
        assert_eq!(analysis.height, 1350);
        assert!(analysis.content_hash.starts_with("sha256:"));
        assert!(analysis.perceptual_hash.starts_with("ahash:"));
        assert!(analysis.quality_flags.is_empty());
        assert_eq!(analysis.thumbnail_path, Some(thumb.clone()));
        assert!(thumb.exists());
    }

    #[test]
    fn flags_low_resolution_images_as_too_small() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("small.png");
        write_test_image(&source, 800, 600, [120, 80, 40, 255]);

        let analysis = analyze_image(&source, &ImageAnalysisOptions::default()).expect("analysis");

        assert!(analysis
            .quality_flags
            .iter()
            .any(|flag| flag.code == QualityFlagCode::TooSmall));
    }

    #[test]
    fn rejects_unsupported_files_with_quality_flag() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("notes.txt");
        fs::write(&source, "not an image").expect("write text");

        let failure =
            analyze_image(&source, &ImageAnalysisOptions::default()).expect_err("failure");

        assert_eq!(failure.flag.code, QualityFlagCode::UnsupportedFormat);
    }

    #[test]
    fn rejects_unreadable_images_with_quality_flag() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("broken.jpg");
        fs::write(&source, "not really a jpeg").expect("write broken image");

        let failure =
            analyze_image(&source, &ImageAnalysisOptions::default()).expect_err("failure");

        assert_eq!(failure.flag.code, QualityFlagCode::UnreadableFile);
    }

    #[test]
    fn flags_exact_and_near_duplicates() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("original.png");
        let near_duplicate = dir.path().join("near.png");
        write_test_image(&source, 2400, 1350, [42, 80, 64, 255]);
        write_test_image(&near_duplicate, 1200, 675, [42, 80, 64, 255]);

        let original = analyze_image(&source, &ImageAnalysisOptions::default()).expect("original");
        let mut known_content_hashes = HashSet::new();
        known_content_hashes.insert(original.content_hash.clone());
        let exact_duplicate = analyze_image(
            &source,
            &ImageAnalysisOptions {
                known_content_hashes,
                ..Default::default()
            },
        )
        .expect("exact duplicate");

        let mut known_perceptual_hashes = HashSet::new();
        known_perceptual_hashes.insert(original.perceptual_hash);
        let perceptual_duplicate = analyze_image(
            &near_duplicate,
            &ImageAnalysisOptions {
                known_perceptual_hashes,
                ..Default::default()
            },
        )
        .expect("near duplicate");

        assert!(exact_duplicate
            .quality_flags
            .iter()
            .any(|flag| flag.code == QualityFlagCode::Duplicate));
        assert!(perceptual_duplicate
            .quality_flags
            .iter()
            .any(|flag| flag.code == QualityFlagCode::Duplicate));
    }

    #[test]
    fn flags_aspect_ratio_mismatch() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("portrait.png");
        write_test_image(&source, 1200, 1800, [42, 80, 64, 255]);

        let analysis = analyze_image(
            &source,
            &ImageAnalysisOptions {
                expected_aspect_ratio: Some(16.0 / 9.0),
                ..Default::default()
            },
        )
        .expect("analysis");

        assert!(analysis
            .quality_flags
            .iter()
            .any(|flag| flag.code == QualityFlagCode::AspectMismatch));
    }
}
