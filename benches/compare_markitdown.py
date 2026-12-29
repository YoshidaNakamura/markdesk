#!/usr/bin/env python3
"""Reproducible benchmark harness comparing MarkDesk (Rust) vs Python markitdown.

Measures:
  1. Release binary size (bytes / MB / MiB)
  2. Cold CLI startup latency (--version and --help)
  3. Per-format conversion latency (min / median / mean / p95 / max in ms)
  4. Parallel batch directory throughput (files/sec)
  5. Optional corrupted-fixture panic/crash resilience check

Uses only the Python 3 standard library. Gracefully skips Python `markitdown`
comparison if `markitdown` is not installed in PATH or the active Python env.
"""

from __future__ import annotations

import argparse
import datetime as dt
import importlib.util
import json
import os
import platform
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Sequence


SUPPORTED_EXTENSIONS = {
    ".docx",
    ".xlsx",
    ".xls",
    ".xlsb",
    ".ods",
    ".pptx",
    ".pdf",
    ".odt",
    ".epub",
    ".html",
    ".htm",
    ".csv",
    ".tsv",
}


def percentile(values: Sequence[float], pct: float) -> float:
    """Compute linear-interpolated percentile (0..100) without external deps."""
    if not values:
        return 0.0
    ordered = sorted(values)
    if len(ordered) == 1:
        return float(ordered[0])
    rank = (pct / 100.0) * (len(ordered) - 1)
    lo = int(rank)
    hi = min(lo + 1, len(ordered) - 1)
    frac = rank - lo
    return float(ordered[lo] + frac * (ordered[hi] - ordered[lo]))


def summarize_ms(samples_ms: Sequence[float]) -> dict[str, float]:
    if not samples_ms:
        return {"min_ms": 0.0, "median_ms": 0.0, "mean_ms": 0.0, "p95_ms": 0.0, "max_ms": 0.0}
    return {
        "min_ms": round(min(samples_ms), 3),
        "median_ms": round(statistics.median(samples_ms), 3),
        "mean_ms": round(statistics.mean(samples_ms), 3),
        "p95_ms": round(percentile(samples_ms, 95.0), 3),
        "max_ms": round(max(samples_ms), 3),
    }


def run_timed(cmd: Sequence[str], timeout_s: float = 120.0) -> dict[str, Any]:
    """Run subprocess once and return timing and exit info."""
    start_ns = time.perf_counter_ns()
    try:
        proc = subprocess.run(
            cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout_s,
            check=False,
        )
        elapsed_ms = (time.perf_counter_ns() - start_ns) / 1_000_000.0
        return {
            "ok": proc.returncode == 0,
            "returncode": proc.returncode,
            "elapsed_ms": elapsed_ms,
            "stdout_bytes": len(proc.stdout),
            "stderr_snippet": proc.stderr.decode("utf-8", errors="replace").strip()[:300],
            "stdout_text": proc.stdout.decode("utf-8", errors="replace").strip(),
        }
    except subprocess.TimeoutExpired:
        elapsed_ms = (time.perf_counter_ns() - start_ns) / 1_000_000.0
        return {
            "ok": False,
            "returncode": -1,
            "elapsed_ms": elapsed_ms,
            "stdout_bytes": 0,
            "stderr_snippet": f"Timed out after {timeout_s}s",
            "stdout_text": "",
        }
    except OSError as exc:
        return {
            "ok": False,
            "returncode": -1,
            "elapsed_ms": 0.0,
            "stdout_bytes": 0,
            "stderr_snippet": str(exc),
            "stdout_text": "",
        }


def benchmark_command(
    cmd: Sequence[str],
    iterations: int,
    warmup: int = 0,
) -> dict[str, Any]:
    """Run optional warmup calls followed by N timed iterations."""
    for _ in range(warmup):
        res = run_timed(cmd)
        if not res["ok"]:
            return {
                "status": "error",
                "returncode": res["returncode"],
                "error": res["stderr_snippet"] or f"Non-zero exit code {res['returncode']}",
                "samples_ms": [],
                "output_bytes": res["stdout_bytes"],
            }

    samples: list[float] = []
    last_out_bytes = 0
    for _ in range(iterations):
        res = run_timed(cmd)
        if not res["ok"]:
            return {
                "status": "error",
                "returncode": res["returncode"],
                "error": res["stderr_snippet"] or f"Non-zero exit code {res['returncode']}",
                "samples_ms": [round(s, 3) for s in samples],
                "output_bytes": res["stdout_bytes"],
            }
        samples.append(res["elapsed_ms"])
        last_out_bytes = res["stdout_bytes"]

    stats = summarize_ms(samples)
    return {
        "status": "ok",
        "iterations": iterations,
        "output_bytes": last_out_bytes,
        "samples_ms": [round(s, 3) for s in samples],
        **stats,
    }


def detect_markitdown(explicit_cmd: str | None) -> list[str] | None:
    """Resolve Python `markitdown` CLI command if installed."""
    if explicit_cmd:
        parts = shlex.split(explicit_cmd)
        if parts and (shutil.which(parts[0]) or Path(parts[0]).is_file()):
            return parts
        return None

    which_bin = shutil.which("markitdown")
    if which_bin:
        return [which_bin]

    if importlib.util.find_spec("markitdown") is not None:
        return [sys.executable, "-m", "markitdown"]

    return None


def detect_markdesk_batch_args(
    markdesk_bin: str,
    in_dir: Path,
    out_dir: Path,
) -> list[str]:
    """Detect whether `markdesk batch` expects `-o <out_dir>` or positional `<out_dir>`."""
    help_res = run_timed([markdesk_bin, "batch", "--help"])
    help_text = (help_res.get("stdout_text", "") + "\n" + help_res.get("stderr_snippet", "")).lower()
    if "--output" in help_text or " -o" in help_text:
        return [markdesk_bin, "batch", str(in_dir), "-o", str(out_dir)]
    return [markdesk_bin, "batch", str(in_dir), str(out_dir)]


def discover_fixtures(fixtures_dir: Path) -> list[Path]:
    """Return sorted top-level valid fixture files (excluding corrupted/)."""
    files = []
    for entry in sorted(fixtures_dir.iterdir()):
        if entry.is_file() and entry.suffix.lower() in SUPPORTED_EXTENSIONS:
            files.append(entry)
    return files


def benchmark_batch(
    markdesk_bin: str,
    markitdown_cmd: list[str] | None,
    fixtures: Sequence[Path],
    batch_copies: int,
    iterations: int,
    warmup: int,
) -> dict[str, Any]:
    """Measure batch directory conversion throughput (files/sec)."""
    with tempfile.TemporaryDirectory(prefix="markdesk_bench_") as tmp_root:
        root = Path(tmp_root)
        batch_in = root / "input"
        batch_in.mkdir()

        staged_files: list[Path] = []
        for copy_idx in range(batch_copies):
            sub = batch_in / f"batch_{copy_idx:02d}"
            sub.mkdir()
            for src in fixtures:
                dst = sub / src.name
                shutil.copy2(src, dst)
                staged_files.append(dst)

        total_files = len(staged_files)
        total_input_bytes = sum(p.stat().st_size for p in staged_files)

        # MarkDesk parallel batch
        md_samples: list[float] = []
        md_error: str | None = None
        for run_idx in range(warmup + iterations):
            out_dir = root / f"md_out_{run_idx}"
            out_dir.mkdir()
            cmd = detect_markdesk_batch_args(markdesk_bin, batch_in, out_dir)
            res = run_timed(cmd, timeout_s=300.0)
            if not res["ok"]:
                md_error = res["stderr_snippet"] or f"Exit code {res['returncode']}"
                break
            if run_idx >= warmup:
                md_samples.append(res["elapsed_ms"])

        if md_error is None and md_samples:
            md_stats = summarize_ms(md_samples)
            median_sec = md_stats["median_ms"] / 1000.0
            markdesk_batch = {
                "status": "ok",
                "total_files": total_files,
                "total_input_bytes": total_input_bytes,
                "iterations": iterations,
                "throughput_files_per_sec": round(total_files / median_sec, 2) if median_sec > 0 else 0.0,
                **md_stats,
            }
        else:
            markdesk_batch = {
                "status": "error",
                "total_files": total_files,
                "error": md_error or "No batch samples recorded",
            }

        # Python markitdown sequential CLI baseline (if installed)
        markitdown_batch: dict[str, Any]
        if markitdown_cmd is None:
            markitdown_batch = {
                "status": "skipped",
                "reason": "markitdown not installed",
            }
        else:
            # Time 1 full pass (or `iterations` if fast) over the exact same staged file set
            py_samples: list[float] = []
            succeeded_count = 0
            failed_count = 0
            py_runs = min(iterations, 3)
            for _ in range(py_runs):
                succeeded_count = 0
                failed_count = 0
                t0 = time.perf_counter_ns()
                for fpath in staged_files:
                    r = run_timed([*markitdown_cmd, str(fpath)], timeout_s=120.0)
                    if r["ok"]:
                        succeeded_count += 1
                    else:
                        failed_count += 1
                elapsed_ms = (time.perf_counter_ns() - t0) / 1_000_000.0
                py_samples.append(elapsed_ms)

            py_stats = summarize_ms(py_samples)
            py_sec = py_stats["median_ms"] / 1000.0
            markitdown_batch = {
                "status": "ok",
                "total_files": total_files,
                "succeeded_files": succeeded_count,
                "failed_files": failed_count,
                "iterations": py_runs,
                "throughput_files_per_sec": round(succeeded_count / py_sec, 2) if py_sec > 0 else 0.0,
                **py_stats,
            }

        speedup = None
        if (
            markdesk_batch.get("status") == "ok"
            and markitdown_batch.get("status") == "ok"
            and markitdown_batch.get("throughput_files_per_sec", 0) > 0
        ):
            speedup = round(
                markdesk_batch["throughput_files_per_sec"] / markitdown_batch["throughput_files_per_sec"],
                2,
            )

        return {
            "batch_copies": batch_copies,
            "total_files": total_files,
            "total_input_bytes": total_input_bytes,
            "markdesk": markdesk_batch,
            "markitdown": markitdown_batch,
            "throughput_speedup_x": speedup,
        }


def check_corrupted_resilience(markdesk_bin: str, corrupted_dir: Path) -> list[dict[str, Any]]:
    """Verify MarkDesk handles corrupted fixtures without panicking or crashing."""
    if not corrupted_dir.is_dir():
        return []
    results = []
    for path in sorted(p for p in corrupted_dir.iterdir() if p.is_file()):
        res = run_timed([markdesk_bin, "convert", str(path)], timeout_s=30.0)
        stderr_lower = res["stderr_snippet"].lower()
        panicked = (
            "panicked at" in stderr_lower
            or "rust_backtrace" in stderr_lower
            or res["returncode"] < 0  # killed by signal (SIGABRT/SIGSEGV)
        )
        results.append(
            {
                "file": path.name,
                "size_bytes": path.stat().st_size,
                "returncode": res["returncode"],
                "elapsed_ms": round(res["elapsed_ms"], 3),
                "panicked": panicked,
                "status": "FAIL (panic/signal)" if panicked else "PASS (graceful)",
                "stderr_snippet": res["stderr_snippet"],
            }
        )
    return results


def render_markdown(report: dict[str, Any]) -> str:
    env = report["environment"]
    binary = report["binary"]
    startup = report["cold_startup"]
    per_fmt = report["per_format"]
    batch = report["batch"]
    corrupted = report.get("corrupted_resilience", [])

    has_py = report["markitdown"]["available"]
    lines: list[str] = [
        "# MarkDesk Benchmark Report",
        "",
        f"- **Timestamp (UTC)**: `{env['timestamp_utc']}`",
        f"- **Platform**: `{env['system']} {env['machine']}` ({env['cpu_count']} CPUs)",
        f"- **MarkDesk binary**: `{binary['path']}` (`{binary['version']}`)",
        f"- **Binary size**: **{binary['size_mib']:.2f} MiB** ({binary['size_mb']:.2f} MB / {binary['size_bytes']:,} bytes)",
        f"- **Iterations**: `{report['config']['iterations']}` (warmup: `{report['config']['warmup']}`)",
    ]
    if has_py:
        lines.append(
            f"- **Python `markitdown` baseline**: `{report['markitdown']['command']}` (`{report['markitdown']['version']}`)"
        )
    else:
        lines.append(
            f"- **Python `markitdown` baseline**: _Not installed ({report['markitdown']['note']})_"
        )

    lines.extend(["", "## 1. Cold Startup Latency", ""])
    if has_py:
        lines.extend([
            "| Invocation | MarkDesk median (ms) | MarkDesk min (ms) | MarkDesk p95 (ms) | markitdown median (ms) | Speedup |",
            "|---|---:|---:|---:|---:|---:|",
        ])
    else:
        lines.extend([
            "| Invocation | MarkDesk median (ms) | MarkDesk min (ms) | MarkDesk p95 (ms) |",
            "|---|---:|---:|---:|",
        ])

    for flag in ("--version", "--help"):
        md_s = startup["markdesk"].get(flag, {})
        py_s = startup.get("markitdown", {}).get(flag, {})
        md_med = f"{md_s['median_ms']:.2f}" if md_s.get("status") == "ok" else "ERR"
        md_min = f"{md_s['min_ms']:.2f}" if md_s.get("status") == "ok" else "ERR"
        md_p95 = f"{md_s['p95_ms']:.2f}" if md_s.get("status") == "ok" else "ERR"
        if has_py:
            if py_s.get("status") == "ok" and md_s.get("status") == "ok" and md_s["median_ms"] > 0:
                sp = f"{py_s['median_ms'] / md_s['median_ms']:.1f}x"
                py_med = f"{py_s['median_ms']:.2f}"
            elif py_s.get("status") == "ok":
                py_med = f"{py_s['median_ms']:.2f}"
                sp = "—"
            else:
                py_med = "ERR"
                sp = "—"
            lines.append(f"| `{flag}` | {md_med} | {md_min} | {md_p95} | {py_med} | {sp} |")
        else:
            lines.append(f"| `{flag}` | {md_med} | {md_min} | {md_p95} |")

    lines.extend(["", "## 2. Per-Format Conversion Latency", ""])
    if has_py:
        lines.extend([
            "| Format | Input Size | MarkDesk median (ms) | min (ms) | p95 (ms) | markitdown median (ms) | Speedup |",
            "|---|---:|---:|---:|---:|---:|---:|",
        ])
    else:
        lines.extend([
            "| Format | Input Size | MarkDesk median (ms) | min (ms) | p95 (ms) | Output Bytes |",
            "|---|---:|---:|---:|---:|---:|",
        ])

    for item in per_fmt:
        fmt_label = f"`{item['extension']}` ({item['file']})"
        in_kb = f"{item['input_bytes'] / 1024:.1f} KB"
        md_r = item["markdesk"]
        if md_r.get("status") == "ok":
            md_med = f"{md_r['median_ms']:.2f}"
            md_min = f"{md_r['min_ms']:.2f}"
            md_p95 = f"{md_r['p95_ms']:.2f}"
            out_b = f"{md_r['output_bytes']:,}"
        else:
            md_med = md_min = md_p95 = "ERR"
            out_b = "0"

        if has_py:
            py_r = item.get("markitdown", {})
            if py_r.get("status") == "ok":
                py_med = f"{py_r['median_ms']:.2f}"
                sp = f"{item['speedup_x']:.1f}x" if item.get("speedup_x") else "—"
            else:
                py_med = "N/A"
                sp = "—"
            lines.append(f"| {fmt_label} | {in_kb} | {md_med} | {md_min} | {md_p95} | {py_med} | {sp} |")
        else:
            lines.append(f"| {fmt_label} | {in_kb} | {md_med} | {md_min} | {md_p95} | {out_b} |")

    lines.extend(["", "## 3. Batch Directory Throughput", ""])
    md_b = batch["markdesk"]
    py_b = batch["markitdown"]
    lines.append(
        f"Workload: **{batch['total_files']} files** "
        f"({batch['batch_copies']}× fixture set, {batch['total_input_bytes'] / 1024:.1f} KB total)."
    )
    lines.append("")
    if md_b.get("status") == "ok":
        lines.append(
            f"- **MarkDesk (`batch`)**: **{md_b['throughput_files_per_sec']:.2f} files/sec** "
            f"(median: `{md_b['median_ms']:.2f} ms`, min: `{md_b['min_ms']:.2f} ms`, p95: `{md_b['p95_ms']:.2f} ms`)"
        )
    else:
        lines.append(f"- **MarkDesk (`batch`)**: ERROR — `{md_b.get('error', 'unknown')}`")

    if py_b.get("status") == "ok":
        sp_txt = f" (**{batch['throughput_speedup_x']:.1f}x faster**)" if batch.get("throughput_speedup_x") else ""
        lines.append(
            f"- **Python `markitdown` (sequential CLI)**: **{py_b['throughput_files_per_sec']:.2f} files/sec** "
            f"(median: `{py_b['median_ms']:.2f} ms`, succeeded: {py_b['succeeded_files']}/{py_b['total_files']}){sp_txt}"
        )
    else:
        lines.append(f"- **Python `markitdown`**: _Skipped ({py_b.get('reason', 'not installed')})_")

    if corrupted:
        lines.extend(["", "## 4. Corrupted File Resilience (No-Panic Check)", ""])
        lines.extend([
            "| Corrupted File | Size (bytes) | Exit Code | Time (ms) | Result |",
            "|---|---:|---:|---:|---|",
        ])
        for c in corrupted:
            lines.append(
                f"| `{c['file']}` | {c['size_bytes']} | `{c['returncode']}` | {c['elapsed_ms']:.2f} | {c['status']} |"
            )

    lines.append("")
    return "\n".join(lines)


def main() -> int:
    default_fixtures = Path(__file__).resolve().parent / "fixtures"
    parser = argparse.ArgumentParser(
        description="Reproducible benchmark comparing MarkDesk (Rust) vs Python markitdown."
    )
    parser.add_argument(
        "--markdesk-bin",
        type=Path,
        required=True,
        help="Path to the compiled MarkDesk binary (e.g. target/release/markdesk)",
    )
    parser.add_argument(
        "--fixtures-dir",
        type=Path,
        default=default_fixtures,
        help=f"Directory containing sample.* fixtures (default: {default_fixtures})",
    )
    parser.add_argument(
        "--iterations",
        type=int,
        default=5,
        help="Number of timed iterations per measurement (default: 5)",
    )
    parser.add_argument(
        "--warmup",
        type=int,
        default=1,
        help="Number of warmup runs before per-format / batch timing (default: 1)",
    )
    parser.add_argument(
        "--batch-copies",
        type=int,
        default=5,
        help="Number of copies of the fixture set for batch throughput test (default: 5)",
    )
    parser.add_argument(
        "--markitdown-cmd",
        type=str,
        default=None,
        help="Optional explicit command to invoke Python markitdown (auto-detected if omitted)",
    )
    parser.add_argument(
        "--no-check-corrupted",
        action="store_true",
        help="Skip corrupted-file panic resilience check",
    )
    parser.add_argument(
        "--output-json",
        type=Path,
        default=None,
        help="Write machine-readable JSON results to this path",
    )
    parser.add_argument(
        "--output-md",
        type=Path,
        default=None,
        help="Write Markdown benchmark report to this path",
    )
    args = parser.parse_args()

    if args.iterations < 1:
        parser.error("--iterations must be >= 1")
    if args.warmup < 0:
        parser.error("--warmup must be >= 0")
    if args.batch_copies < 1:
        parser.error("--batch-copies must be >= 1")

    markdesk_path = args.markdesk_bin.resolve()
    if not markdesk_path.is_file():
        print(f"ERROR: MarkDesk binary not found at {markdesk_path}", file=sys.stderr)
        return 2
    if not os.access(markdesk_path, os.X_OK):
        print(f"ERROR: MarkDesk binary is not executable: {markdesk_path}", file=sys.stderr)
        return 2

    fixtures_dir = args.fixtures_dir.resolve()
    if not fixtures_dir.is_dir():
        print(f"ERROR: Fixtures directory not found at {fixtures_dir}", file=sys.stderr)
        return 2

    fixtures = discover_fixtures(fixtures_dir)
    if not fixtures:
        print(f"ERROR: No supported sample.* fixtures found in {fixtures_dir}", file=sys.stderr)
        return 2

    markdesk_bin = str(markdesk_path)
    bin_size_bytes = markdesk_path.stat().st_size
    ver_res = run_timed([markdesk_bin, "--version"])
    markdesk_version = ver_res["stdout_text"].splitlines()[0] if ver_res["stdout_text"] else "unknown"

    markitdown_cmd = detect_markitdown(args.markitdown_cmd)
    if markitdown_cmd is not None:
        py_ver = run_timed([*markitdown_cmd, "--version"])
        markitdown_version = (
            py_ver["stdout_text"].splitlines()[0]
            if py_ver["ok"] and py_ver["stdout_text"]
            else "installed (version unknown)"
        )
        markitdown_meta = {
            "available": True,
            "command": " ".join(markitdown_cmd),
            "version": markitdown_version,
            "note": "detected",
        }
    else:
        markitdown_meta = {
            "available": False,
            "command": None,
            "version": None,
            "note": "markitdown not installed in PATH or active Python environment; baseline skipped",
        }

    # 1. Cold startup time (--version and --help, no warmup)
    cold_startup: dict[str, Any] = {"markdesk": {}, "markitdown": {}}
    for flag in ("--version", "--help"):
        cold_startup["markdesk"][flag] = benchmark_command([markdesk_bin, flag], args.iterations, warmup=0)
        if markitdown_cmd is not None:
            cold_startup["markitdown"][flag] = benchmark_command([*markitdown_cmd, flag], args.iterations, warmup=0)

    # 2. Per-format conversion latency
    per_format: list[dict[str, Any]] = []
    for fpath in fixtures:
        ext = fpath.suffix.lower()
        md_res = benchmark_command([markdesk_bin, "convert", str(fpath)], args.iterations, warmup=args.warmup)
        if markitdown_cmd is not None:
            py_res = benchmark_command([*markitdown_cmd, str(fpath)], args.iterations, warmup=args.warmup)
        else:
            py_res = {"status": "skipped", "reason": "markitdown not installed"}

        speedup_x = None
        if (
            md_res.get("status") == "ok"
            and py_res.get("status") == "ok"
            and md_res.get("median_ms", 0) > 0
        ):
            speedup_x = round(py_res["median_ms"] / md_res["median_ms"], 2)

        per_format.append(
            {
                "file": fpath.name,
                "extension": ext,
                "input_bytes": fpath.stat().st_size,
                "markdesk": md_res,
                "markitdown": py_res,
                "speedup_x": speedup_x,
            }
        )

    # 3. Batch directory throughput
    batch_results = benchmark_batch(
        markdesk_bin=markdesk_bin,
        markitdown_cmd=markitdown_cmd,
        fixtures=fixtures,
        batch_copies=args.batch_copies,
        iterations=args.iterations,
        warmup=args.warmup,
    )

    # 4. Corrupted resilience check
    corrupted_results: list[dict[str, Any]] = []
    if not args.no_check_corrupted:
        corrupted_results = check_corrupted_resilience(markdesk_bin, fixtures_dir / "corrupted")

    report: dict[str, Any] = {
        "environment": {
            "timestamp_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "system": platform.system(),
            "release": platform.release(),
            "machine": platform.machine(),
            "cpu_count": os.cpu_count() or 1,
            "python_version": platform.python_version(),
        },
        "config": {
            "fixtures_dir": str(fixtures_dir),
            "iterations": args.iterations,
            "warmup": args.warmup,
            "batch_copies": args.batch_copies,
        },
        "binary": {
            "path": str(markdesk_path),
            "version": markdesk_version,
            "size_bytes": bin_size_bytes,
            "size_mib": round(bin_size_bytes / (1024 * 1024), 3),
            "size_mb": round(bin_size_bytes / 1_000_000, 3),
        },
        "markitdown": markitdown_meta,
        "cold_startup": cold_startup,
        "per_format": per_format,
        "batch": batch_results,
        "corrupted_resilience": corrupted_results,
    }

    md_text = render_markdown(report)

    if args.output_json is not None:
        args.output_json.parent.mkdir(parents=True, exist_ok=True)
        args.output_json.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    if args.output_md is not None:
        args.output_md.parent.mkdir(parents=True, exist_ok=True)
        args.output_md.write_text(md_text, encoding="utf-8")

    print(md_text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
