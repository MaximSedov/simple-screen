use super::action;
use crate::{
    app::{App, Prompt},
    preferences::tr,
};
use dioxus::prelude::*;
use std::rc::Rc;

pub(super) fn render(app: &Rc<App>) -> Element {
    use dioxus_primitives::alert_dialog::*;
    let Some(prompt) = app.prompt.borrow().clone() else {
        return rsx! {};
    };
    let text = match &prompt {
        Prompt::Error(e) => tr(e),
        Prompt::Discard(_) => tr("Закрыть текущий снимок без сохранения правок?"),
    };
    rsx! {
        AlertDialogRoot {
            open: Some(true),
            class: "dialog-backdrop",
            on_open_change: action(
                app,
                |a, open: bool| {
                    if !open {
                        a.dismiss()
                    }
                },
            ),
            AlertDialogContent { class: "app-dialog",
                AlertDialogTitle { "Simple Screen" }
                AlertDialogDescription { {text} }
                AlertDialogActions { class: "dialog-actions",
                    match prompt {
                        Prompt::Error(_) => rsx! {
                            AlertDialogCancel { class: "dx-button", "data-size": "default", "data-style": "primary", "OK" }
                        },
                        Prompt::Discard(next) => rsx! {
                            AlertDialogCancel { class: "dx-button", "data-size": "default", "data-style": "outline",
                                {tr("Продолжить редактирование")}
                            }
                            AlertDialogAction {
                                class: "dx-button",
                                "data-size": "default",
                                "data-style": "primary",
                                on_click: action(app, move |a, _| a.confirm(next)),
                                {tr("Отбросить правки")}
                            }
                        },
                    }
                }
            }
        }
    }
}
