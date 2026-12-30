## Summary

<!-- Briefly describe what this PR changes and why. -->

## Related Issues

<!-- Link related issues, e.g. Closes #123 -->

## Changes Made

-

## Verification Checklist

- [ ] `cargo fmt --all -- --check` passes cleanly
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with zero warnings
- [ ] `cargo test --workspace` passes (including unit and E2E integration tests)
- [ ] Cross-platform path handling verified (`std::path::Path` / `PathBuf`; no hardcoded `/` or `\` separator assumptions)
- [ ] Pure-Rust & 100% offline guarantee preserved (no external Python/LibreOffice/Pandoc runtime deps or unintended network calls)
- [ ] Malformed/corrupted inputs fail gracefully with `MarkDeskError` (no panics on untrusted documents)
- [ ] Updated `README.md`, tests, or fixtures if CLI flags, MCP schemas, or supported formats changed

## Screenshots / Benchmark Notes (Optional)

<!-- Attach GUI screenshots or `benches/compare_markitdown.py` output if applicable. -->
