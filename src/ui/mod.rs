mod components;
mod dialog;
mod editor;
mod home;
mod icons;
mod region;
mod updates;

use crate::{
    app::App,
    platform::window::{HOME_HEIGHT, HOME_WIDTH},
    preferences::{current, tr, Theme},
};
use dioxus::{
    desktop::{
        tao::{
            platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
            window::Icon,
        },
        Config, LogicalSize, WindowBuilder,
    },
    prelude::*,
};
use std::rc::Rc;

pub fn launch() {
    let icon = Icon::from_resource(crate::APP_ICON_ID, None).ok();
    let window = WindowBuilder::new()
        .with_title("Simple Screen")
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(HOME_WIDTH, HOME_HEIGHT))
        .with_min_inner_size(LogicalSize::new(520.0, 420.0));
    let mut config = Config::new()
        .with_custom_head(format!(
            "<script>(()=>{{{}}})();</script><script>{}</script>",
            include_str!("components/focus-trap.js"),
            include_str!("surface.js")
        ))
        .with_window(window)
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color(if current().theme == Theme::Dark {
            (26, 22, 34, 255)
        } else {
            (249, 247, 252, 255)
        });
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
        config = config.with_data_directory(
            std::path::PathBuf::from(dir)
                .join("SimpleScreen")
                .join("WebView2"),
        );
    }
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(Root);
}

#[component]
fn Root() -> Element {
    let app = use_hook(|| {
        let desktop = dioxus::desktop::window();
        App::attach(desktop.window.hwnd() as _, dioxus::core::schedule_update())
    });
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            return rsx! {
                main { role: "alert",
                    {tr("Не удалось открыть интерфейс.")}
                    " "
                    {tr(&e)}
                }
            }
        }
    };
    let source = app.clone();
    dioxus::desktop::use_asset_handler("screenshot", move |req, responder| {
        let data = if req.uri().path() == "/screenshot/region" {
            source.pending.borrow().as_ref().map(|b| b.bmp())
        } else if req.uri().path() == "/screenshot/editor" {
            source.editor.preview_bytes().ok()
        } else {
            None
        };
        let response = dioxus::desktop::wry::http::Response::builder()
            .status(if data.is_some() { 200 } else { 404 })
            .header("Content-Type", "image/bmp")
            .header("Cache-Control", "no-store")
            .body(data.unwrap_or_default())
            .unwrap();
        responder.respond(response);
    });
    let selecting = app.pending.borrow().is_some();
    let editing = app.editor.doc.borrow().is_some();
    let prefs = current();
    rsx! {
        style { {include_str!("components/button.css")} }
        style { {include_str!("components/toggle_group.css")} }
        style { {include_str!("components/select.css")} }
        style { {include_str!("theme.css")} }
        div {
            class: "app-shell",
            lang: prefs.lang(),
            "data-theme": prefs.theme_id(),
            if selecting {
                {region::render(&app)}
            } else if editing {
                {editor::render(&app)}
            } else {
                {home::render(&app)}
            }
            {dialog::render(&app)}
        }
    }
}
fn action<T: 'static>(app: &Rc<App>, f: impl Fn(&App, T) + 'static) -> impl FnMut(T) {
    let app = app.clone();
    move |event| {
        f(&app, event);
        app.update();
    }
}
