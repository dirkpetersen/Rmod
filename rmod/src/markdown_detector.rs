//! Port of src/MarkdownDetector.lua.

/// Result of `MarkdownDetector.analyze`.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub score: i64,
    pub is_markdown: bool,
    pub reason: String,
}

/// `MarkdownDetector.isMarkdown(text)`
pub fn is_markdown(_text: &str) -> bool {
    todo!("MarkdownDetector.lua:isMarkdown")
}

/// `MarkdownDetector.analyze(text)`
pub fn analyze(_text: &str) -> Analysis {
    todo!("MarkdownDetector.lua:analyze")
}
