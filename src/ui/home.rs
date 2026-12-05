use super::{
    action,
    components::{
        button::{Button, ButtonVariant},
        select::SettingChoice,
    },
    icons::icon,
    updates::UpdateCheck,
};
use crate::{
    app::App,
    preferences::{current, tr, Language, Preferences, Theme},
};
use dioxus::prelude::*;
use std::rc::Rc;

pub(super) fn render(app: &Rc<App>) -> Element {
    let prefs = current();
    let folder_label = prefs
        .save_folder
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| tr("Загрузки").to_owned());
    let keys = app.shortcuts.borrow().clone();
    let selected = app.recording.get();
    let notice = app.notice.borrow().clone();
    rsx! {
        main { class: "home",
            div { class: "capture-grid",
                for (i, (symbol, title)) in [("screen", "Весь экран"), ("region", "Выбрать область")]
                    .into_iter()
                    .enumerate()
                {
                    Button {
                        key: "{symbol}",
                        class: "capture",
                        variant: if i == 0 { ButtonVariant::Primary } else { ButtonVariant::Outline },
                        onclick: action(app, move |a, _| a.guard(|| a.capture(i))),
                        span { class: "capture-icon", {icon(symbol)} }
                        span { class: "capture-title", {tr(title)} }
                        kbd { "{keys[i]}" }
                    }
                }
            }
            section { class: "settings",
                div { class: "settings-title",
                    h2 { {tr("Горячие клавиши")} }
                    span { class: "muted",
                        {tr("Нажмите сочетание, чтобы изменить")}
                    }
                }
                for (i, title) in ["Весь экран", "Выбранная область"].into_iter().enumerate() {
                    div { class: "settings-row", key: "{i}",
                        label { r#for: "key-{i}", {tr(title)} }
                        Button {
                            id: "key-{i}",
                            class: "shortcut",
                            variant: ButtonVariant::Outline,
                            "aria-pressed": selected == Some(i),
                            onclick: action(app, move |a, _| a.start_recording(i)),
                            onblur: action(
                                app,
                                move |a, _| {
                                    if a.recording.get() == Some(i) {
                                        a.stop_recording()
                                    }
                                },
                            ),
                            onkeydown: action(
                                app,
                                move |a, e: KeyboardEvent| {
                                    if a.recording.get() == Some(i) {
                                        a.record_key(e)
                                    }
                                },
                            ),
                            onkeyup: action(app, move |a, e: KeyboardEvent| {
                                if a.recording.get() == Some(i) {
                                    a.record_key_release(e);
                                }
                            }),
                            if selected == Some(i) {
                                {tr("Нажмите клавиши…")}
                            } else {
                                "{keys[i]}"
                            }
                        }
                    }
                }
                h2 { class: "settings-subtitle", {tr("Интерфейс")} }
                SettingChoice {
                    id: "theme",
                    label: tr("Тема"),
                    selected: Some(prefs.theme_id()),
                    choices: [("light", tr("Светлая")), ("dark", tr("Тёмная"))],
                    on_change: action(
                        app,
                        |a, v| {
                            a
                                .set_preferences(Preferences {
                                    theme: if v == "dark" { Theme::Dark } else { Theme::Light },
                                    ..current()
                                })
                        },
                    ),
                }
                SettingChoice {
                    id: "language",
                    label: tr("Язык"),
                    selected: Some(prefs.lang()),
                    choices: [("ru", "Русский"), ("en", "English")],
                    on_change: action(
                        app,
                        |a, v| {
                            a
                                .set_preferences(Preferences {
                                    language: if v == "en" {
                                        Language::English
                                    } else {
                                        Language::Russian
                                    },
                                    ..current()
                                })
                        },
                    ),
                }
                h2 { class: "settings-subtitle", {tr("Экспорт")} }
                SettingChoice {
                    id: "after-export",
                    label: tr("После копирования или сохранения"),
                    selected: Some(if prefs.close_after_export { "close" } else { "keep" }),
                    choices: [
                        ("keep", tr("Оставлять открытым")),
                        ("close", tr("Закрывать редактор")),
                    ],
                    on_change: action(
                        app,
                        |a, v| {
                            a
                                .set_preferences(Preferences {
                                    close_after_export: v == "close",
                                    ..current()
                                })
                        },
                    ),
                }
                div { class: "settings-row",
                    div { class: "folder-label",
                        label { r#for: "save-folder", {tr("Папка для снимков")} }
                        span { class: "muted", title: "{folder_label}", "{folder_label}" }
                    }
                    div { class: "folder-buttons",
                        Button {
                            id: "save-folder",
                            variant: ButtonVariant::Outline,
                            onclick: action(app, |a, _| a.guard(|| a.choose_folder())),
                            {tr("Выбрать папку…")}
                        }
                        if prefs.save_folder.is_some() {
                            Button {
                                variant: ButtonVariant::Ghost,
                                title: tr("Сбросить папку"),
                                aria_label: tr("Сбросить папку"),
                                onclick: action(
                                    app,
                                    |a, _| {
                                        a
                                            .set_preferences(Preferences {
                                                save_folder: None,
                                                ..current()
                                            })
                                    },
                                ),
                                "×"
                            }
                        }
                    }
                }
            }
            footer { class: "home-footer",
                UpdateCheck {}
                p { role: "status",
                    if selected.is_some() {
                        {tr("Нажмите сочетание. Esc отменяет запись.")}
                    } else {
                        {tr(&notice)}
                    }
                }
            }
        }
    }
}
