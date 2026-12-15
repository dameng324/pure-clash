//! 连接页：controller 实时连接列表、搜索过滤、列排序、暂停冻结、会话累计流量与关闭操作。

use std::cmp::Ordering;

use gpui::{
    Anchor, AnyElement, Context, Edges, MouseButton, SharedString, Styled, Window, anchored,
    deferred, div, point, px,
};
use rust_i18n::t;

use super::overview::integration_error_banner;
use super::*;
use crate::assets::{
    ICON_CHEVRON_DOWN, ICON_EYE, ICON_MESSAGE, ICON_SEARCH, ICON_SQUARE_CHECK, ICON_WINDOW_CLOSE,
};
use crate::config::{ConnectionColumn, ConnectionColumns};
use crate::mihomo::controller::ConnectionItem;
use crate::theme::{FontWeightExt, Palette};

/// 连接表格的排序字段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ConnectionSortKey {
    /// 默认按内核返回列表的逆序（最新建立的连接优先）。
    #[default]
    Default,
    Process,
    Target,
    Chain,
    Rule,
    DownloadSpeed,
    UploadSpeed,
    Download,
    Upload,
}

pub(super) const fn sort_key_for_column(column: ConnectionColumn) -> ConnectionSortKey {
    match column {
        ConnectionColumn::Process => ConnectionSortKey::Process,
        ConnectionColumn::Target => ConnectionSortKey::Target,
        ConnectionColumn::Chain => ConnectionSortKey::Chain,
        ConnectionColumn::Rule => ConnectionSortKey::Rule,
        ConnectionColumn::DownloadSpeed => ConnectionSortKey::DownloadSpeed,
        ConnectionColumn::UploadSpeed => ConnectionSortKey::UploadSpeed,
        ConnectionColumn::Download => ConnectionSortKey::Download,
        ConnectionColumn::Upload => ConnectionSortKey::Upload,
    }
}

/// 排序方向。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SortDirection {
    Asc,
    #[default]
    Desc,
}

/// 传输层协议过滤。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ConnectionNetworkFilter {
    #[default]
    All,
    Tcp,
    Udp,
}

/// 切换列排序：首次点击数值列默认降序、文本列默认升序；再次点击反转方向；第三次回到默认序。
pub(super) fn toggle_sort(
    current_key: ConnectionSortKey,
    current_dir: SortDirection,
    clicked: ConnectionSortKey,
) -> (ConnectionSortKey, SortDirection) {
    if clicked == ConnectionSortKey::Default {
        return (ConnectionSortKey::Default, SortDirection::Desc);
    }
    let default_dir = match clicked {
        ConnectionSortKey::DownloadSpeed
        | ConnectionSortKey::UploadSpeed
        | ConnectionSortKey::Download
        | ConnectionSortKey::Upload => SortDirection::Desc,
        ConnectionSortKey::Default
        | ConnectionSortKey::Process
        | ConnectionSortKey::Target
        | ConnectionSortKey::Chain
        | ConnectionSortKey::Rule => SortDirection::Asc,
    };
    if current_key != clicked {
        (clicked, default_dir)
    } else if current_dir == default_dir {
        let flipped = match default_dir {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        };
        (clicked, flipped)
    } else {
        (ConnectionSortKey::Default, SortDirection::Desc)
    }
}

/// 按搜索词、协议类型和排序规则筛选并排序连接，保持同值项按最新建立序稳定排列。
pub(super) fn filter_and_sort_connections<'a>(
    connections: &'a [ConnectionItem],
    query: &str,
    network: ConnectionNetworkFilter,
    sort_key: ConnectionSortKey,
    sort_dir: SortDirection,
) -> Vec<&'a ConnectionItem> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .collect();

    let mut indexed: Vec<(usize, &'a ConnectionItem)> = connections
        .iter()
        .enumerate()
        .filter(|(_, item)| matches_network(item, network) && matches_tokens(item, &tokens))
        .collect();

    match sort_key {
        ConnectionSortKey::Default => {
            indexed.reverse();
        }
        ConnectionSortKey::Process => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let pa = a.metadata.process.trim();
                let pb = b.metadata.process.trim();
                // 无论升序还是降序，无进程名条目都沉到非空条目之后，便于定位已知进程。
                let cmp = match (pa.is_empty(), pb.is_empty()) {
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (true, true) => Ordering::Equal,
                    (false, false) => apply_dir(cmp_ascii_fold(pa, pb), sort_dir),
                };
                cmp.then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::Target => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(cmp_ascii_fold(&a.target(), &b.target()), sort_dir);
                cmp.then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::Chain => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(cmp_ascii_fold(a.chain(), b.chain()), sort_dir);
                cmp.then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::Rule => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(cmp_ascii_fold(&a.rule_label(), &b.rule_label()), sort_dir);
                cmp.then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::DownloadSpeed => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(a.download_speed.cmp(&b.download_speed), sort_dir);
                cmp.then_with(|| apply_dir(a.upload_speed.cmp(&b.upload_speed), sort_dir))
                    .then_with(|| apply_dir(a.download.cmp(&b.download), sort_dir))
                    .then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::UploadSpeed => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(a.upload_speed.cmp(&b.upload_speed), sort_dir);
                cmp.then_with(|| apply_dir(a.download_speed.cmp(&b.download_speed), sort_dir))
                    .then_with(|| apply_dir(a.upload.cmp(&b.upload), sort_dir))
                    .then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::Download => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(a.download.cmp(&b.download), sort_dir);
                cmp.then_with(|| apply_dir(a.upload.cmp(&b.upload), sort_dir))
                    .then_with(|| idx_b.cmp(idx_a))
            });
        }
        ConnectionSortKey::Upload => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                let cmp = apply_dir(a.upload.cmp(&b.upload), sort_dir);
                cmp.then_with(|| apply_dir(a.download.cmp(&b.download), sort_dir))
                    .then_with(|| idx_b.cmp(idx_a))
            });
        }
    }

    indexed.into_iter().map(|(_, item)| item).collect()
}

fn matches_network(item: &ConnectionItem, network: ConnectionNetworkFilter) -> bool {
    match network {
        ConnectionNetworkFilter::All => true,
        ConnectionNetworkFilter::Tcp => item.metadata.network.eq_ignore_ascii_case("tcp"),
        ConnectionNetworkFilter::Udp => item.metadata.network.eq_ignore_ascii_case("udp"),
    }
}

fn matches_tokens(item: &ConnectionItem, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let target = item.target().to_lowercase();
    let process = item.metadata.process.to_lowercase();
    let rule = item.rule_label().to_lowercase();
    let network = item.metadata.network.to_lowercase();
    let conn_type = item.metadata.conn_type.to_lowercase();
    let chains = if item.chains.is_empty() {
        "direct".to_owned()
    } else {
        item.chains.join(" ").to_lowercase()
    };

    tokens.iter().all(|token| {
        process.contains(token)
            || target.contains(token)
            || chains.contains(token)
            || rule.contains(token)
            || network.contains(token)
            || conn_type.contains(token)
    })
}

fn cmp_ascii_fold(a: &str, b: &str) -> Ordering {
    let a_lower = a.to_lowercase();
    let b_lower = b.to_lowercase();
    a_lower.cmp(&b_lower).then_with(|| a.cmp(b))
}

fn apply_dir(ordering: Ordering, dir: SortDirection) -> Ordering {
    match dir {
        SortDirection::Asc => ordering,
        SortDirection::Desc => ordering.reverse(),
    }
}

/// 单元格长文本悬浮提示（目标地址、规则详情）。
struct ConnectionTooltip {
    text: SharedString,
    palette: Palette,
}

impl Render for ConnectionTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        crate::platform::apply_ui_font(
            div()
                .max_w(px(480.0))
                .px_3()
                .py_2()
                .rounded_sm()
                .bg(self.palette.surface)
                .border_1()
                .border_color(self.palette.border)
                .shadow_md()
                .text_xs()
                .text_color(self.palette.text)
                .whitespace_normal()
                .child(self.text.clone()),
        )
    }
}

fn connection_tooltip(
    text: String,
    palette: Palette,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = SharedString::from(text);
    move |_, cx| {
        cx.new(|_| ConnectionTooltip {
            text: text.clone(),
            palette,
        })
        .into()
    }
}

pub(super) fn render_connections(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let source = if app.connections_paused {
        &app.connections_paused_snapshot
    } else {
        &app.connections
    };
    let query = app.connections_search.read(cx).content().trim().to_owned();
    let filtered = filter_and_sort_connections(
        source,
        &query,
        app.connections_network_filter,
        app.connections_sort_key,
        app.connections_sort_dir,
    );
    let total_count = source.len();
    let matched_count = filtered.len();
    let has_filter =
        !query.is_empty() || app.connections_network_filter != ConnectionNetworkFilter::All;

    let columns = app.config.connection_columns;
    div()
        .p_6()
        .when_some(app.integration_error.as_ref(), |page, error| {
            page.child(integration_error_banner(error, palette))
        })
        .child(
            div()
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
                            tr("connections.title"),
                            tr("connections.detail"),
                            ICON_MESSAGE,
                            palette,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().text_xs().text_color(palette.muted).child(
                                    SharedString::from(format!(
                                        "{} ↓ {} · ↑ {}",
                                        tr("connections.total"),
                                        format_bytes(app.download_total),
                                        format_bytes(app.upload_total),
                                    )),
                                ))
                                .child(pause_toggle_button(app, palette, cx))
                                .child(close_all_button(app, total_count, palette, cx)),
                        ),
                )
                .child(connections_toolbar(
                    app,
                    &query,
                    total_count,
                    matched_count,
                    has_filter,
                    palette,
                    cx,
                ))
                .child(connections_header(app, palette, cx))
                .children(if source.is_empty() {
                    vec![connections_empty(app, palette)]
                } else if filtered.is_empty() {
                    vec![connections_no_matches(palette, cx)]
                } else {
                    let mut rows: Vec<AnyElement> = filtered
                        .iter()
                        .take(CONNECTIONS_RENDER_LIMIT)
                        .map(|connection| connection_row(connection, columns, palette, cx))
                        .collect();
                    let remaining = filtered.len() - rows.len();
                    if remaining > 0 {
                        rows.push(
                            div()
                                .h(px(36.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(palette.muted)
                                .child(
                                    t!("connections.more", count = remaining.to_string())
                                        .into_owned(),
                                )
                                .into_any_element(),
                        );
                    }
                    rows
                }),
        )
        .into_any_element()
}

fn pause_toggle_button(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let available = app.mihomo_running();
    let paused = app.connections_paused;
    div()
        .id("connections-pause-toggle")
        .px_3()
        .h(px(28.0))
        .rounded_sm()
        .flex()
        .items_center()
        .map(|button| {
            if available {
                button.cursor_pointer()
            } else {
                button.opacity(0.5)
            }
        })
        .bg(if paused {
            palette.accent_soft
        } else {
            palette.surface_alt
        })
        .border_1()
        .border_color(if paused {
            palette.accent
        } else {
            palette.border
        })
        .text_xs()
        .font_medium()
        .text_color(if paused {
            palette.accent
        } else {
            palette.muted
        })
        .child(if paused {
            tr("connections.resume")
        } else {
            tr("connections.pause")
        })
        .on_click(cx.listener(|this, _, _, cx| {
            if this.mihomo_running() {
                this.toggle_connections_pause(cx);
            }
        }))
        .into_any_element()
}

fn close_all_button(
    app: &PureClash,
    total_count: usize,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let available = app.mihomo_running() && total_count > 0;
    div()
        .id("connections-close-all")
        .px_3()
        .h(px(28.0))
        .rounded_sm()
        .flex()
        .items_center()
        .map(|button| {
            if available {
                button.cursor_pointer()
            } else {
                button.opacity(0.5)
            }
        })
        .bg(palette.surface_alt)
        .border_1()
        .border_color(palette.border)
        .text_xs()
        .text_color(palette.muted)
        .child(tr("connections.close_all"))
        .on_click(cx.listener(|this, _, _, cx| {
            let has_items = !this.connections.is_empty()
                || (this.connections_paused && !this.connections_paused_snapshot.is_empty());
            if this.mihomo_running() && has_items {
                this.close_all_connections(cx);
            }
        }))
        .into_any_element()
}

fn connections_toolbar(
    app: &PureClash,
    query: &str,
    total_count: usize,
    matched_count: usize,
    has_filter: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let count_text = if has_filter {
        t!(
            "connections.count_filtered",
            matched = matched_count.to_string(),
            total = total_count.to_string()
        )
        .into_owned()
    } else {
        t!("connections.count_total", count = total_count.to_string()).into_owned()
    };

    div()
        .mt_4()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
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
                        .child(app.connections_search.clone()),
                )
                .when(!query.is_empty(), |box_el| {
                    box_el.child(
                        div()
                            .id("connections-search-clear")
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
                                this.clear_connections_search(cx);
                            })),
                    )
                }),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .p_0p5()
                .rounded_sm()
                .bg(palette.surface_alt)
                .border_1()
                .border_color(palette.border)
                .child(network_filter_chip(
                    "connections-filter-all",
                    ConnectionNetworkFilter::All,
                    tr("connections.filter_all"),
                    app.connections_network_filter,
                    palette,
                    cx,
                ))
                .child(network_filter_chip(
                    "connections-filter-tcp",
                    ConnectionNetworkFilter::Tcp,
                    tr("connections.filter_tcp"),
                    app.connections_network_filter,
                    palette,
                    cx,
                ))
                .child(network_filter_chip(
                    "connections-filter-udp",
                    ConnectionNetworkFilter::Udp,
                    tr("connections.filter_udp"),
                    app.connections_network_filter,
                    palette,
                    cx,
                )),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(palette.muted)
                .child(SharedString::from(count_text))
                .when(app.connections_paused, |row| {
                    row.child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(palette.accent_soft)
                            .text_color(palette.accent)
                            .text_size(px(10.0))
                            .font_medium()
                            .child(tr("connections.paused_badge")),
                    )
                }),
        )
        .child(connections_columns_dropdown(app, palette, cx))
        .into_any_element()
}

fn column_label(column: ConnectionColumn) -> SharedString {
    match column {
        ConnectionColumn::Process => tr("connections.process"),
        ConnectionColumn::Target => tr("connections.target"),
        ConnectionColumn::Chain => tr("connections.chain"),
        ConnectionColumn::Rule => tr("connections.rule"),
        ConnectionColumn::DownloadSpeed => tr("connections.download_speed"),
        ConnectionColumn::UploadSpeed => tr("connections.upload_speed"),
        ConnectionColumn::Download => tr("connections.download"),
        ConnectionColumn::Upload => tr("connections.upload"),
    }
}

fn connections_columns_dropdown(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let open = app.connections_columns_dropdown_open;
    let columns = app.config.connection_columns;
    let visible_count = columns.visible_count();
    let total_count = ConnectionColumn::ALL.len();
    let button_label = if columns.is_all_visible() {
        tr("connections.columns")
    } else {
        SharedString::from(
            t!(
                "connections.columns_count",
                visible = visible_count.to_string(),
                total = total_count.to_string()
            )
            .into_owned(),
        )
    };

    let mut menu_panel = div()
        .id("connections-columns-menu")
        .occlude()
        .w(px(196.0))
        .p_1()
        .rounded_md()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .shadow_md()
        .flex()
        .flex_col()
        .gap_0p5()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.close_connections_columns_dropdown(cx);
        }))
        .child(
            div()
                .px_2()
                .py_1()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(
                    div()
                        .text_color(palette.muted)
                        .font_medium()
                        .child(tr("connections.columns_menu_title")),
                )
                .when(!columns.is_all_visible(), |header| {
                    header.child(
                        div()
                            .id("connections-columns-reset")
                            .px_1()
                            .rounded_sm()
                            .cursor_pointer()
                            .text_color(palette.accent)
                            .hover(|style| style.bg(palette.accent_soft))
                            .child(tr("connections.columns_reset"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reset_connection_columns(cx);
                            })),
                    )
                }),
        );

    for (idx, col) in ConnectionColumn::ALL.into_iter().enumerate() {
        let visible = columns.is_visible(col);
        let locked_last = visible && visible_count <= 1;
        menu_panel = menu_panel.child(
            div()
                .id(("connections-column-toggle", idx))
                .h(px(28.0))
                .px_2()
                .rounded_sm()
                .flex()
                .items_center()
                .gap_2()
                .text_xs()
                .map(|row| {
                    if locked_last {
                        row.opacity(0.5)
                    } else {
                        row.cursor_pointer()
                            .hover(|style| style.bg(palette.surface_alt))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_connection_column(col, cx);
                            }))
                    }
                })
                .child(if visible {
                    icon(ICON_SQUARE_CHECK, palette.accent, 14.0)
                } else {
                    div()
                        .size(px(14.0))
                        .rounded_sm()
                        .border_1()
                        .border_color(palette.border)
                        .into_any_element()
                })
                .child(
                    div()
                        .text_color(if visible { palette.text } else { palette.muted })
                        .when(visible, |el| el.font_medium())
                        .child(column_label(col)),
                ),
        );
    }

    div()
        .relative()
        .flex_shrink_0()
        .child(
            div()
                .id("connections-columns-trigger")
                .h(px(32.0))
                .px_2p5()
                .rounded_sm()
                .bg(palette.surface_alt)
                .border_1()
                .border_color(if open { palette.accent } else { palette.border })
                .hover(|style| style.bg(palette.accent_soft))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1p5()
                .text_xs()
                .font_medium()
                .text_color(if open || !columns.is_all_visible() {
                    palette.accent
                } else {
                    palette.text
                })
                // 展开时交给菜单面板的 on_mouse_down_out 关闭，避免同一点击先关后开。
                .when(!open, |btn| {
                    btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.open_connections_columns_dropdown(cx);
                        }),
                    )
                })
                .child(icon(
                    ICON_EYE,
                    if open || !columns.is_all_visible() {
                        palette.accent
                    } else {
                        palette.muted
                    },
                    13.0,
                ))
                .child(button_label)
                .child(icon(ICON_CHEVRON_DOWN, palette.muted, 12.0)),
        )
        .when(open, |container| {
            container.child(
                div().absolute().top_full().right_0().child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .offset(point(px(0.0), px(4.0)))
                            .snap_to_window_with_margin(Edges::all(px(8.0)))
                            .child(menu_panel),
                    )
                    .with_priority(1),
                ),
            )
        })
        .into_any_element()
}

fn network_filter_chip(
    id: &'static str,
    filter: ConnectionNetworkFilter,
    label: SharedString,
    current: ConnectionNetworkFilter,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = filter == current;
    div()
        .id(id)
        .h(px(26.0))
        .px_2p5()
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_xs()
        .font_medium()
        .bg(if active {
            palette.surface
        } else {
            palette.surface_alt
        })
        .text_color(if active {
            palette.accent
        } else {
            palette.muted
        })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_connections_network_filter(filter, cx);
        }))
        .into_any_element()
}

fn connections_header(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let columns = app.config.connection_columns;
    div()
        .mt_3()
        .flex()
        .items_center()
        .gap_2()
        .px_2p5()
        .h(px(34.0))
        .bg(palette.surface_alt)
        .text_xs()
        .when(columns.process, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-process",
                    tr("connections.process"),
                    ConnectionSortKey::Process,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(90.0)),
            )
        })
        .when(columns.target, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-target",
                    tr("connections.target"),
                    ConnectionSortKey::Target,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .flex_1()
                .min_w_0(),
            )
        })
        .when(columns.chain, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-chain",
                    tr("connections.chain"),
                    ConnectionSortKey::Chain,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(72.0)),
            )
        })
        .when(columns.rule, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-rule",
                    tr("connections.rule"),
                    ConnectionSortKey::Rule,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(90.0)),
            )
        })
        .when(columns.download_speed, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-download-speed",
                    tr("connections.download_speed"),
                    ConnectionSortKey::DownloadSpeed,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(78.0)),
            )
        })
        .when(columns.upload_speed, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-upload-speed",
                    tr("connections.upload_speed"),
                    ConnectionSortKey::UploadSpeed,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(78.0)),
            )
        })
        .when(columns.download, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-download",
                    tr("connections.download"),
                    ConnectionSortKey::Download,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(68.0)),
            )
        })
        .when(columns.upload, |row| {
            row.child(
                sortable_header_cell(
                    "connections-sort-upload",
                    tr("connections.upload"),
                    ConnectionSortKey::Upload,
                    app.connections_sort_key,
                    app.connections_sort_dir,
                    palette,
                    cx,
                )
                .w(px(68.0)),
            )
        })
        .when(!columns.target, |row| row.child(div().flex_1()))
        .child(div().w(px(28.0)))
        .into_any_element()
}

fn sortable_header_cell(
    id: &'static str,
    label: SharedString,
    key: ConnectionSortKey,
    active_key: ConnectionSortKey,
    active_dir: SortDirection,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> gpui::Stateful<gpui::Div> {
    let active = key == active_key;
    let display = if active {
        let arrow = match active_dir {
            SortDirection::Asc => "↑",
            SortDirection::Desc => "↓",
        };
        SharedString::from(format!("{label} {arrow}"))
    } else {
        label
    };
    div()
        .id(id)
        .h(px(26.0))
        .flex()
        .items_center()
        .rounded_sm()
        .cursor_pointer()
        .text_color(if active {
            palette.accent
        } else {
            palette.muted
        })
        .when(active, |el| el.font_medium())
        .hover(|style| style.text_color(palette.text))
        .child(div().truncate().child(display))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.toggle_connections_sort(key, cx);
        }))
}

/// 内核未运行或暂无连接时的引导空态。
fn connections_empty(app: &PureClash, palette: Palette) -> AnyElement {
    div()
        .py(px(36.0))
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(palette.text)
                .child(if app.mihomo_running() {
                    tr("connections.empty")
                } else {
                    tr("connections.empty_no_core")
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(tr("connections.empty_hint")),
        )
        .into_any_element()
}

/// 当前有连接但全部被搜索或协议筛选条件过滤时的引导状态。
fn connections_no_matches(palette: Palette, cx: &mut Context<PureClash>) -> AnyElement {
    div()
        .py(px(36.0))
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(palette.text)
                .child(tr("connections.no_matches")),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(tr("connections.no_matches_hint")),
        )
        .child(
            div()
                .id("connections-clear-filters")
                .mt_1()
                .px_3()
                .h(px(28.0))
                .rounded_sm()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(palette.surface_alt)
                .border_1()
                .border_color(palette.border)
                .text_xs()
                .text_color(palette.accent)
                .child(tr("connections.clear_filters"))
                .on_click(cx.listener(|this, _, _, cx| this.clear_connections_filters(cx))),
        )
        .into_any_element()
}

pub(super) fn connection_row(
    connection: &ConnectionItem,
    columns: ConnectionColumns,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let has_process = !connection.metadata.process.is_empty();
    let process = if has_process {
        connection.metadata.process.clone()
    } else {
        "—".to_owned()
    };
    let target = connection.target();
    let chain = connection.chain().to_owned();
    let rule = connection.rule_label();
    div()
        .min_h(px(52.0))
        .px_2p5()
        .flex()
        .items_center()
        .gap_2()
        .border_b_1()
        .border_color(palette.border)
        .hover(|style| style.bg(palette.surface_alt))
        .text_xs()
        .when(columns.process, |row| {
            row.child(
                div()
                    .id(SharedString::from(format!(
                        "connection-process-{}",
                        connection.id
                    )))
                    .w(px(90.0))
                    .text_color(palette.text)
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .when(has_process, |cell| {
                        cell.tooltip(connection_tooltip(process.clone(), palette))
                    })
                    .child(process),
            )
        })
        .when(columns.target, |row| {
            row.child(
                div()
                    .id(SharedString::from(format!(
                        "connection-target-{}",
                        connection.id
                    )))
                    .flex_1()
                    .min_w_0()
                    .text_color(palette.text)
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .tooltip(connection_tooltip(target.clone(), palette))
                    .child(SharedString::from(target)),
            )
        })
        .when(columns.chain, |row| {
            row.child(
                div()
                    .id(SharedString::from(format!(
                        "connection-chain-{}",
                        connection.id
                    )))
                    .w(px(72.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .tooltip(connection_tooltip(chain.clone(), palette))
                    .child(SharedString::from(chain)),
            )
        })
        .when(columns.rule, |row| {
            row.child(
                div()
                    .id(SharedString::from(format!(
                        "connection-rule-{}",
                        connection.id
                    )))
                    .w(px(90.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .tooltip(connection_tooltip(rule.clone(), palette))
                    .child(SharedString::from(rule)),
            )
        })
        .when(columns.download_speed, |row| {
            row.child(
                div()
                    .w(px(78.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .child(SharedString::from(format_speed(connection.download_speed))),
            )
        })
        .when(columns.upload_speed, |row| {
            row.child(
                div()
                    .w(px(78.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .child(SharedString::from(format_speed(connection.upload_speed))),
            )
        })
        .when(columns.download, |row| {
            row.child(
                div()
                    .w(px(68.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .child(SharedString::from(format_bytes(connection.download))),
            )
        })
        .when(columns.upload, |row| {
            row.child(
                div()
                    .w(px(68.0))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(palette.muted)
                    .child(SharedString::from(format_bytes(connection.upload))),
            )
        })
        .when(!columns.target, |row| row.child(div().flex_1()))
        .child({
            let id = connection.id.clone();
            div()
                .id(SharedString::from(format!(
                    "connection-close-{}",
                    connection.id
                )))
                .w(px(28.0))
                .flex()
                .justify_center()
                .cursor_pointer()
                .child(icon(ICON_WINDOW_CLOSE, palette.muted, 13.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_connection(id.clone(), cx);
                }))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mihomo::controller::ConnectionMetadata;

    fn sample_connection(
        id: &str,
        process: &str,
        host: &str,
        network: &str,
        chain: &str,
        rule: &str,
        download: u64,
        upload: u64,
    ) -> ConnectionItem {
        ConnectionItem {
            id: id.to_owned(),
            upload,
            download,
            chains: if chain.is_empty() {
                Vec::new()
            } else {
                vec![chain.to_owned()]
            },
            rule: rule.to_owned(),
            rule_payload: String::new(),
            metadata: ConnectionMetadata {
                network: network.to_owned(),
                conn_type: "HTTPS".to_owned(),
                host: host.to_owned(),
                destination_ip: String::new(),
                destination_port: "443".to_owned(),
                process: process.to_owned(),
            },
            download_speed: 0,
            upload_speed: 0,
        }
    }

    #[test]
    fn toggle_sort_cycles_default_directions_and_resets() {
        // 数值列首次降序 -> 升序 -> 回到默认序。
        let (k, d) = toggle_sort(
            ConnectionSortKey::Default,
            SortDirection::Desc,
            ConnectionSortKey::Download,
        );
        assert_eq!((k, d), (ConnectionSortKey::Download, SortDirection::Desc));
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::Download);
        assert_eq!((k, d), (ConnectionSortKey::Download, SortDirection::Asc));
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::Download);
        assert_eq!((k, d), (ConnectionSortKey::Default, SortDirection::Desc));

        let (k, d) = toggle_sort(
            ConnectionSortKey::Default,
            SortDirection::Desc,
            ConnectionSortKey::DownloadSpeed,
        );
        assert_eq!(
            (k, d),
            (ConnectionSortKey::DownloadSpeed, SortDirection::Desc)
        );
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::DownloadSpeed);
        assert_eq!(
            (k, d),
            (ConnectionSortKey::DownloadSpeed, SortDirection::Asc)
        );
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::DownloadSpeed);
        assert_eq!((k, d), (ConnectionSortKey::Default, SortDirection::Desc));

        // 文本列首次升序 -> 降序 -> 回到默认序。
        let (k, d) = toggle_sort(
            ConnectionSortKey::Default,
            SortDirection::Desc,
            ConnectionSortKey::Process,
        );
        assert_eq!((k, d), (ConnectionSortKey::Process, SortDirection::Asc));
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::Process);
        assert_eq!((k, d), (ConnectionSortKey::Process, SortDirection::Desc));
        let (k, d) = toggle_sort(k, d, ConnectionSortKey::Process);
        assert_eq!((k, d), (ConnectionSortKey::Default, SortDirection::Desc));
    }

    #[test]
    fn filter_handles_multi_term_search_and_network() {
        let items = vec![
            sample_connection(
                "1",
                "chrome.exe",
                "api.github.com",
                "tcp",
                "Proxy-HK",
                "Match",
                500,
                100,
            ),
            sample_connection(
                "2",
                "curl.exe",
                "dns.google",
                "udp",
                "DIRECT",
                "DomainSuffix",
                200,
                50,
            ),
            sample_connection("3", "", "example.org", "tcp", "Proxy-JP", "GeoIP", 900, 300),
        ];

        // 多关键词 AND 匹配（忽略大小写，可跨进程/目标/链路字段命中）。
        let matched = filter_and_sort_connections(
            &items,
            "GITHUB proxy-hk",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Default,
            SortDirection::Desc,
        );
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "1");

        // 仅 UDP 过滤。
        let udp_only = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::Udp,
            ConnectionSortKey::Default,
            SortDirection::Desc,
        );
        assert_eq!(udp_only.len(), 1);
        assert_eq!(udp_only[0].id, "2");

        // 默认排序保留建立时间的逆序（最新在前）。
        let default_order = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Default,
            SortDirection::Desc,
        );
        let ids: Vec<&str> = default_order.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["3", "2", "1"]);
    }

    #[test]
    fn sorting_covers_numeric_and_text_columns_with_empty_process_last() {
        let items = vec![
            sample_connection("1", "", "zeta.com", "tcp", "JP", "RuleB", 300, 10),
            sample_connection("2", "curl", "alpha.com", "tcp", "HK", "RuleA", 900, 50),
            sample_connection("3", "aria2", "beta.com", "udp", "SG", "RuleC", 100, 80),
        ];

        let by_download_desc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Download,
            SortDirection::Desc,
        );
        assert_eq!(
            by_download_desc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "1", "3"]
        );

        let by_upload_asc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Upload,
            SortDirection::Asc,
        );
        assert_eq!(
            by_upload_asc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["1", "2", "3"]
        );

        // 进程升序与降序均将空进程名放在最后。
        let by_process_asc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Process,
            SortDirection::Asc,
        );
        assert_eq!(
            by_process_asc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["3", "2", "1"]
        );

        let by_process_desc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Process,
            SortDirection::Desc,
        );
        assert_eq!(
            by_process_desc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "3", "1"]
        );

        let by_target_asc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::Target,
            SortDirection::Asc,
        );
        assert_eq!(
            by_target_asc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "3", "1"]
        );
    }

    #[test]
    fn sorting_supports_download_and_upload_speeds() {
        let mut a = sample_connection("1", "curl", "a.com", "tcp", "HK", "Match", 1000, 100);
        a.download_speed = 500;
        a.upload_speed = 1200;
        let mut b = sample_connection("2", "curl", "b.com", "tcp", "HK", "Match", 500, 200);
        b.download_speed = 2000;
        b.upload_speed = 300;
        let mut c = sample_connection("3", "curl", "c.com", "tcp", "HK", "Match", 900, 300);
        c.download_speed = 100;
        c.upload_speed = 900;
        let items = vec![a, b, c];

        let by_dl_speed_desc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::DownloadSpeed,
            SortDirection::Desc,
        );
        assert_eq!(
            by_dl_speed_desc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "1", "3"]
        );

        let by_ul_speed_asc = filter_and_sort_connections(
            &items,
            "",
            ConnectionNetworkFilter::All,
            ConnectionSortKey::UploadSpeed,
            SortDirection::Asc,
        );
        assert_eq!(
            by_ul_speed_asc
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "3", "1"]
        );
    }
}
