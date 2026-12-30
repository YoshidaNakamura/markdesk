#!/usr/bin/env python3
"""Build a macOS .icns file from MarkDesk PNG icon assets."""

from __future__ import annotations

import argparse
import struct
import zlib
from pathlib import Path


PNG_SIG = b"\x89PNG\r\n\x1a\n"


def read_png_rgba(path: Path) -> tuple[int, int, bytes]:
    data = path.read_bytes()
    if data[:8] != PNG_SIG:
        raise ValueError(f"{path} is not a PNG file")
    offset = 8
    width = height = None
    bit_depth = color_type = None
    idat = bytearray()
    while offset + 8 <= len(data):
        length = struct.unpack(">I", data[offset : offset + 4])[0]
        chunk_type = data[offset + 4 : offset + 8]
        chunk = data[offset + 8 : offset + 8 + length]
        offset += 12 + length
        if chunk_type == b"IHDR":
            width, height, bit_depth, color_type, *_ = struct.unpack(">IIBBBBB", chunk)
        elif chunk_type == b"IDAT":
            idat.extend(chunk)
        elif chunk_type == b"IEND":
            break
    if width is None or height is None or bit_depth != 8 or color_type not in (2, 6):
        raise ValueError(f"{path}: expected 8-bit RGB/RGBA PNG")
    raw = zlib.decompress(bytes(idat))
    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    rows = []
    src = 0
    prev = bytearray(stride)
    for _ in range(height):
        filter_type = raw[src]
        src += 1
        row = bytearray(raw[src : src + stride])
        src += stride
        if filter_type == 1:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + left) & 255
        elif filter_type == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 255
        elif filter_type == 3:
            for i in range(stride):
                left = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((left + prev[i]) // 2)) & 255
        elif filter_type == 4:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 255
        elif filter_type != 0:
            raise ValueError(f"{path}: unsupported PNG filter {filter_type}")
        rows.append(bytes(row))
        prev = row
    rgba = bytearray()
    for row in rows:
        if bpp == 4:
            rgba.extend(row)
        else:
            for i in range(0, len(row), 3):
                rgba.extend(row[i : i + 3])
                rgba.append(255)
    return width, height, bytes(rgba)


def write_png_rgba(width: int, height: int, rgba: bytes) -> bytes:
    def chunk(tag: bytes, payload: bytes) -> bytes:
        return (
            struct.pack(">I", len(payload))
            + tag
            + payload
            + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)
        )

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"".join(
        [
            PNG_SIG,
            chunk(b"IHDR", ihdr),
            chunk(b"IDAT", zlib.compress(bytes(raw), 9)),
            chunk(b"IEND", b""),
        ]
    )


def resize_rgba(src_w: int, src_h: int, src: bytes, dst: int) -> bytes:
    out = bytearray(dst * dst * 4)
    for y in range(dst):
        sy = min(src_h - 1, (y * src_h) // dst)
        for x in range(dst):
            sx = min(src_w - 1, (x * src_w) // dst)
            si = (sy * src_w + sx) * 4
            di = (y * dst + x) * 4
            out[di : di + 4] = src[si : si + 4]
    return bytes(out)


def icns_entry(tag: bytes, payload: bytes) -> bytes:
    return tag + struct.pack(">I", 8 + len(payload)) + payload


def build_icns(png_256: Path, png_512: Path | None) -> bytes:
    w256, h256, rgba256 = read_png_rgba(png_256)
    if png_512 and png_512.is_file():
        w512, h512, rgba512 = read_png_rgba(png_512)
    else:
        w512, h512, rgba512 = w256, h256, rgba256

    def png_at(size: int) -> bytes:
        if size == w256 and h256 == w256:
            return png_256.read_bytes()
        if size == w512 and h512 == w512 and png_512 and png_512.is_file():
            return png_512.read_bytes()
        source_w, source_h, source = (w512, h512, rgba512) if size >= 256 else (w256, h256, rgba256)
        return write_png_rgba(size, size, resize_rgba(source_w, source_h, source, size))

    entries = [
        icns_entry(b"icp4", png_at(16)),
        icns_entry(b"icp5", png_at(32)),
        icns_entry(b"icp6", png_at(64)),
        icns_entry(b"ic07", png_at(128)),
        icns_entry(b"ic08", png_at(256)),
        icns_entry(b"ic09", png_at(512)),
        icns_entry(b"ic11", png_at(32)),
        icns_entry(b"ic12", png_at(64)),
        icns_entry(b"ic13", png_at(256)),
        icns_entry(b"ic14", png_at(512)),
    ]
    body = b"".join(entries)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--png-256", required=True)
    parser.add_argument("--png-512")
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    icns = build_icns(Path(args.png_256), Path(args.png_512) if args.png_512 else None)
    out = Path(args.output)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(icns)
    if not icns.startswith(b"icns") or len(icns) < 16:
        raise SystemExit("generated ICNS is invalid")
    print(f"Wrote {out} ({len(icns)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
