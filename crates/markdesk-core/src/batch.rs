use crate::detect::detect_from_extension;
use crate::error::{MarkDeskError, Result};
use crate::types::{BatchItemResult, BatchOptions, BatchProgress, BatchReport, ConversionResult};
use rayon::prelude::*;
use std::collections::HashMap;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use walkdir::{DirEntry, WalkDir};

fn is_hidden_entry(entry: &DirEntry) -> bool {
    // Always traverse the root directory passed by the caller.
    if entry.depth() == 0 {
        return false;
    }
    entry
        .file_name()
        .to_str()
        .is_some_and(|name| name.starts_with('.'))
}

/// Collect all supported document files inside `input_dir` in deterministic sorted order,
/// skipping hidden directories/files (such as `.git`) and respecting `recursive` and
/// `extensions_filter`.
pub fn collect_supported_files(input_dir: &Path, options: &BatchOptions) -> Result<Vec<PathBuf>> {
    if !input_dir.exists() {
        return Err(MarkDeskError::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!("input directory does not exist: {}", input_dir.display()),
        )));
    }
    if !input_dir.is_dir() {
        return Err(MarkDeskError::InvalidOption(format!(
            "expected a directory path, got: {}",
            input_dir.display()
        )));
    }

    let mut walker = WalkDir::new(input_dir);
    if !options.recursive {
        walker = walker.max_depth(1);
    }

    let filter: Option<Vec<String>> = options.extensions_filter.as_ref().and_then(|exts| {
        let cleaned: Vec<String> = exts
            .iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    });

    let mut files = Vec::new();
    for entry in walker
        .into_iter()
        .filter_entry(|e| !is_hidden_entry(e))
        .filter_map(std::result::Result::ok)
    {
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

/// Plan collision-free output paths under `output_dir` for every file in `files`.
/// Preserves relative subdirectory structure when `base_dir` is provided.
fn plan_output_paths(
    files: &[PathBuf],
    base_dir: Option<&Path>,
    output_dir: &Path,
    write_json: bool,
) -> Vec<PathBuf> {
    let out_ext = if write_json { "json" } else { "md" };

    // First pass: compute base candidate paths and detect collisions.
    let initial: Vec<PathBuf> = files
        .iter()
        .map(|input| {
            let rel = base_dir
                .and_then(|root| input.strip_prefix(root).ok())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| {
                    PathBuf::from(
                        input
                            .file_name()
                            .unwrap_or_else(|| std::ffi::OsStr::new("document")),
                    )
                });
            output_dir.join(rel).with_extension(out_ext)
        })
        .collect();

    let mut counts: HashMap<&PathBuf, usize> = HashMap::new();
    for p in &initial {
        *counts.entry(p).or_insert(0) += 1;
    }

    // Second pass: disambiguate colliding paths using original extension and/or numeric suffix.
    let mut used: HashMap<PathBuf, usize> = HashMap::new();
    files
        .iter()
        .zip(initial.iter())
        .map(|(input, candidate)| {
            let mut final_path = if counts.get(candidate).copied().unwrap_or(0) > 1 {
                let stem = input
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("document");
                let orig_ext = input
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_else(|| "doc".to_string());
                let parent = candidate.parent().unwrap_or(output_dir);
                parent.join(format!("{stem}_{orig_ext}.{out_ext}"))
            } else {
                candidate.clone()
            };

            if let Some(seen) = used.get_mut(&final_path) {
                *seen += 1;
                let suffix = *seen;
                let stem = final_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("document")
                    .to_string();
                let parent = final_path.parent().unwrap_or(output_dir).to_path_buf();
                final_path = parent.join(format!("{stem}_{suffix}.{out_ext}"));
            }
            used.entry(final_path.clone()).or_insert(1);
            final_path
        })
        .collect()
}

/// Write a single conversion result as `.md` or `.json` to `dest_path`, creating parent dirs.
fn write_batch_output(result: &ConversionResult, dest_path: &Path, write_json: bool) -> Result<()> {
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = if write_json {
        serde_json::to_string_pretty(result)
            .map_err(|e| MarkDeskError::Internal(format!("JSON serialization failed: {e}")))?
    } else {
        result.markdown.clone()
    };
    std::fs::write(dest_path, content)?;
    Ok(())
}

/// Convert all supported files in `input_dir` in parallel using `rayon`,
/// preserving relative subdirectory layout when `options.output_dir` is set.
pub fn convert_directory<F>(
    input_dir: &Path,
    options: &BatchOptions,
    on_progress: F,
) -> Result<BatchReport>
where
    F: Fn(BatchProgress) + Send + Sync,
{
    let files = collect_supported_files(input_dir, options)?;
    Ok(convert_files_with_base(
        &files,
        Some(input_dir),
        options,
        on_progress,
    ))
}

/// Convert an explicit list of files in parallel using `rayon`.
pub fn convert_files<F>(files: &[PathBuf], options: &BatchOptions, on_progress: F) -> BatchReport
where
    F: Fn(BatchProgress) + Send + Sync,
{
    convert_files_with_base(files, None, options, on_progress)
}

fn convert_files_with_base<F>(
    files: &[PathBuf],
    base_dir: Option<&Path>,
    options: &BatchOptions,
    on_progress: F,
) -> BatchReport
where
    F: Fn(BatchProgress) + Send + Sync,
{
    let started = Instant::now();
    let total = files.len();

    if total == 0 {
        return BatchReport {
            total_files: 0,
            succeeded: 0,
            failed: 0,
            skipped: 0,
            total_tokens: 0,
            elapsed_ms: started.elapsed().as_millis() as u64,
            items: Vec::new(),
        };
    }

    let planned_outputs: Option<Vec<PathBuf>> = options
        .output_dir
        .as_ref()
        .map(|out_dir| plan_output_paths(files, base_dir, out_dir, options.write_json));

    let completed = AtomicUsize::new(0);
    let progress_lock = Mutex::new(());

    let run_work = || {
        files
            .par_iter()
            .enumerate()
            .map(|(idx, path)| {
                let item_start = Instant::now();
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    crate::convert_file(path, &options.convert)
                })) {
                    Ok(res) => res,
                    Err(_) => Err(MarkDeskError::Internal(format!(
                        "parser panicked while converting {}",
                        path.display()
                    ))),
                };

                let item = match outcome {
                    Ok(res) => {
                        if let Some(outputs) = &planned_outputs {
                            let dest = &outputs[idx];
                            match write_batch_output(&res, dest, options.write_json) {
                                Ok(()) => BatchItemResult {
                                    input_path: path.clone(),
                                    output_path: Some(dest.clone()),
                                    format: res.format,
                                    success: true,
                                    token_count: res.token_count,
                                    elapsed_ms: item_start.elapsed().as_millis() as u64,
                                    error: None,
                                    result: Some(res),
                                },
                                Err(write_err) => BatchItemResult {
                                    input_path: path.clone(),
                                    output_path: None,
                                    format: res.format,
                                    success: false,
                                    token_count: 0,
                                    elapsed_ms: item_start.elapsed().as_millis() as u64,
                                    error: Some(write_err.to_string()),
                                    result: None,
                                },
                            }
                        } else {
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
                    }
                    Err(err) => BatchItemResult {
                        input_path: path.clone(),
                        output_path: None,
                        format: detect_from_extension(path),
                        success: false,
                        token_count: 0,
                        elapsed_ms: item_start.elapsed().as_millis() as u64,
                        error: Some(err.to_string()),
                        result: None,
                    },
                };

                // Serialize progress delivery so `completed` is observed monotonically.
                {
                    let _guard = progress_lock.lock().unwrap_or_else(|e| e.into_inner());
                    let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
                    on_progress(BatchProgress {
                        completed: done,
                        total,
                        current_file: path.clone(),
                        succeeded: item.success,
                        error: item.error.clone(),
                    });
                }

                item
            })
            .collect::<Vec<BatchItemResult>>()
    };

    let items = match options.max_threads.filter(|&n| n > 0) {
        Some(num_threads) => match rayon::ThreadPoolBuilder::new()
            .num_threads(num_threads)
            .build()
        {
            Ok(pool) => pool.install(run_work),
            Err(_) => run_work(),
        },
        None => run_work(),
    };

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DocumentMetadata, Format, PiiReport};
    use std::sync::atomic::AtomicU64;

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "markdesk_batch_test_{}_{}_{}",
                std::process::id(),
                label,
                id
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn collect_supported_files_respects_recursive_hidden_and_filter() {
        let tmp = TempDir::new("collect");
        let root = tmp.path();

        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();

        std::fs::write(root.join("b.pdf"), b"%PDF-1.7").unwrap();
        std::fs::write(root.join("a.docx"), b"PK").unwrap();
        std::fs::write(root.join("notes.txt"), b"ignored").unwrap();
        std::fs::write(root.join(".hidden.pdf"), b"%PDF-1.7").unwrap();
        std::fs::write(root.join(".git/inside.pdf"), b"%PDF-1.7").unwrap();
        std::fs::write(root.join("sub/c.csv"), b"a,b\n1,2\n").unwrap();

        // Recursive = true
        let all = collect_supported_files(root, &BatchOptions::default()).unwrap();
        let names: Vec<String> = all
            .iter()
            .map(|p| {
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(names, vec!["a.docx", "b.pdf", "sub/c.csv"]);

        // Recursive = false
        let shallow = collect_supported_files(
            root,
            &BatchOptions {
                recursive: false,
                ..Default::default()
            },
        )
        .unwrap();
        let shallow_names: Vec<String> = shallow
            .iter()
            .map(|p| {
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(shallow_names, vec!["a.docx", "b.pdf"]);

        // Extensions filter
        let filtered = collect_supported_files(
            root,
            &BatchOptions {
                extensions_filter: Some(vec![".CSV".to_string()]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].ends_with(Path::new("sub").join("c.csv")));

        // Non-existent path errors cleanly
        let err = collect_supported_files(&root.join("does-not-exist"), &BatchOptions::default());
        assert!(err.is_err());
    }

    #[test]
    fn plan_output_paths_preserves_subdirs_and_disambiguates_collisions() {
        let root = Path::new("/in");
        let out = Path::new("/out");
        let files = vec![
            PathBuf::from("/in/report.docx"),
            PathBuf::from("/in/report.pdf"),
            PathBuf::from("/in/nested/data.csv"),
        ];

        let planned = plan_output_paths(&files, Some(root), out, false);
        assert_eq!(planned[0], PathBuf::from("/out/report_docx.md"));
        assert_eq!(planned[1], PathBuf::from("/out/report_pdf.md"));
        assert_eq!(planned[2], PathBuf::from("/out/nested/data.md"));

        // Explicit file list without base_dir colliding filenames
        let dup_files = vec![
            PathBuf::from("/dir1/spec.pdf"),
            PathBuf::from("/dir2/spec.pdf"),
        ];
        let planned_dup = plan_output_paths(&dup_files, None, out, true);
        assert_eq!(planned_dup[0], PathBuf::from("/out/spec_pdf.json"));
        assert_eq!(planned_dup[1], PathBuf::from("/out/spec_pdf_2.json"));
    }

    #[test]
    fn write_batch_output_writes_md_and_json_files() {
        let tmp = TempDir::new("write_out");
        let res = ConversionResult {
            markdown: "# Hello\n\nWorld\n".to_string(),
            raw_markdown: "# Hello\n\nWorld\n".to_string(),
            format: Format::Html,
            metadata: DocumentMetadata {
                title: Some("Hello".to_string()),
                word_count: 2,
                char_count: 14,
                ..Default::default()
            },
            token_count: 4,
            chunks: Vec::new(),
            pii_report: PiiReport::default(),
            warnings: Vec::new(),
            elapsed_ms: 3,
        };

        let md_dest = tmp.path().join("nested/doc.md");
        write_batch_output(&res, &md_dest, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(&md_dest).unwrap(),
            "# Hello\n\nWorld\n"
        );

        let json_dest = tmp.path().join("nested/doc.json");
        write_batch_output(&res, &json_dest, true).unwrap();
        let parsed: ConversionResult =
            serde_json::from_str(&std::fs::read_to_string(&json_dest).unwrap()).unwrap();
        assert_eq!(parsed.format, Format::Html);
        assert_eq!(parsed.token_count, 4);
    }

    #[test]
    fn convert_directory_runs_in_parallel_with_progress_and_error_isolation() {
        let tmp = TempDir::new("parallel");
        let root = tmp.path().join("input");
        let out_dir = tmp.path().join("output");
        std::fs::create_dir_all(root.join("sub")).unwrap();

        // Create files that will fail cleanly (missing / stubbed parser) to test error isolation.
        std::fs::write(root.join("one.pdf"), b"%PDF-1.7\n").unwrap();
        std::fs::write(root.join("two.docx"), b"not-a-zip").unwrap();
        std::fs::write(root.join("sub/three.csv"), b"a,b\n1,2\n").unwrap();

        let events: Mutex<Vec<BatchProgress>> = Mutex::new(Vec::new());
        let opts = BatchOptions {
            output_dir: Some(out_dir),
            max_threads: Some(2),
            ..Default::default()
        };

        let report = convert_directory(&root, &opts, |p| {
            events.lock().unwrap().push(p);
        })
        .unwrap();

        assert_eq!(report.total_files, 3);
        assert_eq!(report.succeeded + report.failed, 3);
        assert_eq!(report.items.len(), 3);

        // Progress callbacks must be monotonic 1..=3.
        let recorded = events.into_inner().unwrap();
        assert_eq!(recorded.len(), 3);
        let counts: Vec<usize> = recorded.iter().map(|p| p.completed).collect();
        assert_eq!(counts, vec![1, 2, 3]);
        assert!(recorded.iter().all(|p| p.total == 3));
    }

    #[test]
    fn convert_files_empty_input_returns_empty_report() {
        let report = convert_files(&[], &BatchOptions::default(), |_| {
            panic!("callback should not be called for empty input");
        });
        assert_eq!(report.total_files, 0);
        assert_eq!(report.succeeded, 0);
        assert_eq!(report.failed, 0);
        assert!(report.items.is_empty());
    }
}
