//! 轻量垂直滚动条：GPUI `overflow_y_scroll()` 默认不绘制滚动条，
//! 此组件基于 `ScrollHandle` 实时渲染可点击跳转、可拖拽的细长滚动条。

use std::{cell::RefCell, rc::Rc};

use gpui::{
    AnyElement, BorderStyle, Bounds, Corners, CursorStyle, DispatchPhase, Edges, HitboxBehavior,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, Styled,
    canvas, div, point, prelude::*, px, quad, size, transparent_black,
};

use crate::theme::Palette;

/// 滚动条滑块的最小可视高度，避免超长列表下难以抓取。
const MIN_THUMB_HEIGHT: f32 = 28.0;
/// 滚动条轨道总宽度（命中区域）与实际绘制的滑块宽度。
const TRACK_HIT_WIDTH: f32 = 8.0;
const THUMB_WIDTH: f32 = 5.0;
/// 轨道上下留白，避免圆角卡片内滑块贴到边框圆弧。
const TRACK_VERTICAL_INSET: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VerticalScrollbarMetrics {
    pub(crate) track_height: f32,
    pub(crate) thumb_top: f32,
    pub(crate) thumb_height: f32,
    pub(crate) max_offset: f32,
}

/// 根据滚动容器视口、最大偏移与当前偏移计算滑块几何参数；未溢出时返回 `None`。
pub(crate) fn compute_vertical_scrollbar_metrics(
    track_height: f32,
    viewport_height: f32,
    max_offset: f32,
    current_offset_y: f32,
    min_thumb_height: f32,
) -> Option<VerticalScrollbarMetrics> {
    if track_height <= 0.0 || viewport_height <= 0.0 || max_offset <= 0.5 {
        return None;
    }
    let content_height = viewport_height + max_offset;
    let thumb_height = ((viewport_height / content_height) * track_height)
        .max(min_thumb_height)
        .min(track_height);
    let scrollable_track = (track_height - thumb_height).max(0.0);
    // GPUI ScrollHandle 的 offset.y 在顶部为 0，在底部为 -max_offset。
    let progress = (-current_offset_y / max_offset).clamp(0.0, 1.0);
    let thumb_top = progress * scrollable_track;
    Some(VerticalScrollbarMetrics {
        track_height,
        thumb_top,
        thumb_height,
        max_offset,
    })
}

/// 根据指针相对轨道顶部的 Y 坐标及按下时相对滑块顶部的偏移，反算 `ScrollHandle` 目标偏移。
pub(crate) fn scroll_offset_from_thumb_pos(
    metrics: VerticalScrollbarMetrics,
    pointer_rel_y: f32,
    grab_offset_y: f32,
) -> f32 {
    let scrollable_track = metrics.track_height - metrics.thumb_height;
    if scrollable_track <= 0.0 || metrics.max_offset <= 0.0 {
        return 0.0;
    }
    let target_thumb_top = (pointer_rel_y - grab_offset_y).clamp(0.0, scrollable_track);
    -(target_thumb_top / scrollable_track) * metrics.max_offset
}

struct DragState {
    /// 拖拽开始时鼠标相对滑块顶部的偏移（逻辑像素）。
    grab_offset_y: f32,
    /// 当前轨道与滑块的最新布局快照，供鼠标移动/抬起回调读取。
    last_track_bounds: Bounds<Pixels>,
    last_metrics: VerticalScrollbarMetrics,
    active: bool,
}

impl Default for DragState {
    fn default() -> Self {
        Self {
            grab_offset_y: 0.0,
            last_track_bounds: Bounds::default(),
            last_metrics: VerticalScrollbarMetrics {
                track_height: 0.0,
                thumb_top: 0.0,
                thumb_height: 0.0,
                max_offset: 0.0,
            },
            active: false,
        }
    }
}

/// 跨帧保留的滚动条拖拽状态，挂在业务实体上避免重绘丢失拖拽手势。
#[derive(Clone, Default)]
pub(crate) struct VerticalScrollbarState(Rc<RefCell<DragState>>);

impl VerticalScrollbarState {
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

/// 渲染贴合在滚动容器右侧的绝对定位垂直滚动条；未溢出时不绘制也不拦截点击。
pub(crate) fn vertical_scrollbar(
    scroll_handle: ScrollHandle,
    drag_state: VerticalScrollbarState,
    palette: Palette,
) -> AnyElement {
    div()
        .absolute()
        .top(px(TRACK_VERTICAL_INSET))
        .bottom(px(TRACK_VERTICAL_INSET))
        .right(px(2.0))
        .w(px(TRACK_HIT_WIDTH))
        .child(
            canvas(
                move |bounds, window, _cx| {
                    let max_offset = f32::from(scroll_handle.max_offset().y);
                    let viewport_height = f32::from(scroll_handle.bounds().size.height);
                    let current_offset_y = f32::from(scroll_handle.offset().y);
                    let track_height = f32::from(bounds.size.height);
                    let metrics = compute_vertical_scrollbar_metrics(
                        track_height,
                        viewport_height,
                        max_offset,
                        current_offset_y,
                        MIN_THUMB_HEIGHT,
                    );

                    if let Some(metrics) = metrics {
                        {
                            let mut state = drag_state.0.borrow_mut();
                            state.last_track_bounds = bounds;
                            state.last_metrics = metrics;
                        }
                        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);

                        // 左键按下：命中滑块则开始拖拽，命中轨道空白则居中跳转到点击位置。
                        window.on_mouse_event({
                            let drag_state = drag_state.clone();
                            let scroll_handle = scroll_handle.clone();
                            let hitbox = hitbox.clone();
                            move |event: &MouseDownEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture
                                    || event.button != MouseButton::Left
                                    || !hitbox.is_hovered(window)
                                {
                                    return;
                                }
                                let (track_bounds, metrics) = {
                                    let state = drag_state.0.borrow();
                                    (state.last_track_bounds, state.last_metrics)
                                };
                                let rel_y = f32::from(event.position.y - track_bounds.origin.y);
                                let in_thumb = rel_y >= metrics.thumb_top
                                    && rel_y <= metrics.thumb_top + metrics.thumb_height;
                                if in_thumb {
                                    let mut state = drag_state.0.borrow_mut();
                                    state.active = true;
                                    state.grab_offset_y = rel_y - metrics.thumb_top;
                                } else {
                                    let new_y = scroll_offset_from_thumb_pos(
                                        metrics,
                                        rel_y,
                                        metrics.thumb_height * 0.5,
                                    );
                                    let current = scroll_handle.offset();
                                    scroll_handle.set_offset(point(current.x, px(new_y)));
                                    let mut state = drag_state.0.borrow_mut();
                                    state.active = true;
                                    state.grab_offset_y = metrics.thumb_height * 0.5;
                                }
                                cx.stop_propagation();
                                window.refresh();
                            }
                        });

                        // 拖拽移动时即使指针横向移出窄轨道仍保持跟随滚动。
                        window.on_mouse_event({
                            let drag_state = drag_state.clone();
                            let scroll_handle = scroll_handle.clone();
                            move |event: &MouseMoveEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture {
                                    return;
                                }
                                let (active, track_bounds, metrics, grab_offset_y) = {
                                    let state = drag_state.0.borrow();
                                    (
                                        state.active,
                                        state.last_track_bounds,
                                        state.last_metrics,
                                        state.grab_offset_y,
                                    )
                                };
                                if !active {
                                    return;
                                }
                                if !event.dragging() {
                                    drag_state.0.borrow_mut().active = false;
                                    return;
                                }
                                let rel_y = f32::from(event.position.y - track_bounds.origin.y);
                                let new_y =
                                    scroll_offset_from_thumb_pos(metrics, rel_y, grab_offset_y);
                                let current = scroll_handle.offset();
                                scroll_handle.set_offset(point(current.x, px(new_y)));
                                cx.stop_propagation();
                                window.refresh();
                            }
                        });

                        window.on_mouse_event({
                            let drag_state = drag_state.clone();
                            move |_event: &MouseUpEvent, phase, window, _cx| {
                                if phase != DispatchPhase::Capture {
                                    return;
                                }
                                let mut state = drag_state.0.borrow_mut();
                                if state.active {
                                    state.active = false;
                                    window.refresh();
                                }
                            }
                        });

                        Some((metrics, hitbox, drag_state.0.borrow().active))
                    } else {
                        drag_state.0.borrow_mut().active = false;
                        None
                    }
                },
                move |bounds, prepaint, window, _cx| {
                    let Some((metrics, hitbox, dragging)) = prepaint else {
                        return;
                    };
                    let hovered = hitbox.is_hovered(window);
                    let thumb_x =
                        f32::from(bounds.origin.x) + (TRACK_HIT_WIDTH - THUMB_WIDTH) * 0.5;
                    let thumb_bounds = Bounds::new(
                        point(px(thumb_x), bounds.origin.y + px(metrics.thumb_top)),
                        size(px(THUMB_WIDTH), px(metrics.thumb_height)),
                    );

                    // 悬停或拖拽时稍微加深并显示淡淡轨道底色，平时保持克制的细长圆角滑块。
                    if hovered || dragging {
                        let track_color = gpui::Rgba {
                            a: 0.35,
                            ..palette.border
                        };
                        window.paint_quad(quad(
                            bounds,
                            Corners::all(px(TRACK_HIT_WIDTH * 0.5)),
                            track_color,
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::default(),
                        ));
                    }

                    let thumb_color = gpui::Rgba {
                        a: if dragging {
                            0.85
                        } else if hovered {
                            0.65
                        } else {
                            0.42
                        },
                        ..palette.muted
                    };
                    window.paint_quad(quad(
                        thumb_bounds,
                        Corners::all(px(THUMB_WIDTH * 0.5)),
                        thumb_color,
                        Edges::default(),
                        transparent_black(),
                        BorderStyle::default(),
                    ));

                    if hovered || dragging {
                        window.set_cursor_style(CursorStyle::Arrow, &hitbox);
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_metrics_hide_when_not_overflowing() {
        assert_eq!(
            compute_vertical_scrollbar_metrics(400.0, 400.0, 0.0, 0.0, 28.0),
            None
        );
        assert_eq!(
            compute_vertical_scrollbar_metrics(400.0, 400.0, 0.4, 0.0, 28.0),
            None
        );
        assert_eq!(
            compute_vertical_scrollbar_metrics(0.0, 400.0, 200.0, 0.0, 28.0),
            None
        );
    }

    #[test]
    fn scrollbar_metrics_track_top_middle_and_bottom() {
        let top = compute_vertical_scrollbar_metrics(200.0, 200.0, 200.0, 0.0, 28.0).unwrap();
        assert_eq!(top.thumb_height, 100.0);
        assert_eq!(top.thumb_top, 0.0);

        let mid = compute_vertical_scrollbar_metrics(200.0, 200.0, 200.0, -100.0, 28.0).unwrap();
        assert_eq!(mid.thumb_top, 50.0);

        let bottom = compute_vertical_scrollbar_metrics(200.0, 200.0, 200.0, -200.0, 28.0).unwrap();
        assert_eq!(bottom.thumb_top, 100.0);

        // 越界偏移被钳制在合法区间内。
        let over = compute_vertical_scrollbar_metrics(200.0, 200.0, 200.0, -999.0, 28.0).unwrap();
        assert_eq!(over.thumb_top, 100.0);
    }

    #[test]
    fn scrollbar_offset_inverse_clamps_correctly() {
        let metrics = VerticalScrollbarMetrics {
            track_height: 200.0,
            thumb_top: 0.0,
            thumb_height: 100.0,
            max_offset: 200.0,
        };
        assert_eq!(scroll_offset_from_thumb_pos(metrics, 0.0, 0.0), 0.0);
        assert_eq!(scroll_offset_from_thumb_pos(metrics, 75.0, 25.0), -100.0);
        assert_eq!(scroll_offset_from_thumb_pos(metrics, 300.0, 0.0), -200.0);
        assert_eq!(scroll_offset_from_thumb_pos(metrics, -50.0, 0.0), 0.0);
    }
}
