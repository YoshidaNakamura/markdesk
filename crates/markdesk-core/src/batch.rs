use crate::detect::detect_from_extension;
use crate::error::Result;
use crate::types::{BatchItemResult, BatchOptions, BatchProgress, BatchReport};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use walkdir::WalkDir;

/// Collect all supported document files inside `input_dir`.
pub fn collect_supported_files(input_dir: &Path, options: &BatchOptions) -> Result<Vec<PathBuf>> {
    let mut walker = WalkDir::new(input_dir);
    if !options.recursive {
        walker = walker.max_depth(1);
    }

    let filter: Option<Vec<String>> = options.extensions_filter.as_ref().map(|exts| {
        exts.iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .collect()
    });

    let mut files = Vec::new();
    for entry in walker.into_iter().filter_map(std::result::Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let fmt = detect_from_extension(path);
        if !fmt.is_supported() {
            continue;
        }
        if let Some(allowed) = &filter {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if !allowed.iter().any(|a| a == &ext) {
                continue;
            }
        }
        files.push(path.to_path_buf());
    }
    files.sort();
    Ok(files)
}

/// Convert all supported files in `input_dir` in parallel using `rayon`.
pub fn convert_directory<F>(
    input_dir: &Path,
    options: &BatchOptions,
    on_progress: F,
) -> Result<BatchReport>
where
    F: Fn(BatchProgress) + Send + Sync,
{
    let files = collect_supported_files(input_dir, options)?;
    Ok(convert_files(&files, options, on_progress))
}

/// Convert an explicit list of files in parallel using `rayon`.
pub fn convert_files<F>(files: &[PathBuf], options: &BatchOptions, on_progress: F) -> BatchReport
where
    F: Fn(BatchProgress) + Send + Sync,
{
    let started = Instant::now();
    let total = files.len();
    let completed = AtomicUsize::new(0);

    let items: Vec<BatchItemResult> = files
        .par_iter()
        .map(|path| {
            let item_start = Instant::now();
            let outcome = crate::convert_file(path, &options.convert);
            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;

            match outcome {
                Ok(res) => {
                    on_progress(BatchProgress {
                        completed: done,
                        total,
                        current_file: path.clone(),
                        succeeded: true,
                        error: None,
                    });
                    BatchItemResult {
                        input_path: path.clone(),
                        output_path: None,
                        format: res.format,
                        success: true,
                        token_count: res.token_count,
                        elapsed_ms: item_start.elapsed().as_millis() as u64,
                        error: None,
                        result: Some(res),
                    }
                }
                Err(err) => {
                    let msg = err.to_string();
                    on_progress(BatchProgress {
                        completed: done,
                        total,
                        current_file: path.clone(),
                        succeeded: false,
                        error: Some(msg.clone()),
                    });
                    BatchItemResult {
                        input_path: path.clone(),
                        output_path: None,
                        format: detect_from_extension(path),
                        success: false,
                        token_count: 0,
                        elapsed_ms: item_start.elapsed().as_millis() as u64,
                        error: Some(msg),
                        result: None,
                    }
                }
            }
        })
        .collect();

    let succeeded = items.iter().filter(|i| i.success).count();
    let failed = items.len() - succeeded;
    let total_tokens = items.iter().map(|i| i.token_count).sum();

    BatchReport {
        total_files: total,
        succeeded,
        failed,
        skipped: 0,
        total_tokens,
        elapsed_ms: started.elapsed().as_millis() as u64,
        items,
    }
}
