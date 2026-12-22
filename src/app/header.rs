//! 页面容器与页面路由渲染；状态开关已合并至标题栏，内容区直接展示各功能页。

#[cfg(target_os = "linux")]
use gpui::Decorations;
use gpui::{AnyElement, Context, Styled, Window, div};

use super::*;

use super::about::render_about;
use super::connections::render_connections;
use super::overview::render_overview;
use super::profiles::render_profiles;
use super::proxies::render_proxies;
use super::settings::render_settings;

pub(super) fn render_page(
    app: &PureClash,
    palette: Palette,
    window: &mut Window,
    cx: &mut Context<PureClash>,
) -> AnyElement {
    let content_area = if app.page == Page::Proxies && app.proxies_uses_side_tabs() {
        // 侧边标签页模式下由代理页内部各自控制左右两栏滚动，避免整页下拉导致切换分组后还要上翻。
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(render_proxies(app, palette, window, cx))
            .into_any_element()
    } else {
        div()
            .id("page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(match app.page {
                Page::Overview => render_overview(app, palette, cx),
                Page::Proxies => render_proxies(app, palette, window, cx),
                Page::Connections => render_connections(app, palette, cx),
                Page::Profiles => render_profiles(app, palette, cx),
                Page::Settings => render_settings(app, palette, cx),
                Page::About => render_about(app, palette, cx),
            })
            .into_any_element()
    };

    let page = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(palette.background)
        .child(content_area);

    #[cfg(target_os = "linux")]
    let page = match window.window_decorations() {
        Decorations::Client { tiling } if !tiling.bottom && !tiling.right => {
            page.rounded_br(crate::platform::CLIENT_SIDE_DECORATION_SIZE)
        }
        _ => page,
    };

    #[cfg(not(target_os = "linux"))]
    let _ = window;

    page.into_any_element()
}
