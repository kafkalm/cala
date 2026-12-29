//! One set of grammars for chat, read-only files and the editor. A document
//! keeps byte ranges, so switching view or palette does not parse it again.
use super::syntax_theme;
use gpui::{App, Context, HighlightStyle, SharedString, Task, Window};
use gpui_base::{
    input::{
        EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope, RopeExt,
    },
    text::{CodeBlock, TextViewDefaults},
};
use std::{cell::RefCell, ops::Range, rc::Rc, sync::LazyLock, time::Duration};
use syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
};

static GRAMMARS: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static COLORS: LazyLock<Vec<(Scope, &str)>> = LazyLock::new(|| {
    [
        ("comment", "comment"),
        ("keyword.control", "keyword"),
        ("keyword.declaration", "keyword"),
        ("keyword.other", "keyword"),
        ("storage", "keyword"),
        ("meta.annotation", "keyword"),
        ("entity.name", "function"),
        ("entity.other.attribute-name", "attribute"),
        ("variable.other.property", "property"),
        ("support.macro", "variable.special"),
        ("support.function.builtin", "constant"),
        ("support.type", "type"),
        ("support.class", "type"),
        ("constant.numeric", "number"),
        ("constant.language", "constant"),
        ("constant.character.escape", "string.escape"),
        ("string", "string"),
        ("markup.inserted", "string"),
        ("markup.deleted", "number"),
    ]
    .into_iter()
    .map(|(s, tag)| (Scope::new(s).unwrap(), tag))
    .collect()
});

#[derive(Default)]
struct Tokens(Vec<(Range<usize>, &'static str)>);

impl Tokens {
    fn parse<S: AsRef<str>>(lang: &str, lines: impl IntoIterator<Item = S>) -> Self {
        let mut result = Self::default();
        let lower = lang.to_ascii_lowercase();
        let token = match lower.as_str() {
            "" | "text" | "plaintext" | "plain" => return result,
            "csharp" => "cs",
            "jsx" => "js",
            "shell" | "sh" | "zsh" => "bash",
            "jsonc" | "jsonl" => "json",
            "mdx" | "markdown_inline" => "md",
            "ejs" | "embedded_template" => "erb",
            "make" => "makefile",
            other => other,
        };
        let Some(grammar) = GRAMMARS.find_syntax_by_token(token) else {
            return result;
        };
        let mut parser = ParseState::new(grammar);
        let mut scopes = ScopeStack::new();
        let mut offset = 0;
        for line in lines {
            let line = line.as_ref();
            let start = offset;
            let mut binding = false;
            offset += line.len();
            let Ok(ops) = parser.parse_line(line, &GRAMMARS) else {
                continue;
            };
            for (range, op) in ScopeRangeIterator::new(&ops, line) {
                if scopes.apply(op).is_err() || range.is_empty() {
                    continue;
                }
                let tag = scopes.scopes.iter().rev().find_map(|s| {
                    COLORS
                        .iter()
                        .find_map(|(prefix, name)| prefix.is_prefix_of(*s).then_some(*name))
                });
                let mut span = start + range.start..start + range.end;
                // The Rust grammar calls both "let" and "u32" storage types.
                // CodeMirror distinguishes primitives and local definitions.
                let tag = if grammar.name == "Rust" {
                    let s = &line[range];
                    let word = s.trim();
                    let definition = binding
                        && tag.is_none()
                        && !word.is_empty()
                        && word.chars().all(|c| c == '_' || c.is_alphanumeric());
                    if !word.is_empty() {
                        binding =
                            tag == Some("keyword") && (word == "let" || binding && word == "mut");
                    }
                    if definition {
                        span.start += s.len() - s.trim_start().len();
                        span.end = span.start + word.len();
                        Some("variable")
                    } else if tag == Some("keyword")
                        && matches!(
                            word,
                            "u8" | "u16"
                                | "u32"
                                | "u64"
                                | "u128"
                                | "usize"
                                | "i8"
                                | "i16"
                                | "i32"
                                | "i64"
                                | "i128"
                                | "isize"
                                | "f16"
                                | "f32"
                                | "f64"
                                | "bool"
                                | "char"
                                | "str"
                        )
                    {
                        Some("number")
                    } else {
                        tag
                    }
                } else {
                    tag
                };
                if let Some(tag) = tag {
                    if let Some((last, k)) = result.0.last_mut()
                        && *k == tag
                        && last.end == span.start
                    {
                        last.end = span.end
                    } else {
                        result.0.push((span, tag))
                    }
                }
            }
        }
        result
    }

    fn file(lang: &str, text: &Rope) -> Self {
        // Include actual line separators, including CRLF, in the byte offsets.
        Self::parse(
            lang,
            (0..text.lines_len()).map(|row| {
                let start = text.line_start_offset(row);
                let end = if row + 1 == text.lines_len() {
                    text.len()
                } else {
                    text.line_start_offset(row + 1)
                };
                text.slice(start..end).to_string()
            }),
        )
    }

    fn styles(
        &self,
        range: Range<usize>,
        palette: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut runs = Vec::new();
        let first = self.0.partition_point(|(span, _)| span.end <= range.start);
        let mut cursor = range.start;
        for (span, name) in self.0[first..]
            .iter()
            .take_while(|(span, _)| span.start < range.end)
        {
            if let Some(style) = palette.style(name) {
                let start = range.start.max(span.start);
                let end = range.end.min(span.end);
                if cursor < start {
                    runs.push((cursor..start, HighlightStyle::default()));
                }
                if start < end {
                    runs.push((start..end, style));
                }
                cursor = end;
            }
        }
        if cursor < range.end || runs.is_empty() {
            runs.push((cursor..range.end, HighlightStyle::default()))
        }
        runs
    }

    // Until the worker returns, leave the changed token unstyled and move
    // the untouched suffix with its text. Never split a UTF-8 character.
    fn shift(&mut self, old: Range<usize>, new_end: usize) {
        let first = self.0.partition_point(|(s, _)| s.end <= old.start);
        let after = first + self.0[first..].partition_point(|(s, _)| s.start < old.end);
        self.0.drain(first..after);
        if old.end != new_end {
            let shift = |n: usize| n - old.end + new_end;
            for (span, _) in &mut self.0[first..] {
                *span = shift(span.start)..shift(span.end);
            }
        }
    }
}

pub fn install(dark: bool, cx: &mut App) {
    let palette = syntax_theme(dark, false);
    TextViewDefaults::global(cx)
        .with_code_block_highlighter(move |block: &CodeBlock| {
            let Some(lang) = block.lang() else {
                return Vec::new();
            };
            let code = block.code();
            Tokens::parse(&lang, code.split_inclusive('\n'))
                .0
                .into_iter()
                .filter_map(|(span, name)| palette.style(name).map(|style| (span, style)))
                .collect()
        })
        .install(cx);
}

#[derive(Default)]
struct Buffer {
    tokens: Tokens,
    job: Option<Task<()>>,
}

#[derive(Default, Clone)]
pub struct FileSyntax {
    language: SharedString,
    buffer: Rc<RefCell<Buffer>>,
}

impl FileSyntax {
    pub fn attach(&mut self, lang: &str, editor: &mut EditorState, cx: &mut Context<EditorState>) {
        *self = Self {
            language: lang.to_owned().into(),
            ..Default::default()
        };
        if lang != "text" {
            let syntax = self.clone();
            editor.set_highlighter_factory(Rc::new(move |_| Some(Box::new(syntax.clone()))), cx);
        }
    }

    pub fn colored(&self) -> bool {
        !self.buffer.borrow().tokens.0.is_empty()
    }

    pub fn prepare(&self, text: &Rope, editor: &gpui::Entity<EditorState>, cx: &mut App) {
        if self.language != "text" && text.len() > 0 && self.buffer.borrow().job.is_none() {
            editor.update(cx, |_, cx| self.request(text, false, cx));
        }
    }

    fn request(&self, text: &Rope, editing: bool, cx: &mut Context<EditorState>) {
        let lang = self.language.clone();
        let text = text.clone();
        let buffer = Rc::downgrade(&self.buffer);
        // Replacing the task cancels pending work. Input can continue with
        // the shifted ranges without awaiting a grammar load or a reparse.
        self.buffer.borrow_mut().job = Some(cx.spawn(async move |owner, cx| {
            if editing {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
            }
            let parsed = cx
                .background_executor()
                .spawn(async move { Tokens::file(&lang, &text) })
                .await;
            if let Some(buffer) = buffer.upgrade() {
                buffer.borrow_mut().tokens = parsed;
                let _ = owner.update(cx, |_, cx| cx.notify());
            }
        }));
    }
}

impl InputHighlighter for FileSyntax {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let changed =
            edit.filter(|e| e.old_end_byte != e.start_byte || e.new_end_byte != e.start_byte);
        if let Some(change) = &changed {
            self.buffer
                .borrow_mut()
                .tokens
                .shift(change.start_byte..change.old_end_byte, change.new_end_byte);
        } else if self.buffer.borrow().job.is_some() {
            return;
        }
        self.request(text, changed.is_some(), cx);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        palette: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.buffer.borrow().tokens.styles(range.clone(), palette)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_keeps_byte_ranges_across_tabs_comments_and_utf8() {
        let code = "#[test]\nfn read(total: u32) -> u32 {\r\n\tlet text = \"订单\";\r\n\t/* 注释\n\t   跨行 */\n\tassert_eq!(n, 328);\n}";
        let tokens = Tokens::file("rust", &Rope::from(code));
        assert_eq!(tokens.0, Tokens::parse("rs", code.split_inclusive('\n')).0);
        let contains = |tag: &str, s: &str| {
            tokens
                .0
                .iter()
                .any(|(r, t)| *t == tag && code[r.clone()].contains(s))
        };
        assert!(contains("comment", "跨行"));
        assert!(contains("string", "订单"));
        assert!(contains("number", "328"));
        assert!(contains("number", "u32"));
        assert!(contains("variable", "text"));
        assert!(contains("variable.special", "assert_eq!"));
        for window in tokens.0.windows(2) {
            assert!(window[0].0.end <= window[1].0.start);
        }
    }
    #[test]
    fn shifted_ranges_survive_utf8_edits() {
        let mut text = "let 名 = \"金额\"; let n = 23;".to_owned();
        let mut tokens = Tokens::parse("rust", [text.as_str()]);
        for (old, new) in [
            ("金额", "订单 #2"),
            ("名", "📌"),
            ("📌", "name"),
            ("订单 ", ""),
            ("23", "238"),
        ] {
            let start = text.find(old).unwrap();
            let range = start..start + old.len();
            text.replace_range(range.clone(), new);
            tokens.shift(range, start + new.len());
            for (r, _) in &tokens.0 {
                assert!(text.get(r.clone()).is_some());
            }
            let runs = tokens.styles(0..text.len(), syntax_theme(false, true).as_ref());
            assert_eq!(runs.first().unwrap().0.start, 0);
            assert_eq!(runs.last().unwrap().0.end, text.len());
            for w in runs.windows(2) {
                assert_eq!(w[0].0.end, w[1].0.start);
            }
        }
        assert!(tokens.0.iter().any(|(r, _)| &text[r.clone()] == "let"));
        assert!(
            Tokens::parse("rust", [text.as_str()])
                .0
                .iter()
                .any(|(r, k)| *k == "number" && &text[r.clone()] == "238")
        );
    }

    #[test]
    fn reads_file_and_fence_languages() {
        for (langs, source) in [
            ("rust rs", "fn main() { println!(\"订单\"); }"),
            ("ts tsx js jsx", "const title = \"Cala\";"),
            ("css scss less", ".total { color: #ffff00; }"),
            ("html xml", "<b id=\"title\">金额</b>"),
            ("markdown", "# 说明\n\n示例 **Cala**"),
            ("json", r#"{"name":42}"#),
            ("python", "print('hello')"),
            ("go", "func main() { return }"),
            ("shell", "echo \"hello\""),
            ("c cpp java csharp", "int n = 42;"),
            ("kotlin", "val n = 1"),
            ("swift", "let n = 42"),
            ("sql", "SELECT * FROM example;"),
            ("toml", "value = 42"),
            ("yaml", "name: \"Cala\""),
            ("Dockerfile", "FROM ubuntu\nRUN echo \"ok\""),
        ] {
            for lang in langs.split_whitespace() {
                assert!(
                    !Tokens::parse(lang, source.split_inclusive('\n'))
                        .0
                        .is_empty(),
                    "{lang}"
                );
            }
        }
    }
}
