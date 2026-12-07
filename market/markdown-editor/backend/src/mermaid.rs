//! mermaid 代码块：在 Rust 中把图表渲染成 SVG（mermaid-rs-renderer），预览与导出的
//! HTML 都不依赖 mermaid.js 和网络。
//!
//! SVG 以 `<img src="data:image/svg+xml;base64,…">` 嵌入：作为图片的 SVG 不会执行脚本，
//! 也不会加载外部资源，图表里的文字和样式指令即使没有被渲染器转义也无法注入页面。

use mermaid_rs_renderer::{RenderOptions, render_with_options};

/// 单个图表源码上限：超出时不渲染，避免大图拖慢每次预览
pub const MAX_DIAGRAM: usize = 64 * 1024;

/// 渲染结果：图片或带原文的错误提示
pub fn to_html(source: &str, label: &str) -> String {
    match render(source) {
        Ok(svg) => format!(
            "<figure class=\"mermaid\"><img alt=\"{}\" src=\"data:image/svg+xml;base64,{}\"></figure>\n",
            escape(label),
            base64(svg.as_bytes())
        ),
        Err(message) => format!(
            "<div class=\"mermaid-error\"><p>{}</p><pre><code class=\"language-mermaid\">{}</code></pre></div>\n",
            escape(&message),
            escape(source)
        ),
    }
}

fn render(source: &str) -> Result<String, String> {
    if source.len() > MAX_DIAGRAM {
        return Err(format!(
            "Mermaid: diagram larger than {} KB",
            MAX_DIAGRAM / 1024
        ));
    }
    let mut options = RenderOptions::modern();
    // 插件沙箱读不到系统字体；直接用字符宽度估算，本机测试与 WASM 中排版一致
    options.layout.fast_text_metrics = true;
    render_with_options(source, options).map_err(|error| format!("Mermaid: {error}"))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "mermaid_test.rs"]
mod tests;
