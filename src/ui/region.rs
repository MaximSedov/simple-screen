use super::action;
use crate::{app::App, geometry::Area, preferences::tr};
use dioxus::prelude::*;
use std::rc::Rc;

pub(super) fn render(app: &Rc<App>) -> Element {
    let scale = app.scale();
    let region_id = app.region_id.get();
    let ready_app = app.clone();
    let rect = app.selection.get().map(|(a, b)| Area::between(a, b));
    let motion_app = app.clone();
    rsx! {
        div {
            class: "region",
            tabindex: 0,
            role: "application",
            aria_label: tr("Simple Screen · Выбор области"),
            onmounted: |e| async move {
                let _ = e.set_focus(true).await;
            },
            onkeydown: action(
                app,
                |a, e: KeyboardEvent| {
                    if e.key() == Key::Escape {
                        a.guard(|| a.finish_selection(None))
                    }
                },
            ),
            oncontextmenu: action(
                app,
                |a, e: MouseEvent| {
                    e.prevent_default();
                    a.guard(|| a.finish_selection(None))
                },
            ),
            onpointerdown: action(
                app,
                |a, e: PointerEvent| {
                    if e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Primary)
                    {
                        let p = e.client_coordinates();
                        let p = a.region_point(p.x, p.y);
                        a.selection.set(Some((p, p)));
                    }
                },
            ),
            onpointermove: move |e: PointerEvent| {
                if let Some((start, _)) = motion_app.selection.get() {
                    let p = e.client_coordinates();
                    motion_app.selection.set(Some((start, motion_app.region_point(p.x, p.y))));
                    motion_app.update();
                }
            },
            onpointerup: action(
                app,
                |a, e: PointerEvent| {
                    if let Some((start, _)) = a.selection.take() {
                        let p = e.client_coordinates();
                        let rect = Area::between(start, a.region_point(p.x, p.y));
                        if rect.w > 0 && rect.h > 0 {
                            a.guard(|| a.finish_selection(Some(rect)))
                        }
                    }
                },
            ),
            onpointercancel: action(app, |a, _| a.selection.set(None)),
            img {
                src: "/screenshot/region?id={region_id}",
                draggable: "false",
                alt: "",
                onerror: action(app, move |a, _| a.region_ready(region_id, false)),
                onload: move |_| {
                    let a = ready_app.clone();
                    spawn(async move {
                        let ready = document::eval(
                                "const img=document.querySelector('.region img'); if(!img) return false; await img.decode(); await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))); return img.isConnected;",
                            )
                            .join::<bool>()
                            .await
                            .unwrap_or(false);
                        a.region_ready(region_id, ready);
                    });
                },
            }
            if let Some(r) = rect {
                div {
                    class: "crop-outline",
                    style: "left:{r.x as f64/scale}px;top:{r.y as f64/scale}px;width:{r.w as f64/scale}px;height:{r.h as f64/scale}px",
                }
            }
            span { class: "region-hint",
                if let Some(r) = rect {
                    "{r.w} × {r.h} px"
                } else {
                    {tr("Выделите область мышью  ·  Esc для отмены")}
                }
            }
        }
    }
}
