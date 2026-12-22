//! 代理页：紧凑运行模式切换、策略分组列表（超过 3 组时切换为侧边标签页）与节点选择。

use gpui::{AnyElement, Context, SharedString, Styled, div, px, relative};
use rust_i18n::t;

use super::*;
use crate::assets::{ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_CIRCLE_CHECK, ICON_GIT_BRANCH};
use crate::mihomo::controller::{GroupSnapshot, NodeSnapshot};
use crate::theme::{FontWeightExt, Palette};

/// 节点全名及标签提示独立于卡片布局，避免完整文本撑宽网格或标签栏。
struct ProxyTextTooltip {
    /// 原始完整文本，不使用界面中的省略文本。
    text: SharedString,
    /// 与触发提示的页面保持一致的主题配色。
    palette: Palette,
}

impl Render for ProxyTextTooltip {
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
                .text_sm()
                .text_color(self.palette.text)
                // 提示允许换行且不截断，让超长名称也能完整阅读。
                .whitespace_normal()
                .child(self.text.clone()),
        )
    }
}

/// 由 GPUI 管理悬浮延迟和关闭时机，仅在实际显示提示时创建实体。
fn proxy_text_tooltip(
    text: impl Into<SharedString>,
    palette: Palette,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| {
        cx.new(|_| ProxyTextTooltip {
            text: text.clone(),
            palette,
        })
        .into()
    }
}

fn group_kind_label(group: &GroupSnapshot) -> &'static str {
    if group.selectable {
        "proxy.kind_selector"
    } else {
        "proxy.kind_auto"
    }
}

pub(super) fn group_auto_expanded(groups: &[GroupSnapshot], name: &str) -> bool {
    let mut budget = PROXY_AUTO_EXPAND_NODE_BUDGET;
    for group in groups {
        if group.nodes.len() > PROXY_AUTO_COLLAPSE_NODES {
            if group.name == name {
                return false;
            }
            continue;
        }
        if group.name == name {
            return group.nodes.len() <= budget;
        }
        budget = budget.saturating_sub(group.nodes.len());
    }
    false
}

/// 代理组数量超过阈值（3 组）时改用侧边标签页展示，避免长列表频繁滚动。
pub(super) fn use_side_tabs(group_count: usize) -> bool {
    group_count > PROXY_SIDE_TAB_THRESHOLD
}

/// 解析侧边标签页当前应展示的代理组下标；已选中名称失效时回退至首组。
fn active_proxy_group_index(groups: &[GroupSnapshot], selected: Option<&str>) -> Option<usize> {
    if groups.is_empty() {
        return None;
    }
    selected
        .and_then(|name| groups.iter().position(|group| group.name == name))
        .or(Some(0))
}

/// 侧边标签栏固定宽度（逻辑像素）。
const PROXY_SIDE_TAB_WIDTH: f32 = 252.0;
/// 节点卡片自适应宽度上下限与网格间距（逻辑像素），防止大屏/全屏下拉伸过宽或窄屏下挤压。
const NODE_CARD_MIN_WIDTH: f32 = 220.0;
const NODE_CARD_MAX_WIDTH: f32 = 300.0;
const NODE_GRID_GAP: f32 = 8.0;
/// 代理页左右外边距（p_6 = 24 * 2）、两栏间距（gap_4）、详情区与面板水平内边距及边框。
const PROXY_PAGE_PAD_H: f32 = 48.0;
const PROXY_SIDE_TAB_GAP: f32 = 16.0;
const PROXY_DETAIL_PAD_H: f32 = 36.0; // pl_4 (16) + pr_5 (20)
const PROXY_PANEL_PAD_H: f32 = 32.0; // p_4 (16 * 2)
const PROXY_CARD_BORDER_H: f32 = 2.0;

/// 根据可用网格宽度和卡片上下限计算每行列数，保证卡片既不过窄也不过宽。
fn compute_node_grid_columns(available_width: f32) -> u16 {
    if available_width <= 0.0 {
        return 1;
    }
    let cols_for_max =
        ((available_width + NODE_GRID_GAP) / (NODE_CARD_MAX_WIDTH + NODE_GRID_GAP)).ceil();
    let max_cols_for_min =
        ((available_width + NODE_GRID_GAP) / (NODE_CARD_MIN_WIDTH + NODE_GRID_GAP)).floor();
    cols_for_max
        .min(max_cols_for_min.max(1.0))
        .max(1.0)
        .min(u16::MAX as f32) as u16
}

fn node_grid_columns(viewport_width: f32, side_tabs: bool) -> u16 {
    let overhead = if side_tabs {
        super::sidebar::SIDEBAR_WIDTH
            + PROXY_PAGE_PAD_H
            + PROXY_SIDE_TAB_WIDTH
            + PROXY_SIDE_TAB_GAP
            + PROXY_DETAIL_PAD_H
            + PROXY_CARD_BORDER_H
    } else {
        super::sidebar::SIDEBAR_WIDTH + PROXY_PAGE_PAD_H + PROXY_PANEL_PAD_H + PROXY_CARD_BORDER_H
    };
    compute_node_grid_columns(viewport_width - overhead)
}

pub(super) fn render_proxies(
    app: &PureClash,
    palette: Palette,
    window: &Window,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    // 配置更新与模式切换共用互斥，避免热重载把新模式覆盖回旧值。
    let mode_available = app.mihomo_running() && !app.profile_actions_locked();
    let side_tabs = app.proxies_uses_side_tabs();
    let columns = node_grid_columns(f32::from(window.viewport_size().width), side_tabs);
    div()
        .p_6()
        .when(side_tabs, |page| page.flex_1().min_h_0().flex().flex_col())
        .when_some(app.proxy_error.as_ref(), |page, error| {
            page.child(
                div()
                    .flex_none()
                    .child(super::overview::integration_error_banner(error, palette)),
            )
        })
        .child(
            div()
                .flex_none()
                .child(render_mode_card(app, mode_available, palette, cx)),
        )
        .child(if app.groups.is_empty() {
            // 内核未运行或尚未拉到分组时展示引导空态。
            empty_groups_hint(app.proxies_loading, palette)
        } else if app.mode == ProxyMode::Direct {
            // 直连模式不经过任何代理节点，分组列表没有操作意义，展示提示。
            direct_mode_hint(palette)
        } else if side_tabs {
            render_side_tab_groups(app, columns, palette, cx)
        } else {
            div()
                .mt_4()
                .flex()
                .flex_col()
                .gap_4()
                .children(app.groups.iter().enumerate().map(|(index, group)| {
                    let expanded = app.group_expanded(group);
                    let rendered = app.group_rendered_count(group);
                    proxy_group_panel(index, group, expanded, rendered, columns, app, palette, cx)
                }))
                .into_any_element()
        })
        .into_any_element()
}

/// 紧凑单行运行模式卡片：左侧标题说明，右侧依次放置排序、刷新和三段式模式标签页。
fn render_mode_card(
    app: &PureClash,
    mode_available: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    div()
        .px_4()
        .py_3()
        .rounded_md()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size_8()
                                .flex_none()
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(palette.accent_soft)
                                .child(icon(ICON_GIT_BRANCH, palette.accent, 16.0)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .truncate()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(palette.text)
                                        .child(tr("proxy.mode_title")),
                                )
                                .child(
                                    div()
                                        .mt_0p5()
                                        .truncate()
                                        .text_xs()
                                        .text_color(palette.muted)
                                        .child(tr("proxy.mode_detail")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("proxies-sort")
                                .px_2p5()
                                .h(px(32.0))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .bg(if app.node_sort_by_delay {
                                    palette.accent_soft
                                } else {
                                    palette.surface_alt
                                })
                                .border_1()
                                .border_color(if app.node_sort_by_delay {
                                    palette.accent
                                } else {
                                    palette.border
                                })
                                .text_xs()
                                .text_color(if app.node_sort_by_delay {
                                    palette.accent
                                } else {
                                    palette.muted
                                })
                                .child(tr(if app.node_sort_by_delay {
                                    "proxy.sort_delay"
                                } else {
                                    "proxy.sort_default"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    // 只切换展示方式，保留分组展开状态、已加载数量和当前选择。
                                    this.node_sort_by_delay = !this.node_sort_by_delay;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("proxies-refresh")
                                .px_2p5()
                                .h(px(32.0))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .map(|button| {
                                    if mode_available {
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
                                .child(tr("proxy.refresh"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.mihomo_running() && !this.profile_actions_locked() {
                                        this.proxy_error = None;
                                        this.fetch_runtime_state(cx);
                                    }
                                })),
                        )
                        .child(
                            div()
                                .mx_0p5()
                                .h_4()
                                .border_l_1()
                                .border_color(palette.border),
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
                                .opacity(if mode_available { 1.0 } else { 0.5 })
                                .children(
                                    [ProxyMode::Rule, ProxyMode::Global, ProxyMode::Direct]
                                        .into_iter()
                                        .map(|mode| {
                                            mode_tab(mode, app, mode_available, palette, cx)
                                        }),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

fn empty_groups_hint(loading: bool, palette: Palette) -> AnyElement {
    div()
        .mt_4()
        .p_8()
        .rounded_md()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(div().text_sm().text_color(palette.text).child(if loading {
            tr("proxy.loading")
        } else {
            tr("proxy.empty_title")
        }))
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(tr("proxy.empty_detail")),
        )
        .into_any_element()
}

/// 直连模式提示卡：该模式下请求不经过代理节点，无需选择分组。
fn direct_mode_hint(palette: Palette) -> AnyElement {
    div()
        .mt_4()
        .p_8()
        .rounded_md()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .text_sm()
                .text_color(palette.text)
                .child(tr("proxy.direct_title")),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(tr("proxy.direct_detail")),
        )
        .into_any_element()
}

fn mode_tab(
    mode: ProxyMode,
    app: &PureClash,
    available: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = mode == app.mode;
    let id = match mode {
        ProxyMode::Rule => "proxy-mode-rule",
        ProxyMode::Global => "proxy-mode-global",
        ProxyMode::Direct => "proxy-mode-direct",
    };
    div()
        .id(id)
        .h(px(26.0))
        .px_3()
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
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
        .tooltip(proxy_text_tooltip(mode.detail(), palette))
        .when(!active && available, |tab| {
            tab.hover(|style| style.text_color(palette.text))
        })
        .when(available, |tab| {
            tab.cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx)))
        })
        .child(mode.label())
        .into_any_element()
}

/// 超过 3 个代理组时的侧边标签页布局：左侧分组导航栏与右侧节点详情各自在窗口高度内独立滚动。
fn render_side_tab_groups(
    app: &PureClash,
    columns: u16,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let Some(active_index) =
        active_proxy_group_index(&app.groups, app.selected_proxy_group.as_deref())
    else {
        return empty_groups_hint(app.proxies_loading, palette);
    };
    let active_group = &app.groups[active_index];

    div()
        .mt_4()
        .flex_1()
        .min_h_0()
        .flex()
        .items_start()
        .gap_4()
        .child(
            div()
                .relative()
                .w(px(PROXY_SIDE_TAB_WIDTH))
                .flex_none()
                .max_h_full()
                .flex()
                .flex_col()
                .rounded_md()
                .bg(palette.surface)
                .border_1()
                .border_color(palette.border)
                .child(
                    div()
                        .id("proxy-group-tabs-scroll")
                        .track_scroll(&app.proxy_tabs_scroll)
                        .flex_initial()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .child(
                            div()
                                .pl_1p5()
                                // 右侧预留细滚动条空间，避免滑块遮挡已选节点文本。
                                .pr_3p5()
                                .py_1p5()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .children(app.groups.iter().enumerate().map(|(index, group)| {
                                    proxy_group_tab(
                                        index,
                                        group,
                                        index == active_index,
                                        palette,
                                        cx,
                                    )
                                })),
                        ),
                )
                .child(vertical_scrollbar(
                    app.proxy_tabs_scroll.clone(),
                    app.proxy_tabs_scrollbar.clone(),
                    palette,
                )),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .max_h_full()
                .flex()
                .flex_col()
                .rounded_md()
                .bg(palette.surface)
                .border_1()
                .border_color(palette.border)
                .child(
                    div()
                        .id("proxy-group-detail-scroll")
                        .track_scroll(&app.proxy_detail_scroll)
                        .flex_initial()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .child(proxy_group_detail_panel(
                            active_index,
                            active_group,
                            columns,
                            app,
                            palette,
                            cx,
                        )),
                )
                .child(vertical_scrollbar(
                    app.proxy_detail_scroll.clone(),
                    app.proxy_detail_scrollbar.clone(),
                    palette,
                )),
        )
        .into_any_element()
}

fn proxy_group_tab(
    group_index: usize,
    group: &GroupSnapshot,
    active: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let group_name = group.name.clone();
    let current_node = if group.now.is_empty() {
        tr(group_kind_label(group))
    } else {
        SharedString::from(group.now.clone())
    };
    let tooltip_text = if group.now.is_empty() {
        format!("{} · {}", group.name, tr(group_kind_label(group)))
    } else {
        format!("{} · {}", group.name, group.now)
    };

    div()
        .id(SharedString::from(format!("proxy-group-tab-{group_index}")))
        // 行高与样式对齐主侧边栏导航项（38px 高、圆角软底激活态），保持整体风格一致。
        .h(px(38.0))
        .flex_none()
        .px_3()
        .rounded_sm()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .bg(if active {
            palette.accent_soft
        } else {
            palette.surface
        })
        .when(!active, |tab| {
            tab.hover(|style| style.bg(palette.surface_alt))
        })
        .tooltip(proxy_text_tooltip(tooltip_text, palette))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_proxy_group(group_name.clone(), cx);
        }))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_sm()
                .font_medium()
                .text_color(if active { palette.accent } else { palette.text })
                .child(group.name.clone()),
        )
        .child(
            div()
                .min_w_0()
                // 限制右侧当前节点最大占一半宽度，避免超长节点名把左侧组名完全挤掉。
                .max_w(relative(0.5))
                .truncate()
                .text_xs()
                .text_color(if active {
                    palette.accent
                } else {
                    palette.muted
                })
                .child(current_node),
        )
        .into_any_element()
}

/// 侧边标签页右侧的分组详情内容：始终展开展示当前选中分组的全部节点。
fn proxy_group_detail_panel(
    group_index: usize,
    group: &GroupSnapshot,
    columns: u16,
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let rendered = app.group_rendered_count(group).min(group.nodes.len());
    div()
        .pl_4()
        // 右侧预留细滚动条空间，避免滑块贴近或遮挡节点卡片右边框。
        .pr_5()
        .py_4()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_base()
                                .font_semibold()
                                .text_color(palette.text)
                                .child(group.name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .px_2()
                                .py(px(2.0))
                                .rounded_sm()
                                .bg(palette.surface_alt)
                                .text_xs()
                                .text_color(palette.muted)
                                .child(tr(group_kind_label(group))),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(group_test_button(group_index, group, app, palette, cx))
                        .child(div().text_xs().text_color(palette.muted).child(
                            t!("proxy.nodes", count = group.nodes.len().to_string()).into_owned(),
                        )),
                ),
        )
        .child(group_nodes_section(
            group_index,
            group,
            rendered,
            columns,
            app,
            palette,
            cx,
        ))
        .into_any_element()
}

fn proxy_group_panel(
    group_index: usize,
    group: &GroupSnapshot,
    expanded: bool,
    rendered: usize,
    columns: u16,
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let group_name = group.name.clone();
    div()
        .p_4()
        .rounded_md()
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .id(SharedString::from(format!("proxy-group-{group_index}")))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                // 整个标题栏（含空白、当前节点、数量和箭头）都可展开/收起。
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_group_expanded(group_name.clone(), cx)
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(palette.text)
                                .child(group.name.clone()),
                        )
                        .child(
                            div()
                                .px_2()
                                .py(px(2.0))
                                .rounded_sm()
                                .bg(palette.surface_alt)
                                .text_xs()
                                .text_color(palette.muted)
                                .child(tr(group_kind_label(group))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(group_test_button(group_index, group, app, palette, cx))
                        .children((!expanded && !group.now.is_empty()).then(|| {
                            div()
                                .id(SharedString::from(format!("proxy-current-{group_index}")))
                                .max_w(px(240.0))
                                .truncate()
                                .text_xs()
                                .text_color(palette.muted)
                                .tooltip(proxy_text_tooltip(group.now.clone(), palette))
                                .child(group.now.clone())
                        }))
                        .child(div().text_xs().text_color(palette.muted).child(
                            t!("proxy.nodes", count = group.nodes.len().to_string()).into_owned(),
                        ))
                        .child(icon(
                            if expanded {
                                ICON_CHEVRON_DOWN
                            } else {
                                ICON_CHEVRON_RIGHT
                            },
                            palette.muted,
                            14.0,
                        )),
                ),
        )
        // 折叠时不渲染节点行；展开时按页渲染普通网格，剩余节点通过
        // “显示更多”加载，单次布局量有硬上界，滚动只保留页面一层。
        .children(
            expanded.then(|| {
                group_nodes_section(group_index, group, rendered, columns, app, palette, cx)
            }),
        )
        .into_any_element()
}

/// 整组测速按钮：一次请求更新组内全部节点延迟。
fn group_test_button(
    group_index: usize,
    group: &GroupSnapshot,
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let test_name = group.name.clone();
    let group_testing = group
        .nodes
        .iter()
        .any(|node| app.delay_testing.contains(&node.name));
    div()
        .id(SharedString::from(format!("proxy-test-{group_index}")))
        .px_2()
        .py(px(3.0))
        .rounded_sm()
        .flex()
        .items_center()
        .cursor_pointer()
        .bg(palette.surface_alt)
        .text_xs()
        .text_color(if group_testing {
            palette.accent
        } else {
            palette.muted
        })
        .child(if group_testing {
            tr("proxy.testing")
        } else {
            tr("proxy.test")
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            // 测速是独立操作，在折叠面板模式下不向标题栏冒泡触发折叠。
            cx.stop_propagation();
            this.test_group_delay(test_name.clone(), cx);
        }))
        .into_any_element()
}

fn group_nodes_section(
    group_index: usize,
    group: &GroupSnapshot,
    rendered: usize,
    columns: u16,
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let rendered = rendered.min(group.nodes.len());
    // 先对整个分组排序再分页，确保最快节点即使原本在后续页也能显示在首页。
    let indices = ordered_node_indices(&group.nodes, app.node_sort_by_delay, |node| {
        app.node_delay(node).flatten()
    });
    let mut list =
        div().mt_3().child(
            // 所有节点共用等宽列（minmax(0, 1fr)），避免逐行 Flex 被长名称
            // 撑宽；末行不足整行时仍与上方列对齐，不拉伸剩余卡片。
            div().grid().grid_cols(columns).gap_2().children(
                indices.into_iter().take(rendered).map(|node_index| {
                    proxy_node_row(
                        group_index,
                        node_index,
                        &group.nodes[node_index],
                        group.now.as_str(),
                        app,
                        palette,
                        cx,
                    )
                }),
            ),
        );
    if rendered < group.nodes.len() {
        let more_name = group.name.clone();
        let remaining = group.nodes.len() - rendered;
        list = list.child(
            div()
                .id(SharedString::from(format!("proxy-more-{group_index}")))
                .mt_3()
                .h(px(32.0))
                .rounded_sm()
                .bg(palette.surface_alt)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_xs()
                .text_color(palette.muted)
                .child(t!("proxy.show_more", count = remaining.to_string()).into_owned())
                .on_click(
                    cx.listener(move |this, _, _, cx| this.show_more_nodes(more_name.clone(), cx)),
                ),
        );
    }
    list.into_any_element()
}

/// 生成展示用的原始下标，避免排序改变节点点击目标、持久化选择或缺失节点回退顺序。
/// 有效延迟升序；未知/超时置后，同延迟与未知节点均保持配置原序。
fn ordered_node_indices(
    nodes: &[NodeSnapshot],
    by_delay: bool,
    delay: impl Fn(&NodeSnapshot) -> Option<u64>,
) -> Vec<usize> {
    let mut indices: Vec<_> = (0..nodes.len()).collect();
    if by_delay {
        indices.sort_by_key(
            |&index| match delay(&nodes[index]).filter(|&value| value > 0) {
                Some(value) => (false, value),
                None => (true, 0),
            },
        );
    }
    indices
}

fn proxy_node_row(
    group_index: usize,
    node_index: usize,
    node: &NodeSnapshot,
    selected_name: &str,
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let selected = node.name == selected_name;
    div()
        .id(SharedString::from(format!(
            "proxy-node-{group_index}-{node_index}"
        )))
        // 卡片必须允许收缩，长名称只在内部省略，不能反过来撑大网格列。
        .min_w_0()
        .min_h(px(52.0))
        .px_3()
        .py_2()
        .rounded_sm()
        .flex()
        .items_center()
        .gap_2p5()
        .cursor_pointer()
        .bg(if selected {
            palette.accent_soft
        } else {
            palette.surface
        })
        .border_1()
        .border_color(if selected {
            palette.accent
        } else {
            palette.border
        })
        .child(div().size_2().flex_none().rounded_full().bg(if selected {
            palette.success
        } else {
            palette.border
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "proxy-node-name-{group_index}-{node_index}"
                        )))
                        .truncate()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .tooltip(proxy_text_tooltip(node.name.clone(), palette))
                        .child(node.name.clone()),
                )
                .child(
                    div()
                        .mt_0p5()
                        .truncate()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(node.kind.to_lowercase()),
                ),
        )
        .children(node_delay_badge(app, node, palette, cx))
        .when(selected, |row| {
            row.child(icon(ICON_CIRCLE_CHECK, palette.success, 16.0))
        })
        .on_click(cx.listener(move |this, _, _, cx| this.select_node(group_index, node_index, cx)))
        .into_any_element()
}

/// 节点延迟徽标：测速中显示省略号，有结果按延迟分色，点击单独重测该节点。
/// 无数据时不渲染，保持未测速节点的行高稳定。
fn node_delay_badge(
    app: &PureClash,
    node: &NodeSnapshot,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> Option<AnyElement> {
    let testing = app.delay_testing.contains(&node.name);
    let (label, color) = if testing {
        (tr("proxy.testing"), palette.muted)
    } else {
        match app.node_delay(node) {
            None => return None,
            Some(None) => (tr("proxy.timeout"), rgb(0xd15b5b)),
            Some(Some(delay)) => {
                let label = SharedString::from(format!("{delay} ms"));
                // 常见面板配色：<200 优秀，<500 可用，更高偏红提示。
                let color = if delay < 200 {
                    palette.success
                } else if delay < 500 {
                    palette.text
                } else {
                    rgb(0xd15b5b)
                };
                (label, color)
            }
        }
    };
    let node_name = node.name.clone();
    Some(
        div()
            .id(SharedString::from(format!("proxy-delay-{}", node.name)))
            .px_2()
            .py(px(2.0))
            .rounded_sm()
            .flex_none()
            // 中英文测速状态均保持单行，不因名称变长而换行挤高卡片。
            .whitespace_nowrap()
            .cursor_pointer()
            .bg(palette.surface_alt)
            .text_xs()
            .text_color(color)
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                // 点击徽标只重测该节点，不触发整行的节点选择。
                cx.stop_propagation();
                this.test_node_delay(node_name.clone(), cx);
            }))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy_group(name: &str, node_count: usize) -> GroupSnapshot {
        GroupSnapshot {
            name: name.to_string(),
            now: String::new(),
            selectable: true,
            nodes: (0..node_count)
                .map(|index| NodeSnapshot {
                    name: format!("节点{index}"),
                    kind: "vless".into(),
                    delay: None,
                })
                .collect(),
        }
    }

    #[test]
    fn delay_sort_preserves_node_identity_and_default_order() {
        let mut group = proxy_group("测试", 6);
        for (node, delay) in
            group
                .nodes
                .iter_mut()
                .zip([None, Some(200), Some(50), Some(0), Some(50), Some(10)])
        {
            node.delay = delay;
        }
        let sorted = ordered_node_indices(&group.nodes, true, |node| node.delay);
        assert_eq!(sorted, [5, 2, 4, 1, 0, 3]);
        // 分页在排序之后截取，点击仍使用原始下标，不能把第一张卡误当成节点0。
        assert_eq!(group.nodes[sorted[0]].name, "节点5");
        assert_eq!(&sorted[..3], &[5, 2, 4]);
        assert_eq!(
            ordered_node_indices(&group.nodes, false, |_| None),
            [0, 1, 2, 3, 4, 5]
        );
        // 最新测速失败应覆盖历史快值，原本最快的节点随结果变化移到末尾。
        assert_eq!(
            ordered_node_indices(&group.nodes, true, |node| {
                if node.name == "节点5" {
                    None
                } else {
                    node.delay
                }
            }),
            [2, 4, 1, 0, 3, 5]
        );
    }

    #[test]

    fn groups_follow_config_order_with_global_first() {
        let mut groups = vec![
            proxy_group("美国", 2),
            proxy_group("GLOBAL", 3),
            proxy_group("自动选择", 1),
            proxy_group("香港", 2),
        ];
        let order = vec![
            "香港".to_string(),
            "美国".to_string(),
            "自动选择".to_string(),
        ];
        order_groups(&mut groups, &order);

        let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
        // GLOBAL 置顶，其余严格按配置定义顺序。
        assert_eq!(names, vec!["GLOBAL", "香港", "美国", "自动选择"]);

        // 顺序表缺失（解析失败兜底）时保持快照原序，只是 GLOBAL 仍在首位。
        let mut fallback = vec![proxy_group("美国", 1), proxy_group("GLOBAL", 1)];
        order_groups(&mut fallback, &[]);
        let names: Vec<&str> = fallback.iter().map(|group| group.name.as_str()).collect();
        assert_eq!(names, vec!["GLOBAL", "美国"]);
    }

    #[test]
    fn oversized_group_defaults_collapsed() {
        let groups = vec![proxy_group("大分组", 200), proxy_group("小分组", 5)];
        assert!(!group_auto_expanded(&groups, "大分组"));
        assert!(group_auto_expanded(&groups, "小分组"));
        // 不在列表中的组名按折叠处理。
        assert!(!group_auto_expanded(&groups, "未知分组"));
    }

    #[test]
    fn auto_expand_stops_at_node_budget() {
        // 8 个 20 节点的组，预算 120 只够前 6 个自动展开。
        let groups: Vec<GroupSnapshot> = (0..8)
            .map(|index| proxy_group(&format!("g{index}"), 20))
            .collect();
        assert!(group_auto_expanded(&groups, "g0"));
        assert!(group_auto_expanded(&groups, "g5"));
        assert!(!group_auto_expanded(&groups, "g6"));
        assert!(!group_auto_expanded(&groups, "g7"));
    }

    #[test]
    fn side_tabs_activate_only_when_more_than_three_groups() {
        assert!(!use_side_tabs(0));
        assert!(!use_side_tabs(1));
        assert!(!use_side_tabs(2));
        assert!(!use_side_tabs(3));
        assert!(use_side_tabs(4));
        assert!(use_side_tabs(8));
    }

    #[test]
    fn active_side_tab_follows_selection_and_falls_back_to_first() {
        assert_eq!(active_proxy_group_index(&[], None), None);
        assert_eq!(active_proxy_group_index(&[], Some("香港")), None);

        let groups = vec![
            proxy_group("GLOBAL", 2),
            proxy_group("香港", 4),
            proxy_group("美国", 4),
            proxy_group("日本", 4),
        ];
        assert_eq!(active_proxy_group_index(&groups, None), Some(0));
        assert_eq!(active_proxy_group_index(&groups, Some("美国")), Some(2));
        assert_eq!(active_proxy_group_index(&groups, Some("不存在")), Some(0));
    }

    #[test]
    fn node_grid_columns_scale_within_card_width_bounds() {
        assert_eq!(compute_node_grid_columns(0.0), 1);
        assert_eq!(compute_node_grid_columns(326.0), 1);
        // 1080px 默认窗口：侧边栏模式下可用宽 506px -> 2 列（每张 249px）。
        assert_eq!(node_grid_columns(1080.0, true), 2);
        // 1080px 默认窗口：普通模式下可用宽 778px -> 3 列（每张 254px）。
        assert_eq!(node_grid_columns(1080.0, false), 3);
        // 1280px / 1440px / 1920px / 2560px 全屏时自动增加列数，避免卡片拉长。
        assert_eq!(node_grid_columns(1280.0, true), 3);
        assert_eq!(node_grid_columns(1440.0, true), 3);
        assert_eq!(node_grid_columns(1920.0, true), 5);
        assert_eq!(node_grid_columns(2560.0, true), 7);
        assert_eq!(node_grid_columns(1920.0, false), 6);
    }
}
