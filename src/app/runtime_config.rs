//! 运行中配置页：只读展示内核实际加载的 `runtime.yaml`，提供 YAML 语法高亮、搜索、复制与分页。

use std::ops::Range;

use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, HighlightStyle, Rgba, SharedString, Styled,
    StyledText, div, px, rgb,
};
use rust_i18n::t;

use super::*;
use crate::assets::{
    ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_FOLDER, ICON_REFRESH_CW, ICON_SEARCH,
    ICON_TERMINAL, ICON_WINDOW_CLOSE,
};
use crate::theme::Palette;

/// 单页默认展示的最大行数；超大订阅通过按钮按需展开，避免一次排版上万行。
pub(super) const RUNTIME_CONFIG_PAGE_SIZE: usize = 300;

/// YAML 词法高亮类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum YamlTokenKind {
    Comment,
    Key,
    Punctuation,
    String,
    Number,
    Boolean,
    TagOrAnchor,
}

/// 单行高亮元数据；行号从 1 开始，`tokens` 保证严格递增、互不重叠且落在 UTF-8 字符边界。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HighlightedLine {
    pub(super) line_no: usize,
    pub(super) raw: SharedString,
    pub(super) tokens: Vec<(Range<usize>, YamlTokenKind)>,
}

/// 把整份 YAML 文本拆分为按行高亮的数据结构。
pub(super) fn highlight_yaml(content: &str) -> Vec<HighlightedLine> {
    content
        .lines()
        .enumerate()
        .map(|(index, line)| HighlightedLine {
            line_no: index + 1,
            raw: SharedString::from(line.to_owned()),
            tokens: tokenize_yaml_line(line),
        })
        .collect()
}

/// 对单行 YAML 做轻量词法着色，确保所有区间落在合法 UTF-8 边界上。
pub(super) fn tokenize_yaml_line(line: &str) -> Vec<(Range<usize>, YamlTokenKind)> {
    let mut tokens = Vec::new();
    let len = line.len();
    if len == 0 {
        return tokens;
    }

    let comment_start = find_comment_start(line);
    let code_end = comment_start.unwrap_or(len);
    let code = &line[..code_end];

    let mut pos = skip_ws(code, 0);
    if pos < code_end {
        let trimmed = code[pos..].trim_end();
        if trimmed == "---" || trimmed == "..." {
            tokens.push((pos..pos + trimmed.len(), YamlTokenKind::TagOrAnchor));
            pos = code_end;
        }
    }

    // 处理行首的一个或多个序列短横线 `- `（例如 `- - item`）。
    while pos < code_end {
        let rest = &code[pos..];
        if rest.starts_with("- ") || rest.starts_with("-\t") || rest.trim_end() == "-" {
            tokens.push((pos..pos + 1, YamlTokenKind::Punctuation));
            pos = skip_ws(code, pos + 1);
        } else {
            break;
        }
    }

    if pos < code_end {
        if let Some((key_end, colon_offset)) = find_mapping_colon(&code[pos..]) {
            if key_end > 0 {
                tokens.push((pos..pos + key_end, YamlTokenKind::Key));
            }
            let colon_pos = pos + colon_offset;
            tokens.push((colon_pos..colon_pos + 1, YamlTokenKind::Punctuation));
            tokenize_value(code, colon_pos + 1, &mut tokens);
        } else {
            tokenize_value(code, pos, &mut tokens);
        }
    }

    if let Some(c_start) = comment_start
        && c_start < len
    {
        tokens.push((c_start..len, YamlTokenKind::Comment));
    }

    debug_assert!(tokens_valid(line, &tokens));
    tokens
}

fn tokens_valid(line: &str, tokens: &[(Range<usize>, YamlTokenKind)]) -> bool {
    let mut last_end = 0;
    for (range, _) in tokens {
        if range.is_empty()
            || range.start < last_end
            || range.end > line.len()
            || !line.is_char_boundary(range.start)
            || !line.is_char_boundary(range.end)
        {
            return false;
        }
        last_end = range.end;
    }
    true
}

fn skip_ws(s: &str, mut pos: usize) -> usize {
    let bytes = s.as_bytes();
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    pos
}

/// 查找引号外的 YAML 注释起点；URL 中的 `#fragment` 前无空白，不当作注释。
fn find_comment_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
        } else if in_double {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
        } else {
            match b {
                b'\'' => in_single = true,
                b'"' => in_double = true,
                b'#' if i == 0 || matches!(bytes[i - 1], b' ' | b'\t') => return Some(i),
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// 查找引号结束位置（包含闭合引号的下一字节偏移）。
fn find_closing_quote(s: &str, quote: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        if quote == b'\'' {
            if bytes[i] == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                return Some(i + 1);
            }
        } else if bytes[i] == b'\\' {
            i += 2;
            continue;
        } else if bytes[i] == b'"' {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// 识别 `key: value` 或 `"quoted key": value`；URL 中的 `https://` 冒号后无空白，不误拆。
fn find_mapping_colon(s: &str) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if bytes[0] == b'"' || bytes[0] == b'\'' {
        let end = find_closing_quote(s, bytes[0])?;
        let colon_pos = skip_ws(s, end);
        if bytes.get(colon_pos) == Some(&b':')
            && bytes
                .get(colon_pos + 1)
                .is_none_or(|b| matches!(b, b' ' | b'\t'))
        {
            return Some((end, colon_pos));
        }
        return None;
    }

    if matches!(bytes[0], b'{' | b'[' | b'&' | b'*' | b'!') {
        return None;
    }

    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'{' | b'[') {
            return None;
        }
        if b == b':'
            && bytes
                .get(i + 1)
                .is_none_or(|next| matches!(next, b' ' | b'\t'))
        {
            let key_len = s[..i].trim_end_matches([' ', '\t']).len();
            if key_len > 0 {
                return Some((key_len, i));
            }
            return None;
        }
        i += 1;
    }
    None
}

fn tokenize_value(code: &str, mut pos: usize, tokens: &mut Vec<(Range<usize>, YamlTokenKind)>) {
    pos = skip_ws(code, pos);
    if pos >= code.len() {
        return;
    }

    // 处理前缀锚点、别名、标签或合并键（&anchor / *alias / !tag / <<）。
    let bytes = code.as_bytes();
    if matches!(bytes[pos], b'&' | b'*' | b'!') {
        let start = pos;
        pos += 1;
        while pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t' | b',' | b'}' | b']') {
            pos += 1;
        }
        tokens.push((start..pos, YamlTokenKind::TagOrAnchor));
        pos = skip_ws(code, pos);
        if pos >= code.len() {
            return;
        }
    }

    let rest = &code[pos..];
    if rest.starts_with('{') || rest.starts_with('[') {
        tokenize_flow(code, pos, tokens);
        return;
    }

    if rest.starts_with('"') || rest.starts_with('\'') {
        let quote = rest.as_bytes()[0];
        if let Some(rel_end) = find_closing_quote(rest, quote) {
            tokens.push((pos..pos + rel_end, YamlTokenKind::String));
        } else {
            let trimmed = rest.trim_end();
            if !trimmed.is_empty() {
                tokens.push((pos..pos + trimmed.len(), YamlTokenKind::String));
            }
        }
        return;
    }

    let trimmed = rest.trim_end();
    if trimmed.is_empty() {
        return;
    }
    let kind = classify_scalar(trimmed);
    tokens.push((pos..pos + trimmed.len(), kind));
}

/// 对流式映射 `{ ... }` 与流式列表 `[ ... ]` 做细粒度着色。
fn tokenize_flow(code: &str, mut pos: usize, tokens: &mut Vec<(Range<usize>, YamlTokenKind)>) {
    let bytes = code.as_bytes();
    while pos < bytes.len() {
        pos = skip_ws(code, pos);
        if pos >= bytes.len() {
            break;
        }
        let b = bytes[pos];
        if matches!(b, b'{' | b'}' | b'[' | b']' | b',' | b':') {
            tokens.push((pos..pos + 1, YamlTokenKind::Punctuation));
            pos += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            let end = find_closing_quote(&code[pos..], b)
                .map(|rel| pos + rel)
                .unwrap_or(bytes.len());
            let after = skip_ws(code, end);
            let is_key = bytes.get(after) == Some(&b':')
                && bytes
                    .get(after + 1)
                    .is_none_or(|n| matches!(n, b' ' | b'\t' | b',' | b'}' | b']'));
            tokens.push((
                pos..end,
                if is_key {
                    YamlTokenKind::Key
                } else {
                    YamlTokenKind::String
                },
            ));
            pos = end;
            continue;
        }
        if matches!(b, b'&' | b'*' | b'!') {
            let start = pos;
            pos += 1;
            while pos < bytes.len() && !matches!(bytes[pos], b' ' | b'\t' | b',' | b'}' | b']') {
                pos += 1;
            }
            tokens.push((start..pos, YamlTokenKind::TagOrAnchor));
            continue;
        }

        let start = pos;
        while pos < bytes.len() {
            let cur = bytes[pos];
            if matches!(cur, b',' | b'}' | b']' | b'{' | b'[') {
                break;
            }
            if cur == b':'
                && bytes
                    .get(pos + 1)
                    .is_none_or(|n| matches!(n, b' ' | b'\t' | b',' | b'}' | b']'))
            {
                break;
            }
            pos += 1;
        }
        let raw_slice = &code[start..pos];
        let trimmed = raw_slice.trim_end_matches([' ', '\t']);
        if !trimmed.is_empty() {
            let end = start + trimmed.len();
            let after = skip_ws(code, end);
            let is_key = bytes.get(after) == Some(&b':')
                && bytes
                    .get(after + 1)
                    .is_none_or(|n| matches!(n, b' ' | b'\t' | b',' | b'}' | b']'));
            let kind = if is_key {
                YamlTokenKind::Key
            } else {
                classify_scalar(trimmed)
            };
            tokens.push((start..end, kind));
        }
    }
}

fn classify_scalar(scalar: &str) -> YamlTokenKind {
    if scalar == "<<" {
        return YamlTokenKind::TagOrAnchor;
    }
    if is_yaml_bool_or_null(scalar) {
        return YamlTokenKind::Boolean;
    }
    if is_yaml_number(scalar) {
        return YamlTokenKind::Number;
    }
    YamlTokenKind::String
}

fn is_yaml_bool_or_null(value: &str) -> bool {
    value == "~"
        || value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("false")
        || value.eq_ignore_ascii_case("null")
}

fn is_yaml_number(value: &str) -> bool {
    let s = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    if s.is_empty() {
        return false;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let mut parts = s.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return false;
    }
    let valid_int = !int_part.is_empty() && int_part.bytes().all(|b| b.is_ascii_digit());
    let valid_frac =
        frac_part.is_none_or(|frac| !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit()));
    valid_int && valid_frac
}

#[derive(Clone, Copy)]
struct YamlColors {
    comment: Rgba,
    key: Rgba,
    punctuation: Rgba,
    string: Rgba,
    number: Rgba,
    boolean: Rgba,
    tag_or_anchor: Rgba,
}

impl YamlColors {
    fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                comment: rgb(0x7c8b99),
                key: rgb(0x79b8ff),
                punctuation: rgb(0x8b949e),
                string: rgb(0x7ee787),
                number: rgb(0xf2cc60),
                boolean: rgb(0xffa657),
                tag_or_anchor: rgb(0xd2a8ff),
            }
        } else {
            Self {
                comment: rgb(0x6e7781),
                key: rgb(0x0550ae),
                punctuation: rgb(0x57606a),
                string: rgb(0x116329),
                number: rgb(0x953800),
                boolean: rgb(0xcf222e),
                tag_or_anchor: rgb(0x8250df),
            }
        }
    }

    fn style(self, kind: YamlTokenKind) -> HighlightStyle {
        let color = match kind {
            YamlTokenKind::Comment => self.comment,
            YamlTokenKind::Key => self.key,
            YamlTokenKind::Punctuation => self.punctuation,
            YamlTokenKind::String => self.string,
            YamlTokenKind::Number => self.number,
            YamlTokenKind::Boolean => self.boolean,
            YamlTokenKind::TagOrAnchor => self.tag_or_anchor,
        };
        HighlightStyle {
            color: Some(color.into()),
            font_weight: (kind == YamlTokenKind::Key).then_some(FontWeight::MEDIUM),
            ..Default::default()
        }
    }
}

pub(super) fn render_runtime_config_section(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let query = app
        .runtime_config_search
        .read(cx)
        .content()
        .trim()
        .to_owned();
    let query_lower = query.to_lowercase();
    let total_lines = app.runtime_config_lines.len();
    let total_bytes = app.runtime_config_raw.len() as u64;

    let matching_lines: Vec<&HighlightedLine> = if query_lower.is_empty() {
        app.runtime_config_lines.iter().collect()
    } else {
        app.runtime_config_lines
            .iter()
            .filter(|line| line.raw.to_lowercase().contains(&query_lower))
            .collect()
    };

    let colors = YamlColors::for_theme(app.config.theme.is_dark());
    let summary = if query_lower.is_empty() {
        t!(
            "runtime_config.lines_info",
            lines = total_lines.to_string(),
            size = format_bytes(total_bytes)
        )
        .into_owned()
    } else {
        t!(
            "runtime_config.filtered_info",
            matched = matching_lines.len().to_string(),
            total = total_lines.to_string()
        )
        .into_owned()
    };
    let expanded = app.runtime_config_expanded;

    div()
        .mt_4()
        .p_4()
        .rounded_md()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(section_heading(
                    tr("runtime_config.title"),
                    tr("runtime_config.detail"),
                    ICON_TERMINAL,
                    palette,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(expanded, |actions| {
                            actions
                                .child(
                                    div()
                                        .id("runtime-config-refresh")
                                        .h(px(28.0))
                                        .px_2p5()
                                        .rounded_sm()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .cursor_pointer()
                                        .bg(palette.surface_alt)
                                        .border_1()
                                        .border_color(palette.border)
                                        .hover(|style| style.bg(palette.accent_soft))
                                        .text_xs()
                                        .text_color(palette.text)
                                        .child(icon(ICON_REFRESH_CW, palette.muted, 12.0))
                                        .child(tr("runtime_config.refresh"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reload_runtime_config_preview(cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("runtime-config-copy")
                                        .h(px(28.0))
                                        .px_2p5()
                                        .rounded_sm()
                                        .flex()
                                        .items_center()
                                        .map(|btn| {
                                            if app.runtime_config_raw.is_empty() {
                                                btn.opacity(0.5)
                                            } else {
                                                btn.cursor_pointer()
                                                    .hover(|style| style.bg(palette.accent_soft))
                                            }
                                        })
                                        .bg(if app.runtime_config_copied {
                                            palette.success_soft
                                        } else {
                                            palette.surface_alt
                                        })
                                        .border_1()
                                        .border_color(if app.runtime_config_copied {
                                            palette.success
                                        } else {
                                            palette.border
                                        })
                                        .text_xs()
                                        .text_color(if app.runtime_config_copied {
                                            palette.success
                                        } else {
                                            palette.text
                                        })
                                        .child(if app.runtime_config_copied {
                                            tr("runtime_config.copied")
                                        } else {
                                            tr("runtime_config.copy")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.copy_runtime_config(cx);
                                        })),
                                )
                                .child({
                                    let dir = app.paths.mihomo_config_dir.clone();
                                    div()
                                        .id("runtime-config-open-dir")
                                        .h(px(28.0))
                                        .px_2p5()
                                        .rounded_sm()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .cursor_pointer()
                                        .bg(palette.surface_alt)
                                        .border_1()
                                        .border_color(palette.border)
                                        .hover(|style| style.bg(palette.accent_soft))
                                        .text_xs()
                                        .text_color(palette.text)
                                        .child(icon(ICON_FOLDER, palette.muted, 12.0))
                                        .child(tr("runtime_config.open_dir"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_directory_in_explorer(dir.clone(), cx);
                                        }))
                                })
                        })
                        .child(
                            div()
                                .id("runtime-config-toggle")
                                .h(px(28.0))
                                .px_2p5()
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .gap_1()
                                .cursor_pointer()
                                .bg(palette.surface_alt)
                                .border_1()
                                .border_color(palette.border)
                                .hover(|style| style.bg(palette.accent_soft))
                                .text_xs()
                                .text_color(palette.muted)
                                .child(icon(
                                    if expanded {
                                        ICON_CHEVRON_DOWN
                                    } else {
                                        ICON_CHEVRON_RIGHT
                                    },
                                    palette.muted,
                                    12.0,
                                ))
                                .child(if expanded {
                                    tr("runtime_config.collapse")
                                } else {
                                    tr("runtime_config.expand")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_runtime_config_expanded(cx);
                                })),
                        ),
                ),
        )
        .when(expanded, |card| {
            card.child(
                div()
                    .mt_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_xs()
                            .text_color(palette.muted)
                            .truncate()
                            .child(app.paths.runtime_mihomo_config_display()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(SharedString::from(summary)),
                    ),
            )
            .child(
                div()
                    .mt_3()
                    .h(px(32.0))
                    .px_2p5()
                    .rounded_sm()
                    .bg(palette.surface_alt)
                    .border_1()
                    .border_color(palette.border)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(ICON_SEARCH, palette.muted, 14.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(palette.text)
                            .child(app.runtime_config_search.clone()),
                    )
                    .when(!query.is_empty(), |box_el| {
                        box_el.child(
                            div()
                                .id("runtime-config-search-clear")
                                .px_1p5()
                                .h(px(20.0))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|style| style.bg(palette.surface))
                                .child(icon(ICON_WINDOW_CLOSE, palette.muted, 11.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_runtime_config_search(cx);
                                })),
                        )
                    }),
            )
            .child(render_code_body(app, &matching_lines, colors, palette, cx))
        })
        .into_any_element()
}

fn render_code_body(
    app: &PureClash,
    matching_lines: &[&HighlightedLine],
    colors: YamlColors,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    if let Some(error) = app.runtime_config_error.as_ref() {
        return div()
            .mt_4()
            .p_6()
            .rounded_md()
            .bg(palette.surface_alt)
            .border_1()
            .border_color(palette.border)
            .text_xs()
            .text_color(rgb(0xd15b5b))
            .child(t!("runtime_config.read_failed", error = error.as_str()).into_owned())
            .into_any_element();
    }

    if app.runtime_config_lines.is_empty() {
        return div()
            .mt_4()
            .py(px(36.0))
            .rounded_md()
            .bg(palette.surface_alt)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(palette.text)
                    .child(tr("runtime_config.empty")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child(tr("runtime_config.empty_hint")),
            )
            .into_any_element();
    }

    if matching_lines.is_empty() {
        return div()
            .mt_4()
            .py(px(36.0))
            .rounded_md()
            .bg(palette.surface_alt)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child(tr("runtime_config.no_matches")),
            )
            .into_any_element();
    }

    let limit = app
        .runtime_config_visible_lines
        .max(RUNTIME_CONFIG_PAGE_SIZE);
    let shown = matching_lines.iter().take(limit);
    let remaining = matching_lines.len().saturating_sub(limit);

    let code_lines = div()
        .flex()
        .flex_col()
        .children(shown.map(|line| render_highlighted_line(line, colors, palette)));

    // Linux 保持全局配置的 UI 字体与回退链，避免覆盖字体族破坏 CJK 与彩色旗帜渲染。
    #[cfg(target_os = "windows")]
    let code_lines = code_lines.font_family("Consolas");
    #[cfg(target_os = "macos")]
    let code_lines = code_lines.font_family("Menlo");

    div()
        .mt_4()
        .rounded_md()
        .bg(palette.surface_alt)
        .border_1()
        .border_color(palette.border)
        .p_3()
        .child(
            div()
                .id("runtime-config-code")
                .w_full()
                .max_h(px(460.0))
                .overflow_scroll()
                .child(code_lines),
        )
        .when(remaining > 0, |container| {
            container.child(
                div()
                    .mt_3()
                    .pt_3()
                    .border_t_1()
                    .border_color(palette.border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .id("runtime-config-show-more")
                            .h(px(28.0))
                            .px_3()
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(palette.surface)
                            .border_1()
                            .border_color(palette.border)
                            .hover(|style| style.bg(palette.accent_soft))
                            .text_xs()
                            .text_color(palette.accent)
                            .child(
                                t!("runtime_config.show_more", count = remaining.to_string())
                                    .into_owned(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_more_runtime_config_lines(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("runtime-config-show-all")
                            .h(px(28.0))
                            .px_3()
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(palette.surface)
                            .border_1()
                            .border_color(palette.border)
                            .hover(|style| style.bg(palette.accent_soft))
                            .text_xs()
                            .text_color(palette.muted)
                            .child(tr("runtime_config.show_all"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_all_runtime_config_lines(cx);
                            })),
                    ),
            )
        })
        .into_any_element()
}

fn render_highlighted_line(
    line: &HighlightedLine,
    colors: YamlColors,
    palette: Palette,
) -> AnyElement {
    let text_el = if line.raw.is_empty() {
        div()
            .whitespace_nowrap()
            .text_xs()
            .child(" ")
            .into_any_element()
    } else {
        let highlights: Vec<(Range<usize>, HighlightStyle)> = line
            .tokens
            .iter()
            .map(|(range, kind)| (range.clone(), colors.style(*kind)))
            .collect();
        div()
            .whitespace_nowrap()
            .text_xs()
            .text_color(palette.text)
            .child(StyledText::new(line.raw.clone()).with_highlights(highlights))
            .into_any_element()
    };

    div()
        .flex()
        .items_start()
        .gap_3()
        .line_height(px(20.0))
        .child(
            div()
                .w(px(44.0))
                .flex_none()
                .text_right()
                .text_xs()
                .text_color(palette.muted)
                .child(line.line_no.to_string()),
        )
        .child(text_el)
        .into_any_element()
}

/// 由 `PureClash` 在复制后延迟调用，使用标准 `ClipboardItem` 写入系统剪贴板。
pub(super) fn write_clipboard(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice_tokens<'a>(
        line: &'a str,
        tokens: &[(Range<usize>, YamlTokenKind)],
    ) -> Vec<(&'a str, YamlTokenKind)> {
        tokens
            .iter()
            .map(|(range, kind)| (&line[range.clone()], *kind))
            .collect()
    }

    #[test]
    fn highlights_keys_values_comments_and_preserves_urls() {
        let yaml = "\
# Pure Clash runtime
mixed-port: 7890 # 本地端口
allow-lan: false
external-controller: 127.0.0.1:9090
url: https://example.com/sub#frag # trailing comment
proxies:
  - { name: \"🇭🇰 香港 01\", type: ss, port: 443, udp: true }
  - &anchor_node DIRECT
";
        let lines = highlight_yaml(yaml);
        assert_eq!(lines.len(), 8);

        assert_eq!(
            slice_tokens(&lines[0].raw, &lines[0].tokens),
            vec![("# Pure Clash runtime", YamlTokenKind::Comment)]
        );
        assert_eq!(
            slice_tokens(&lines[1].raw, &lines[1].tokens),
            vec![
                ("mixed-port", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
                ("7890", YamlTokenKind::Number),
                ("# 本地端口", YamlTokenKind::Comment),
            ]
        );
        assert_eq!(
            slice_tokens(&lines[2].raw, &lines[2].tokens),
            vec![
                ("allow-lan", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
                ("false", YamlTokenKind::Boolean),
            ]
        );
        assert_eq!(
            slice_tokens(&lines[3].raw, &lines[3].tokens),
            vec![
                ("external-controller", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
                ("127.0.0.1:9090", YamlTokenKind::String),
            ]
        );
        assert_eq!(
            slice_tokens(&lines[4].raw, &lines[4].tokens),
            vec![
                ("url", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
                ("https://example.com/sub#frag", YamlTokenKind::String),
                ("# trailing comment", YamlTokenKind::Comment),
            ]
        );
        assert_eq!(
            slice_tokens(&lines[5].raw, &lines[5].tokens),
            vec![
                ("proxies", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
            ]
        );

        let flow_line = &lines[6];
        assert!(tokens_valid(&flow_line.raw, &flow_line.tokens));
        let flow_pairs = slice_tokens(&flow_line.raw, &flow_line.tokens);
        assert!(flow_pairs.contains(&("name", YamlTokenKind::Key)));
        assert!(flow_pairs.contains(&("\"🇭🇰 香港 01\"", YamlTokenKind::String)));
        assert!(flow_pairs.contains(&("443", YamlTokenKind::Number)));
        assert!(flow_pairs.contains(&("true", YamlTokenKind::Boolean)));

        let anchor_tokens = slice_tokens(&lines[7].raw, &lines[7].tokens);
        assert_eq!(
            anchor_tokens,
            vec![
                ("-", YamlTokenKind::Punctuation),
                ("&anchor_node", YamlTokenKind::TagOrAnchor),
                ("DIRECT", YamlTokenKind::String),
            ]
        );
    }

    #[test]
    fn highlights_quoted_keys_and_cjk_comments_on_valid_boundaries() {
        let line = "  \"测试键\": '值 # 非注释' # 末尾注释";
        let tokens = tokenize_yaml_line(line);
        assert!(tokens_valid(line, &tokens));
        assert_eq!(
            slice_tokens(line, &tokens),
            vec![
                ("\"测试键\"", YamlTokenKind::Key),
                (":", YamlTokenKind::Punctuation),
                ("'值 # 非注释'", YamlTokenKind::String),
                ("# 末尾注释", YamlTokenKind::Comment),
            ]
        );
    }
}
