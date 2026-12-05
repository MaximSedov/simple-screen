use super::{
    action,
    components::{
        button::{Button, ButtonSize, ButtonVariant},
        toggle_group::{ToggleGroup, ToggleItem},
    },
    icons::icon,
};
use crate::{
    app::App,
    editor::{Tool, COLORS},
    geometry::{Area, Point},
    preferences::tr,
};
use dioxus::prelude::*;
use std::{collections::HashSet, rc::Rc};

const TOOLS: [(Tool, &str, &str); 5] = [
    (Tool::Move, "move", "Выбор"),
    (Tool::Arrow, "arrow", "Стрелка"),
    (Tool::RoundedRect, "frame", "Рамка"),
    (Tool::Text, "text", "Текст"),
    (Tool::Blur, "blur", "Размытие"),
];
pub(super) fn render(app: &Rc<App>) -> Element {
    let ed = &app.editor;
    let tool = ed.tool.get();
    let index = TOOLS.iter().position(|(t, _, _)| *t == tool).unwrap();
    let style = ed.style.get();
    let color = ed.color.get();
    let (w, h) = ed
        .doc
        .borrow()
        .as_ref()
        .map(|d| d.size())
        .unwrap_or_default();
    let status = ed.status.borrow().clone();
    rsx! {
        main { class: "editor",
            header { class: "toolbar",
                h1 { {tr("Разметка")} }
                ToggleGroup {
                    horizontal: true,
                    pressed: Some(HashSet::from([index])),
                    aria_label: tr("Инструменты"),
                    on_pressed_change: action(
                        app,
                        |a, selected: HashSet<usize>| {
                            if let Some(&i) = selected.iter().next() {
                                a.guard(|| {
                                    a.editor.finish_caption()?;
                                    a.editor.select_tool(TOOLS[i].0);
                                    Ok(())
                                })
                            }
                        },
                    ),
                    for (i, (_, symbol, name)) in TOOLS.into_iter().enumerate() {
                        ToggleItem {
                            index: i,
                            key: "{symbol}",
                            aria_label: tr(name),
                            title: if symbol == "frame" { tr("Прямоугольник с закруглёнными углами") } else { tr(name) },
                            {icon(symbol)}
                            {tr(name)}
                        }
                    }
                }
                span { class: "dimensions", "{w} × {h} px" }
            }
            section {
                class: "inspector",
                aria_label: tr("Настройки инструмента"),
                if tool == Tool::Arrow {
                    ToggleGroup {
                        horizontal: true,
                        pressed: Some(HashSet::from([style])),
                        aria_label: tr("Форма стрелки"),
                        on_pressed_change: action(
                            app,
                            |a, styles: HashSet<usize>| {
                                if let Some(&i) = styles.iter().next() {
                                    a.editor.style.set(i)
                                }
                            },
                        ),
                        for (i, name) in ["Прямая", "Дуга", "Двойная"].into_iter().enumerate() {
                            ToggleItem { key: "{i}", index: i, {tr(name)} }
                        }
                    }
                }
                if matches!(tool, Tool::Text | Tool::Arrow | Tool::RoundedRect) {
                    div {
                        class: "palette",
                        role: "group",
                        aria_label: tr("Цвет"),
                        for (i, (name, [r, g, b])) in COLORS.into_iter().enumerate() {
                            Button {
                                key: "{i}",
                                class: "swatch",
                                variant: ButtonVariant::Ghost,
                                aria_label: tr(name),
                                title: tr(name),
                                aria_pressed: i == color,
                                style: "--swatch:rgb({r},{g},{b})",
                                onclick: action(
                                    app,
                                    move |a, _| {
                                        a.editor.color.set(i);
                                        if a.editor.anchor.get().is_some() {
                                            document::eval("document.getElementById('caption')?.focus()");
                                        }
                                    },
                                ),
                                span {}
                            }
                        }
                    }
                } else {
                    span { class: "muted",
                        if tool == Tool::Blur {
                            {tr("Обведите участок снимка мышью")}
                        } else {
                            {tr("Перетащите объект на новое место")}
                        }
                    }
                }
            }
            {surface(app)}
            footer { class: "editor-footer",
                Button {
                    variant: ButtonVariant::Ghost,
                    size: ButtonSize::Sm,
                    onclick: action(
                        app,
                        |a, _| {
                            a
                                .guard(|| {
                                    a.back();
                                    Ok(())
                                })
                        },
                    ),
                    {icon("back")}
                    {tr("К захвату")}
                }
                p { role: "status", {tr(&status)} }
                Button {
                    variant: ButtonVariant::Outline,
                    disabled: !ed.can_undo(),
                    onclick: action(
                        app,
                        |a, _| {
                            a
                                .guard(|| {
                                    a.editor.finish_caption()?;
                                    a.editor.undo();
                                    Ok(())
                                })
                        },
                    ),
                    {icon("undo")}
                    {tr("Отменить")}
                }
                Button {
                    variant: ButtonVariant::Outline,
                    onclick: action(app, |a, _| a.guard(|| a.copy())),
                    {icon("copy")}
                    {tr("Скопировать")}
                }
                Button { onclick: action(app, |a, _| a.guard(|| a.save())),
                    {icon("save")}
                    {tr("Сохранить PNG…")}
                }
            }
        }
    }
}

fn surface(app: &Rc<App>) -> Element {
    let ed = &app.editor;
    let binding = ed.doc.borrow();
    let Some(doc) = binding.as_ref() else {
        return rsx! {};
    };
    let view = ed.view(&doc.original);
    let scale_x = view.w as f64 / doc.original.w as f64;
    let scale_y = view.h as f64 / doc.original.h as f64;
    let image_style = format!(
        "left:{}px;top:{}px;width:{}px;height:{}px",
        view.x, view.y, view.w, view.h
    );
    let caption = ed.anchor.get();
    let [r, g, b] = COLORS[ed.color.get()].1;
    let revision = ed.revision.get();
    let coords = |e: &PointerEvent| {
        let p = e.element_coordinates();
        Point::new(p.x.round() as i32, p.y.round() as i32)
    };
    let cursor = match ed.tool.get() {
        Tool::Text => "text",
        Tool::Move => "grab",
        _ => "crosshair",
    };
    let motion_app = app.clone();
    rsx! {
        div {
            class: "canvas-slot",
            aria_label: tr("Холст снимка"),
            style: "cursor:{cursor}",
            onresize: action(
                app,
                |a, e: ResizeEvent| {
                    if let Ok(size) = e.get_content_box_size() {
                        let area = Area::new(
                            0,
                            0,
                            size.width.round() as i32,
                            size.height.round() as i32,
                        );
                        if a.editor.viewport.replace(area) != area {
                            a.editor.invalidate();
                        }
                    }
                },
            ),
            onpointerdown: action(
                app,
                move |a, e: PointerEvent| {
                    if e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Primary)
                    {
                        a.guard(|| a.editor.down(coords(&e)))
                    }
                },
            ),
            onpointermove: move |e: PointerEvent| {
                if motion_app.editor.motion(coords(&e)) {
                    motion_app.update()
                }
            },
            onpointerup: action(app, move |a, e: PointerEvent| a.guard(|| a.editor.up(coords(&e)))),
            onpointercancel: action(app, |a, _| a.editor.cancel_drag()),
            canvas {
                class: "preview",
                style: "{image_style}",
                "data-frame": "/screenshot/editor?v={revision}",
            }
            if let Some(bounds) = ed.selected_bounds() {
                div {
                    class: "selection-outline",
                    style: "left:{view.x as f64+bounds.x as f64*scale_x}px;top:{view.y as f64+bounds.y as f64*scale_y}px;width:{bounds.w as f64*scale_x}px;height:{bounds.h as f64*scale_y}px",
                }
            }
            if let Some(at) = caption {
                input {
                    key: "{at.x}-{at.y}",
                    id: "caption",
                    class: "inline-caption",
                    aria_label: tr("Текст"),
                    autocomplete: "off",
                    spellcheck: "false",
                    style: "left:{view.x as f64+at.x as f64*scale_x}px;top:{view.y as f64+at.y as f64*scale_y}px;max-width:{((doc.original.w-at.x) as f64*scale_x).max(1.0)}px;font-size:{32.0*scale_x.min(scale_y)}px;color:rgb({r},{g},{b})",
                    value: "{ed.draft.borrow()}",
                    onmounted: |e| async move {
                        let _ = e.set_focus(true).await;
                    },
                    onpointerdown: |e| e.stop_propagation(),
                    onpointerup: |e| e.stop_propagation(),
                    oninput: action(
                        app,
                        |a, e: FormEvent| {
                            a.editor.draft.replace(e.value());
                        },
                    ),
                    onkeydown: action(
                        app,
                        |a, e: KeyboardEvent| match e.key() {
                            Key::Enter => a.guard(|| a.editor.finish_caption()),
                            Key::Escape => a.editor.cancel_caption(),
                            _ => {}
                        },
                    ),
                }
            }
        }
    }
}
