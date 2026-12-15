//! 设置页：内核与系统代理、界面语言、主题与运行目录信息。

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, Context, Edges, MouseButton, SharedString, Styled,
    anchored, deferred, div, point, px,
};

use super::overview::integration_error_banner;
use super::*;
use crate::assets::{
    ICON_CHEVRON_DOWN, ICON_FOLDER, ICON_GIT_BRANCH, ICON_REFRESH_CW, ICON_SETTINGS,
    ICON_SHIELD_CHECK,
};
use crate::config::{
    InboundConfig, InboundProtocol, Language, ProxyEnvShell, TunStack, format_proxy_env_command,
};
use crate::theme::{FontWeightExt, Palette};

pub(super) fn render_settings(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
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
                .child(section_heading(
                    tr("settings.kernel_proxy"),
                    tr("settings.integration_detail"),
                    ICON_SETTINGS,
                    palette,
                ))
                .child(setting_row(
                    "setting-autostart",
                    tr("settings.autostart"),
                    if app.autostart_available {
                        tr("settings.autostart_detail")
                    } else {
                        tr("settings.autostart_unavailable")
                    },
                    app.autostart_enabled,
                    app.autostart_available,
                    palette,
                    cx.listener(|this, _, _, cx| this.toggle_autostart(cx)),
                ))
                .child(setting_row(
                    "setting-system-proxy",
                    tr("settings.system_proxy"),
                    tr("settings.system_proxy_detail"),
                    app.system_proxy,
                    true,
                    palette,
                    cx.listener(|this, _, _, cx| this.toggle_system_proxy(cx)),
                ))
                .child(setting_row(
                    "setting-tun",
                    tr("settings.tun"),
                    if app.tun_switch_state() == SwitchState::Starting {
                        tr("settings.tun_starting_detail")
                    } else {
                        tr("settings.tun_detail")
                    },
                    app.tun_switch_state(),
                    app.core_operable(),
                    palette,
                    cx.listener(|this, _, _, cx| this.toggle_tun(cx)),
                ))
                .child(tun_stack_setting_row(app, palette, cx))
                .child(setting_row(
                    "setting-find-process",
                    tr("settings.find_process"),
                    tr("settings.find_process_detail"),
                    app.config.find_process_always,
                    app.baseline.is_some(),
                    palette,
                    cx.listener(|this, _, _, cx| this.toggle_find_process(cx)),
                ))
                .child(setting_row(
                    "setting-dark-theme",
                    tr("settings.dark_theme"),
                    tr("settings.dark_theme_detail"),
                    app.config.theme.is_dark(),
                    true,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_theme(cx);
                    }),
                ))
                .child(language_setting_row(app.config.language, palette, cx)),
        )
        .child(render_inbound_section(app, palette, cx))
        .child(
            div()
                .mt_4()
                .p_4()
                .rounded_md()
                .bg(palette.surface)
                .border_1()
                .border_color(palette.border)
                .child(section_heading(
                    tr("settings.geodata"),
                    tr("settings.geodata_detail"),
                    ICON_SHIELD_CHECK,
                    palette,
                ))
                .child(geodata_update_row(app, palette, cx)),
        )
        .child(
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
                            tr("settings.runtime_dir"),
                            tr("settings.runtime_dir_detail"),
                            ICON_FOLDER,
                            palette,
                        ))
                        .child({
                            let root_dir = if cfg!(target_os = "windows") {
                                app.paths.program_dir.clone()
                            } else {
                                app.paths.config_dir.clone()
                            };
                            div()
                                .id("settings-open-runtime-root")
                                .h(px(30.0))
                                .px_3()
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
                                .font_medium()
                                .text_color(palette.text)
                                .child(icon(ICON_FOLDER, palette.accent, 13.0))
                                .child(tr("settings.open_dir"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_directory_in_explorer(root_dir.clone(), cx);
                                }))
                        }),
                )
                .child(path_row(
                    tr("settings.main_config"),
                    app.paths.config_display(),
                    Some(("settings-open-config-dir", app.paths.config_dir.clone())),
                    None,
                    palette,
                    cx,
                ))
                .child(path_row(
                    tr("settings.data_dir"),
                    app.paths.data_display(),
                    Some(("settings-open-data-dir", app.paths.data_dir.clone())),
                    None,
                    palette,
                    cx,
                ))
                .child(path_row(
                    tr("settings.mihomo_config"),
                    app.paths.runtime_mihomo_config_display(),
                    Some((
                        "settings-open-mihomo-config-dir",
                        app.paths.mihomo_config_dir.clone(),
                    )),
                    Some(
                        div()
                            .id("settings-view-runtime-config")
                            .h(px(26.0))
                            .px_2p5()
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .bg(palette.accent_soft)
                            .text_xs()
                            .font_medium()
                            .text_color(palette.accent)
                            .child(tr("settings.view"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.expand_runtime_config_section(cx);
                            }))
                            .into_any_element(),
                    ),
                    palette,
                    cx,
                ))
                .child(path_row(
                    tr("settings.mihomo_data"),
                    app.paths.mihomo_data_display(),
                    Some((
                        "settings-open-mihomo-data-dir",
                        app.paths.mihomo_data_dir.clone(),
                    )),
                    None,
                    palette,
                    cx,
                ))
                .child(path_row(
                    tr("settings.log_dir"),
                    app.paths.log_display(),
                    Some(("settings-open-log-dir", app.paths.log_dir.clone())),
                    None,
                    palette,
                    cx,
                ))
                .child(path_row(
                    tr("settings.controller"),
                    SharedString::from(
                        app.baseline
                            .as_ref()
                            .map(|baseline| baseline.controller_addr.clone())
                            .unwrap_or_else(|| "—".to_owned()),
                    ),
                    None,
                    None,
                    palette,
                    cx,
                )),
        )
        .child(super::runtime_config::render_runtime_config_section(
            app, palette, cx,
        ))
        .into_any_element()
}

/// Geo 数据是随包资源的用户态副本；更新按钮只替换数据目录，不修改安装目录。
fn geodata_update_row(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let revision = short_revision(&app.geodata_info.revision);
    let updated = super::profiles::format_profile_time(app.geodata_info.updated_at);
    div()
        .mt_2()
        .min_h(px(64.0))
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .child(tr("settings.geodata_files")),
                )
                .child(
                    div().mt_1().text_xs().text_color(palette.muted).child(
                        t!(
                            "settings.geodata_version",
                            revision = revision,
                            updated = updated.to_string()
                        )
                        .into_owned(),
                    ),
                )
                .children(app.geodata_status.as_ref().map(|status| {
                    div()
                        .mt_1()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(status.clone())
                })),
        )
        .child(
            div()
                .id("update-geodata")
                .h(px(30.0))
                .px_3()
                .rounded_sm()
                .flex()
                .items_center()
                .gap_2()
                .map(|button| {
                    if app.geodata_updating {
                        button.opacity(0.6)
                    } else {
                        button.cursor_pointer()
                    }
                })
                .bg(palette.accent)
                .text_xs()
                .font_medium()
                .text_color(palette.surface)
                .child(icon(ICON_REFRESH_CW, palette.surface, 13.0))
                .child(if app.geodata_updating {
                    tr("settings.geodata_updating")
                } else {
                    tr("settings.geodata_update")
                })
                .on_click(cx.listener(|this, _, _, cx| this.update_geodata(cx))),
        )
        .into_any_element()
}

fn setting_row(
    id: &'static str,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    state: impl Into<SwitchState>,
    available: bool,
    palette: Palette,
    handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let title = title.into();
    let detail = detail.into();
    let state = state.into();
    let enabled = state == SwitchState::On;
    let pending = state == SwitchState::Starting;
    // 启动中保持文案可读，用居中的呼吸滑块表达过渡；不注册点击事件。
    let thumb = div().size_4().rounded_full().bg(palette.surface);
    let thumb = if pending {
        thumb
            .with_animation(
                "tun-starting-thumb",
                Animation::new(std::time::Duration::from_millis(1200))
                    .repeat()
                    .with_max_fps(20.0),
                |thumb, progress| {
                    thumb.opacity(0.55 + 0.45 * (progress * std::f32::consts::TAU).cos().abs())
                },
            )
            .into_any_element()
    } else {
        thumb.into_any_element()
    };
    div()
        .min_h(px(62.0))
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .opacity(if available || pending { 1.0 } else { 0.5 })
        .child(
            div()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .child(title),
                )
                .child(
                    div()
                        .mt_1()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(detail),
                ),
        )
        .when(pending, |row| {
            row.child(
                div()
                    .text_xs()
                    .text_color(palette.accent)
                    .child(state.label()),
            )
        })
        .child(
            div()
                .id(id)
                .w(px(38.0))
                .h(px(22.0))
                .p(px(3.0))
                .rounded_full()
                .flex()
                .items_center()
                .bg(if pending || enabled {
                    palette.accent
                } else {
                    palette.border
                })
                .when(pending, |toggle| toggle.justify_center())
                .when(enabled, |toggle| toggle.justify_end())
                .when(!pending && !enabled, |toggle| toggle.justify_start())
                .child(thumb)
                .when(available && !pending, |toggle| {
                    toggle.cursor_pointer().on_click(handler)
                }),
        )
        .into_any_element()
}

fn language_setting_row(
    language: Language,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    div()
        .min_h(px(62.0))
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .child(tr("settings.language")),
                )
                .child(
                    div()
                        .mt_1()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(tr("settings.language_detail")),
                ),
        )
        .child(
            div()
                .flex()
                .p_1()
                .rounded_sm()
                .bg(palette.surface_alt)
                .border_1()
                .border_color(palette.border)
                .child(language_option(
                    Language::Chinese,
                    tr("settings.language_chinese"),
                    language,
                    palette,
                    cx,
                ))
                .child(language_option(
                    Language::English,
                    tr("settings.language_english"),
                    language,
                    palette,
                    cx,
                )),
        )
        .into_any_element()
}

fn language_option(
    language: Language,
    label: SharedString,
    selected: Language,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = language == selected;
    div()
        .id(match language {
            Language::Chinese => "language-zh-cn",
            Language::English => "language-en-us",
        })
        .h(px(28.0))
        .px_3()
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
        .on_click(cx.listener(move |this, _, _, cx| this.set_language(language, cx)))
        .into_any_element()
}

fn tun_stack_setting_row(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let available = app.tun_stack_operable();
    let selected = app.config.tun_stack;
    div()
        .min_h(px(62.0))
        .py_2()
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .opacity(if available { 1.0 } else { 0.5 })
        .child(
            div()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .child(tr("settings.tun_stack")),
                )
                .child(
                    div()
                        .mt_1()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(tr("settings.tun_stack_detail")),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .p_1()
                .rounded_sm()
                .bg(palette.surface_alt)
                .border_1()
                .border_color(palette.border)
                .children(
                    TunStack::all()
                        .into_iter()
                        .map(|stack| tun_stack_option(stack, selected, available, palette, cx)),
                ),
        )
        .into_any_element()
}

fn tun_stack_option(
    stack: TunStack,
    selected: TunStack,
    available: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = stack == selected;
    let (id, label) = match stack {
        TunStack::Mips => ("tun-stack-mips", tr("settings.tun_stack_mips")),
        TunStack::Mixed => ("tun-stack-mixed", tr("settings.tun_stack_mixed")),
        TunStack::System => ("tun-stack-system", tr("settings.tun_stack_system")),
        TunStack::Gvisor => ("tun-stack-gvisor", tr("settings.tun_stack_gvisor")),
    };
    div()
        .id(id)
        .h(px(28.0))
        .px_2p5()
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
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
        .when(available, |option| {
            option
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.set_tun_stack(stack, cx)))
        })
        .into_any_element()
}

fn path_row(
    label: impl Into<SharedString>,
    path: impl Into<SharedString>,
    open_target: Option<(&'static str, std::path::PathBuf)>,
    extra_action: Option<AnyElement>,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let label = label.into();
    let path = path.into();
    div()
        .min_h(px(44.0))
        .py_1()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .flex_shrink_0()
                .text_sm()
                .text_color(palette.text)
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .max_w(px(380.0))
                        .text_xs()
                        .text_color(palette.muted)
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(path),
                )
                .children(extra_action)
                .children(open_target.map(|(button_id, target)| {
                    div()
                        .id(button_id)
                        .h(px(26.0))
                        .px_2p5()
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .bg(palette.surface_alt)
                        .border_1()
                        .border_color(palette.border)
                        .hover(|style| style.bg(palette.accent_soft))
                        .text_xs()
                        .text_color(palette.muted)
                        .child(icon(ICON_FOLDER, palette.muted, 12.0))
                        .child(tr("settings.open"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_directory_in_explorer(target.clone(), cx);
                        }))
                        .into_any_element()
                })),
        )
        .into_any_element()
}

/// 入站监听配置卡：直接修改默认监听的接入范围、协议（Mixed/HTTP/SOCKS）与端口，
/// 并提供按 Clash Verge Rev 各 Shell 语法一键复制代理环境变量命令。
fn render_inbound_section(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let inbound: &InboundConfig = app
        .baseline
        .as_ref()
        .map_or(&app.config.inbound, |b| &b.inbound);
    let badge = format!(
        "{}:{} · {}",
        inbound.listen_addr(),
        inbound.port,
        inbound.protocol.label()
    );
    let selected_shell = app.config.proxy_env_shell;
    let proxy_host = app.effective_proxy_env_host();
    let proxy_command =
        format_proxy_env_command(selected_shell, proxy_host, inbound.port, inbound.protocol);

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
                    tr("settings.inbound"),
                    tr("settings.inbound_detail"),
                    ICON_GIT_BRANCH,
                    palette,
                ))
                .child(
                    div()
                        .h(px(26.0))
                        .px_2p5()
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .bg(palette.accent_soft)
                        .text_xs()
                        .font_medium()
                        .text_color(palette.accent)
                        .child(SharedString::from(badge)),
                ),
        )
        .child(
            div()
                .mt_2()
                .min_h(px(56.0))
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .border_b_1()
                .border_color(palette.border)
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .text_color(palette.text)
                                .child(tr("settings.inbound_scope")),
                        )
                        .child(
                            div()
                                .mt_1()
                                .text_xs()
                                .text_color(palette.muted)
                                .child(tr("settings.inbound_scope_detail")),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .p_1()
                        .rounded_sm()
                        .bg(palette.surface_alt)
                        .border_1()
                        .border_color(palette.border)
                        .child(inbound_scope_chip(
                            false,
                            tr("settings.listener_scope_local"),
                            inbound.allow_lan,
                            palette,
                            cx,
                        ))
                        .child(inbound_scope_chip(
                            true,
                            tr("settings.listener_scope_lan"),
                            inbound.allow_lan,
                            palette,
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .min_h(px(56.0))
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .border_b_1()
                .border_color(palette.border)
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .text_color(palette.text)
                                .child(tr("settings.inbound_protocol")),
                        )
                        .child(
                            div()
                                .mt_1()
                                .text_xs()
                                .text_color(palette.muted)
                                .child(tr("settings.inbound_protocol_detail")),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .p_1()
                        .rounded_sm()
                        .bg(palette.surface_alt)
                        .border_1()
                        .border_color(palette.border)
                        .children(InboundProtocol::all().into_iter().map(|proto| {
                            inbound_protocol_chip(proto, inbound.protocol, palette, cx)
                        })),
                ),
        )
        .child(
            div()
                .min_h(px(56.0))
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .border_b_1()
                .border_color(palette.border)
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .text_color(palette.text)
                                .child(tr("settings.inbound_port")),
                        )
                        .child(
                            div()
                                .mt_1()
                                .text_xs()
                                .text_color(palette.muted)
                                .child(tr("settings.inbound_port_detail")),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(96.0))
                                .h(px(30.0))
                                .px_2()
                                .rounded_sm()
                                .bg(palette.surface_alt)
                                .border_1()
                                .border_color(palette.border)
                                .flex()
                                .items_center()
                                .text_xs()
                                .text_color(palette.text)
                                .child(app.inbound_port_input.clone()),
                        )
                        .child(
                            div()
                                .id("settings-inbound-apply-port")
                                .h(px(30.0))
                                .px_3()
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(palette.accent)
                                .text_xs()
                                .font_medium()
                                .text_color(palette.surface)
                                .child(tr("settings.inbound_apply_port"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_inbound_port(cx);
                                })),
                        ),
                ),
        )
        .child(
            div()
                .pt_3()
                .flex()
                .flex_col()
                .gap_2()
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
                                .child(
                                    div()
                                        .text_sm()
                                        .font_medium()
                                        .text_color(palette.text)
                                        .child(tr("settings.proxy_env")),
                                )
                                .child(
                                    div()
                                        .mt_1()
                                        .text_xs()
                                        .text_color(palette.muted)
                                        .child(tr("settings.proxy_env_detail")),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .p_1()
                                .rounded_sm()
                                .bg(palette.surface_alt)
                                .border_1()
                                .border_color(palette.border)
                                .children(ProxyEnvShell::all().into_iter().map(|shell| {
                                    proxy_shell_chip(shell, selected_shell, palette, cx)
                                })),
                        ),
                )
                .when(inbound.allow_lan, |section| {
                    section.child(render_proxy_env_lan_ip_row(app, palette, cx))
                })
                .child(
                    div()
                        .mt_1()
                        .p_2p5()
                        .rounded_sm()
                        .bg(palette.surface_alt)
                        .border_1()
                        .border_color(palette.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child({
                            let preview = div()
                                .min_w_0()
                                .flex_1()
                                .text_xs()
                                .text_color(palette.text)
                                .child(SharedString::from(proxy_command));
                            #[cfg(target_os = "windows")]
                            let preview = preview.font_family("Consolas");
                            #[cfg(target_os = "macos")]
                            let preview = preview.font_family("Menlo");
                            preview
                        })
                        .child(
                            div()
                                .id("settings-copy-proxy-env")
                                .h(px(28.0))
                                .px_3()
                                .flex_shrink_0()
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(if app.proxy_env_copied {
                                    palette.success_soft
                                } else {
                                    palette.accent_soft
                                })
                                .border_1()
                                .border_color(if app.proxy_env_copied {
                                    palette.success
                                } else {
                                    palette.accent
                                })
                                .text_xs()
                                .font_medium()
                                .text_color(if app.proxy_env_copied {
                                    palette.success
                                } else {
                                    palette.accent
                                })
                                .child(if app.proxy_env_copied {
                                    tr("settings.proxy_env_copied")
                                } else {
                                    tr("settings.proxy_env_copy")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.copy_proxy_env_command(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn inbound_scope_chip(
    allow_lan: bool,
    label: SharedString,
    current: bool,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = allow_lan == current;
    let id = if allow_lan {
        "inbound-scope-lan"
    } else {
        "inbound-scope-local"
    };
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
            this.set_inbound_allow_lan(allow_lan, cx);
        }))
        .into_any_element()
}

fn inbound_protocol_chip(
    protocol: InboundProtocol,
    current: InboundProtocol,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = protocol == current;
    let id = match protocol {
        InboundProtocol::Mixed => "inbound-proto-mixed",
        InboundProtocol::Http => "inbound-proto-http",
        InboundProtocol::Socks => "inbound-proto-socks",
    };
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
        .child(protocol.label())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_inbound_protocol(protocol, cx);
        }))
        .into_any_element()
}

fn proxy_shell_chip(
    shell: ProxyEnvShell,
    current: ProxyEnvShell,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let active = shell == current;
    let id = match shell {
        ProxyEnvShell::PowerShell => "proxy-shell-powershell",
        ProxyEnvShell::Cmd => "proxy-shell-cmd",
        ProxyEnvShell::Bash => "proxy-shell-bash",
        ProxyEnvShell::Fish => "proxy-shell-fish",
        ProxyEnvShell::Nushell => "proxy-shell-nushell",
    };
    div()
        .id(id)
        .h(px(24.0))
        .px_2()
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
        .child(shell.label())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_proxy_env_shell(shell, cx);
        }))
        .into_any_element()
}

/// 局域网模式下的代理 IP 选择行：提供延迟绘制的悬浮下拉列表，列出当前活跃网卡 IP 及回环地址。
fn render_proxy_env_lan_ip_row(
    app: &PureClash,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let open = app.proxy_env_lan_ip_dropdown_open;
    let current_host = app.effective_proxy_env_host();
    let matched_iface = app
        .lan_interfaces
        .iter()
        .find(|iface| iface.ip == current_host);
    let current_tag: SharedString = if current_host == "127.0.0.1" {
        tr("settings.proxy_env_ip_loopback")
    } else if let Some(iface) = matched_iface {
        SharedString::from(iface.name.clone())
    } else {
        tr("settings.proxy_env_ip_unavailable")
    };

    let mut menu_panel = div()
        .id("settings-proxy-env-lan-ip-menu")
        .occlude()
        .w(px(290.0))
        .max_h(px(240.0))
        .overflow_y_scroll()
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
            this.close_proxy_env_lan_ip_dropdown(cx);
        }))
        .child(proxy_env_lan_ip_option(
            "proxy-env-lan-ip-loopback",
            "127.0.0.1".to_owned(),
            tr("settings.proxy_env_ip_loopback"),
            current_host == "127.0.0.1",
            None,
            palette,
            cx,
        ));

    if current_host != "127.0.0.1" && matched_iface.is_none() {
        menu_panel = menu_panel.child(proxy_env_lan_ip_option(
            "proxy-env-lan-ip-saved-missing",
            current_host.to_owned(),
            tr("settings.proxy_env_ip_unavailable"),
            true,
            Some(current_host.to_owned()),
            palette,
            cx,
        ));
    }

    for (idx, iface) in app.lan_interfaces.iter().enumerate() {
        menu_panel = menu_panel.child(proxy_env_lan_ip_option(
            ("proxy-env-lan-ip-option", idx),
            iface.ip.clone(),
            SharedString::from(iface.name.clone()),
            current_host == iface.ip,
            Some(iface.ip.clone()),
            palette,
            cx,
        ));
    }

    if app.lan_interfaces.is_empty() {
        menu_panel = menu_panel.child(
            div()
                .px_2p5()
                .py_1p5()
                .text_xs()
                .text_color(palette.muted)
                .child(tr("settings.proxy_env_ip_no_lan")),
        );
    }

    div()
        .mt_1()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(palette.text)
                        .child(tr("settings.proxy_env_lan_ip")),
                )
                .child(
                    div()
                        .mt_1()
                        .text_xs()
                        .text_color(palette.muted)
                        .child(tr("settings.proxy_env_lan_ip_detail")),
                ),
        )
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .child(
                    div()
                        .id("settings-proxy-env-lan-ip-trigger")
                        .h(px(30.0))
                        .w(px(260.0))
                        .px_2p5()
                        .rounded_sm()
                        .bg(palette.surface_alt)
                        .border_1()
                        .border_color(if open { palette.accent } else { palette.border })
                        .hover(|style| style.bg(palette.accent_soft))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        // 展开时交给菜单面板的 on_mouse_down_out 关闭，避免同一点击先关后开。
                        .when(!open, |btn| {
                            btn.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.open_proxy_env_lan_ip_dropdown(cx);
                                }),
                            )
                        })
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(palette.text)
                                        .child(SharedString::from(current_host.to_owned())),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(palette.muted)
                                        .truncate()
                                        .child(current_tag),
                                ),
                        )
                        .child(icon(ICON_CHEVRON_DOWN, palette.muted, 13.0)),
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
                }),
        )
        .into_any_element()
}

fn proxy_env_lan_ip_option(
    id: impl Into<gpui::ElementId>,
    ip_label: String,
    subtitle: SharedString,
    active: bool,
    target_ip: Option<String>,
    palette: Palette,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    div()
        .id(id)
        .px_2p5()
        .py_1p5()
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
        .hover(|style| style.bg(palette.accent_soft))
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .font_medium()
                .text_color(if active { palette.accent } else { palette.text })
                .child(SharedString::from(ip_label)),
        )
        .child(
            div()
                .min_w_0()
                .text_xs()
                .text_color(palette.muted)
                .truncate()
                .child(subtitle),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_proxy_env_lan_ip(target_ip.clone(), cx);
        }))
        .into_any_element()
}
