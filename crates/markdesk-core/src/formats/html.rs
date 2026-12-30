use crate::error::Result;
use crate::formats::{decode_text_with_charset, format_inline_styled, render_markdown_table};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};

/// Parse an HTML or XHTML document into clean Markdown, stripping boilerplate tags
/// (`<script>`, `<style>`, `<noscript>`, `<nav>`, `<footer>`, `<aside>`).
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(crate::error::MarkDeskError::parse(
            "html",
            "HTML input is empty",
        ));
    }
    if bytes.contains(&0) {
        return Err(crate::error::MarkDeskError::parse(
            "html",
            "HTML input contains NUL bytes and is unreadable",
        ));
    }

    let charset = sniff_html_charset(bytes);
    let html_str = decode_text_with_charset(bytes, charset.as_deref());
    if html_str.trim().is_empty() {
        return Err(crate::error::MarkDeskError::parse(
            "html",
            "HTML input did not contain readable text",
        ));
    }
    if let Some(tag) = unclosed_raw_text_tag(&html_str) {
        return Err(crate::error::MarkDeskError::parse(
            "html",
            format!("HTML input has an unclosed <{tag}> element and is unreadable"),
        ));
    }
    Ok(parse_str(&html_str, options))
}

/// Detect unclosed `<script>`, `<style>`, or `<noscript>` tags. HTML5 recovery
/// otherwise swallows the rest of the document as raw text, which MarkDesk then
/// strips, producing a near-empty conversion with a successful exit.
fn unclosed_raw_text_tag(html: &str) -> Option<&'static str> {
    let lower = html.to_ascii_lowercase();
    for tag in ["script", "style", "noscript"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}");
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(&open) {
            let start = search_from + rel;
            let after = start + open.len();
            match lower.as_bytes().get(after).copied() {
                None | Some(b'>') | Some(b'/') | Some(b' ') | Some(b'\t') | Some(b'\n')
                | Some(b'\r') => {}
                _ => {
                    search_from = after;
                    continue;
                }
            }
            let Some(gt_rel) = lower[start..].find('>') else {
                return Some(tag);
            };
            let open_end = start + gt_rel + 1;
            if lower[start..open_end].ends_with("/>") {
                search_from = open_end;
                continue;
            }
            let Some(close_rel) = lower[open_end..].find(&close) else {
                return Some(tag);
            };
            search_from = open_end + close_rel + close.len();
        }
    }
    None
}

/// Convert a decoded HTML/XHTML string into a `ParsedDocument`.
pub(crate) fn parse_str(html_str: &str, options: &ConvertOptions) -> ParsedDocument {
    let doc = Html::parse_document(html_str);
    let mut metadata = DocumentMetadata::default();

    // Extract metadata from <html lang>, <title>, and <meta>
    if let Ok(sel) = Selector::parse("html") {
        if let Some(el) = doc.select(&sel).next() {
            if let Some(lang) = el
                .value()
                .attr("lang")
                .or_else(|| el.value().attr("xml:lang"))
            {
                let l = lang.trim();
                if !l.is_empty() {
                    metadata.language = Some(l.to_string());
                }
            }
        }
    }
    if let Ok(sel) = Selector::parse("title") {
        if let Some(el) = doc.select(&sel).next() {
            let title: String = el.text().collect::<Vec<_>>().join("");
            let trimmed = collapse_inline_ws(&title);
            if !trimmed.is_empty() {
                metadata.title = Some(trimmed);
            }
        }
    }
    if let Ok(sel) = Selector::parse("meta[name][content]") {
        for el in doc.select(&sel) {
            let name = el
                .value()
                .attr("name")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let content = el.value().attr("content").unwrap_or_default().trim();
            if content.is_empty() {
                continue;
            }
            match name.as_str() {
                "author" if metadata.author.is_none() => {
                    metadata.author = Some(content.to_string());
                }
                "description" if metadata.subject.is_none() => {
                    metadata.subject = Some(content.to_string());
                }
                "keywords" => {
                    metadata
                        .extra
                        .insert("keywords".to_string(), content.to_string());
                }
                _ => {}
            }
        }
    }

    // Choose primary content root: prefer <main>, then single <article>, else <body>, else root
    let content_root = select_content_root(&doc);
    let mut ctx = RenderCtx {
        preserve_tables: options.preserve_tables,
        out: String::new(),
    };
    render_children(content_root, &mut ctx, 0);

    ParsedDocument {
        markdown: ctx.out,
        metadata,
        warnings: Vec::new(),
    }
}

fn select_content_root(doc: &Html) -> ElementRef<'_> {
    if let Ok(sel) = Selector::parse("main") {
        if let Some(main_el) = doc.select(&sel).next() {
            return main_el;
        }
    }
    if let Ok(sel) = Selector::parse("article") {
        let mut articles = doc.select(&sel);
        if let Some(first) = articles.next() {
            if articles.next().is_none() {
                return first;
            }
        }
    }
    if let Ok(sel) = Selector::parse("body") {
        if let Some(body) = doc.select(&sel).next() {
            return body;
        }
    }
    doc.root_element()
}

struct RenderCtx {
    preserve_tables: bool,
    out: String,
}

impl RenderCtx {
    fn ensure_blank_line(&mut self) {
        if self.out.is_empty() {
            return;
        }
        while self.out.ends_with(' ') || self.out.ends_with('\t') {
            self.out.pop();
        }
        if self.out.ends_with("\n\n") {
            return;
        }
        if self.out.ends_with('\n') {
            self.out.push('\n');
        } else {
            self.out.push_str("\n\n");
        }
    }

    fn ensure_newline(&mut self) {
        if self.out.is_empty() || self.out.ends_with('\n') {
            return;
        }
        self.out.push('\n');
    }
}

fn is_ignored_tag(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "style"
            | "noscript"
            | "nav"
            | "footer"
            | "aside"
            | "head"
            | "template"
            | "svg"
            | "iframe"
            | "canvas"
            | "audio"
            | "video"
    )
}

fn render_children(el: ElementRef<'_>, ctx: &mut RenderCtx, list_depth: usize) {
    let mut inline_buf = String::new();

    for child in el.children() {
        match child.value() {
            Node::Text(t) => {
                inline_buf.push_str(&t.text);
            }
            Node::Element(elem) => {
                let tag = elem.name().to_ascii_lowercase();
                if is_ignored_tag(&tag) {
                    continue;
                }
                let child_ref = match ElementRef::wrap(child) {
                    Some(r) => r,
                    None => continue,
                };

                if is_block_tag(&tag) {
                    flush_inline(&mut inline_buf, ctx);
                    render_block(child_ref, &tag, ctx, list_depth);
                } else {
                    let rendered = render_inline_element(child_ref, &tag);
                    inline_buf.push_str(&rendered);
                }
            }
            _ => {}
        }
    }

    flush_inline(&mut inline_buf, ctx);
}

fn flush_inline(buf: &mut String, ctx: &mut RenderCtx) {
    let collapsed = collapse_inline_ws(buf);
    buf.clear();
    if collapsed.is_empty() {
        return;
    }
    if !ctx.out.is_empty() && !ctx.out.ends_with('\n') {
        ctx.out.push('\n');
    }
    ctx.out.push_str(&collapsed);
    ctx.out.push('\n');
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "h1" | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "p"
            | "div"
            | "section"
            | "article"
            | "main"
            | "header"
            | "blockquote"
            | "pre"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "hr"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
    )
}

fn render_block(el: ElementRef<'_>, tag: &str, ctx: &mut RenderCtx, list_depth: usize) {
    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = (tag.as_bytes()[1] - b'0') as usize;
            let text = collect_inline_text(el);
            if !text.is_empty() {
                ctx.ensure_blank_line();
                ctx.out.push_str(&"#".repeat(level));
                ctx.out.push(' ');
                ctx.out.push_str(&text);
                ctx.out.push_str("\n\n");
            }
        }
        "p" | "figcaption" => {
            let text = collect_inline_text(el);
            if !text.is_empty() {
                ctx.ensure_blank_line();
                ctx.out.push_str(&text);
                ctx.out.push_str("\n\n");
            }
        }
        "hr" => {
            ctx.ensure_blank_line();
            ctx.out.push_str("---\n\n");
        }
        "pre" => {
            let lang = detect_code_language(el);
            let raw_code = collect_raw_text(el);
            let trimmed = raw_code.trim_matches('\n');
            if !trimmed.is_empty() {
                ctx.ensure_blank_line();
                ctx.out.push_str("```");
                if let Some(l) = lang {
                    ctx.out.push_str(&l);
                }
                ctx.out.push('\n');
                ctx.out.push_str(trimmed);
                ctx.out.push_str("\n```\n\n");
            }
        }
        "blockquote" => {
            let mut inner = RenderCtx {
                preserve_tables: ctx.preserve_tables,
                out: String::new(),
            };
            render_children(el, &mut inner, list_depth);
            let trimmed = inner.out.trim();
            if !trimmed.is_empty() {
                ctx.ensure_blank_line();
                for line in trimmed.lines() {
                    if line.trim().is_empty() {
                        ctx.out.push_str(">\n");
                    } else {
                        ctx.out.push_str("> ");
                        ctx.out.push_str(line);
                        ctx.out.push('\n');
                    }
                }
                ctx.out.push('\n');
            }
        }
        "ul" | "ol" => {
            let ordered = tag == "ol";
            if list_depth == 0 {
                ctx.ensure_blank_line();
            } else {
                ctx.ensure_newline();
            }
            let mut index = 1usize;
            for child in el.children() {
                if let Some(li) = ElementRef::wrap(child) {
                    if li.value().name().eq_ignore_ascii_case("li") {
                        render_list_item(li, ctx, list_depth, ordered, index);
                        index += 1;
                    }
                }
            }
            if list_depth == 0 {
                ctx.ensure_blank_line();
            }
        }
        "table" => {
            let rows = extract_html_table(el);
            if !rows.is_empty() {
                ctx.ensure_blank_line();
                if ctx.preserve_tables {
                    ctx.out.push_str(&render_markdown_table(&rows));
                } else {
                    for row in rows {
                        ctx.out.push_str(&row.join("\t"));
                        ctx.out.push('\n');
                    }
                }
                ctx.out.push('\n');
            }
        }
        "dt" => {
            let text = collect_inline_text(el);
            if !text.is_empty() {
                ctx.ensure_blank_line();
                ctx.out
                    .push_str(&format_inline_styled(&text, true, false, false));
                ctx.out.push('\n');
            }
        }
        "dd" => {
            let text = collect_inline_text(el);
            if !text.is_empty() {
                ctx.ensure_newline();
                ctx.out.push_str(": ");
                ctx.out.push_str(&text);
                ctx.out.push_str("\n\n");
            }
        }
        _ => {
            render_children(el, ctx, list_depth);
        }
    }
}

fn render_list_item(
    li: ElementRef<'_>,
    ctx: &mut RenderCtx,
    depth: usize,
    ordered: bool,
    index: usize,
) {
    let indent = "  ".repeat(depth);
    let marker = if ordered {
        format!("{index}. ")
    } else {
        "- ".to_string()
    };

    let mut inline_parts = String::new();
    let mut nested_lists = Vec::new();

    for child in li.children() {
        match child.value() {
            Node::Text(t) => inline_parts.push_str(&t.text),
            Node::Element(elem) => {
                let tag = elem.name().to_ascii_lowercase();
                if is_ignored_tag(&tag) {
                    continue;
                }
                if let Some(child_ref) = ElementRef::wrap(child) {
                    if tag == "ul" || tag == "ol" {
                        nested_lists.push((child_ref, tag));
                    } else if tag == "p" {
                        let p_text = collect_inline_text(child_ref);
                        if !p_text.is_empty() {
                            if !inline_parts.is_empty() {
                                inline_parts.push(' ');
                            }
                            inline_parts.push_str(&p_text);
                        }
                    } else {
                        inline_parts.push_str(&render_inline_element(child_ref, &tag));
                    }
                }
            }
            _ => {}
        }
    }

    let text = collapse_inline_ws(&inline_parts);
    if !text.is_empty() {
        ctx.ensure_newline();
        ctx.out.push_str(&indent);
        ctx.out.push_str(&marker);
        ctx.out.push_str(&text);
        ctx.out.push('\n');
    }

    for (nested, nested_tag) in nested_lists {
        render_block(nested, &nested_tag, ctx, depth + 1);
    }
}

fn render_inline_element(el: ElementRef<'_>, tag: &str) -> String {
    if is_ignored_tag(tag) {
        return String::new();
    }
    match tag {
        "br" => "\n".to_string(),
        "strong" | "b" => {
            let inner = collect_inline_raw(el);
            format_inline_styled(&inner, true, false, false)
        }
        "em" | "i" => {
            let inner = collect_inline_raw(el);
            format_inline_styled(&inner, false, true, false)
        }
        "code" | "kbd" | "samp" => {
            let inner = collect_raw_text(el);
            format_inline_styled(&inner, false, false, true)
        }
        "del" | "s" | "strike" => {
            let inner = collect_inline_text(el);
            if inner.is_empty() {
                String::new()
            } else {
                format!("~~{inner}~~")
            }
        }
        "a" => {
            let text = collect_inline_text(el);
            let href = el.value().attr("href").map(str::trim).unwrap_or("");
            if text.is_empty() {
                return String::new();
            }
            if href.is_empty() || href.to_ascii_lowercase().starts_with("javascript:") {
                text
            } else {
                format!("[{text}]({href})")
            }
        }
        "img" => {
            let alt = el.value().attr("alt").map(str::trim).unwrap_or("");
            let src = el.value().attr("src").map(str::trim).unwrap_or("");
            if alt.is_empty() {
                String::new()
            } else if src.is_empty() {
                alt.to_string()
            } else {
                format!("![{alt}]({src})")
            }
        }
        _ => collect_inline_raw(el),
    }
}

fn collect_inline_raw(el: ElementRef<'_>) -> String {
    let mut out = String::new();
    for child in el.children() {
        match child.value() {
            Node::Text(t) => out.push_str(&t.text),
            Node::Element(elem) => {
                let tag = elem.name().to_ascii_lowercase();
                if let Some(child_ref) = ElementRef::wrap(child) {
                    out.push_str(&render_inline_element(child_ref, &tag));
                }
            }
            _ => {}
        }
    }
    out
}

fn collect_inline_text(el: ElementRef<'_>) -> String {
    collapse_inline_ws(&collect_inline_raw(el))
}

fn collect_raw_text(el: ElementRef<'_>) -> String {
    el.text().collect::<Vec<_>>().join("")
}

fn detect_code_language(pre: ElementRef<'_>) -> Option<String> {
    if let Ok(sel) = Selector::parse("code") {
        if let Some(code_el) = pre.select(&sel).next() {
            if let Some(class) = code_el.value().attr("class") {
                for token in class.split_whitespace() {
                    if let Some(lang) = token
                        .strip_prefix("language-")
                        .or_else(|| token.strip_prefix("lang-"))
                    {
                        if !lang.is_empty() {
                            return Some(lang.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

fn extract_html_table(table: ElementRef<'_>) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    if let Ok(tr_sel) = Selector::parse("tr") {
        for tr in table.select(&tr_sel) {
            // Only pick rows belonging directly to this table (avoid double-counting nested tables)
            let nearest_table = tr
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find(|a| a.value().name().eq_ignore_ascii_case("table"));
            if nearest_table.map(|t| t.id()) != Some(table.id()) {
                continue;
            }
            let mut row = Vec::new();
            for child in tr.children() {
                if let Some(cell) = ElementRef::wrap(child) {
                    let tag = cell.value().name().to_ascii_lowercase();
                    if tag == "th" || tag == "td" {
                        row.push(collect_inline_text(cell));
                    }
                }
            }
            if !row.is_empty() {
                rows.push(row);
            }
        }
    }
    rows
}

fn collapse_inline_ws(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch == '\n' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
            pending_space = false;
        } else if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with('\n') {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn sniff_html_charset(bytes: &[u8]) -> Option<String> {
    let scan_len = bytes.len().min(2048);
    let head = String::from_utf8_lossy(&bytes[..scan_len]).to_ascii_lowercase();
    if let Some(pos) = head.find("charset=") {
        let rest = &head[pos + "charset=".len()..];
        let trimmed = rest.trim_start_matches(['"', '\'', ' ']);
        let label: String = trimmed
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !label.is_empty() {
            return Some(label);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_noise_and_prefers_main() {
        let html = r#"<!DOCTYPE html>
<html lang="vi">
<head>
  <title>Báo cáo MarkDesk</title>
  <meta name="author" content="Minh">
  <style>body { color: red; }</style>
  <script>console.log("ignore me");</script>
</head>
<body>
  <nav><a href="/home">Trang chủ</a></nav>
  <main>
    <h1>Tiêu đề chính</h1>
    <p>Đoạn văn có <strong>in đậm</strong>, <em>in nghiêng</em>, <code>code()</code> và <a href="https://example.com">liên kết</a>.</p>
    <ul><li>Mục 1</li><li>Mục 2</li></ul>
    <blockquote><p>Trích dẫn quan trọng</p></blockquote>
    <table><tr><th>Cột A</th><th>Cột B</th></tr><tr><td>1</td><td>2</td></tr></table>
  </main>
  <footer>Bản quyền 2026</footer>
</body>
</html>"#;

        let parsed = parse(html.as_bytes(), &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.title.as_deref(), Some("Báo cáo MarkDesk"));
        assert_eq!(parsed.metadata.author.as_deref(), Some("Minh"));
        assert_eq!(parsed.metadata.language.as_deref(), Some("vi"));
        assert!(parsed.markdown.contains("# Tiêu đề chính"));
        assert!(parsed.markdown.contains("**in đậm**"));
        assert!(parsed.markdown.contains("*in nghiêng*"));
        assert!(parsed.markdown.contains("`code()`"));
        assert!(parsed.markdown.contains("[liên kết](https://example.com)"));
        assert!(parsed.markdown.contains("- Mục 1"));
        assert!(parsed.markdown.contains("> Trích dẫn quan trọng"));
        assert!(parsed.markdown.contains("| Cột A | Cột B |"));
        assert!(!parsed.markdown.contains("ignore me"));
        assert!(!parsed.markdown.contains("Trang chủ"));
        assert!(!parsed.markdown.contains("Bản quyền 2026"));
    }

    #[test]
    fn handles_malformed_html_without_panic() {
        let html = b"<html><body><h1>Unclosed<p>Paragraph <b>bold<i>mix</tr></table>";
        let parsed = parse(html, &ConvertOptions::default()).unwrap();
        assert!(parsed.markdown.contains("Unclosed"));
        assert!(parsed.markdown.contains("Paragraph"));
    }

    #[test]
    fn rejects_unreadable_html_inputs() {
        let empty = parse(b"", &ConvertOptions::default()).unwrap_err();
        assert!(empty.to_string().contains("empty"));

        let nul = parse(b"<html>\0<body>secret</body>", &ConvertOptions::default()).unwrap_err();
        assert!(nul.to_string().to_lowercase().contains("nul"));

        let unclosed_style = parse(
            b"<!DOCTYPE html><html><head><title>Broken HTML<style>body { color: red; }\n\
              <body><h1>Visible heading</h1></body></html>",
            &ConvertOptions::default(),
        )
        .unwrap_err();
        assert!(unclosed_style.to_string().contains("unclosed <style>"));
    }
}
