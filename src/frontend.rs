use crate::preferences::{current, tr, Language, Preferences, Theme};
use crate::{
    app::App,
    components::{
        button::{Button, ButtonSize, ButtonVariant},
        toggle_group::{ToggleGroup, ToggleItem},
    },
    editor::{Tool, COLORS},
};
use dioxus::{
    desktop::{
        tao::{
            platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
            window::Icon,
        },
        wry::WebViewExtWindows,
        Config, LogicalSize, WindowBuilder,
    },
    prelude::*,
};
use std::{collections::HashSet, rc::Rc};

pub fn launch() {
    let icon = Icon::from_resource(crate::APP_ICON_ID, None).ok();
    let window = WindowBuilder::new()
        .with_title("Simple Screen")
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(600.0, 540.0))
        .with_min_inner_size(LogicalSize::new(520.0, 420.0));
    let mut config = Config::new()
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
        let mut webview_host = Default::default();
        unsafe { desktop.webview.controller().ParentWindow(&mut webview_host) }
            .map_err(|e| e.to_string())?;
        App::attach(
            desktop.window.hwnd() as _,
            webview_host.0.cast(),
            dioxus::core::schedule_update(),
        )
    });
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            return rsx! {main{role:"alert",{tr("Не удалось открыть интерфейс.")} " " {tr(&e)}}}
        }
    };
    let editing = app.editor.doc.borrow().is_some();
    let prefs = current();
    rsx! {
        style{ {include_str!("components/button.css")} }
        style{ {include_str!("components/toggle_group.css")} }
        style{ {include_str!("theme.css")} }
        div{class:"app-shell",lang:prefs.lang(),"data-theme":prefs.theme_id(), if editing {{editor(&app)}}else{{home(&app)}}}
    }
}
fn action<T: 'static>(app: &Rc<App>, f: impl Fn(&App, T) + 'static) -> impl FnMut(T) {
    let app = app.clone();
    move |event| {
        f(&app, event);
        app.update();
    }
}
fn home(app: &Rc<App>) -> Element {
    let keys = app.proposed.borrow().clone();
    let selected = app.recording.get();
    let notice = app.notice.borrow().clone();
    rsx! {main{class:"home",
        header{class:"brand",img{class:"brand-icon",src:include_str!(concat!(env!("OUT_DIR"),"/logo-uri.txt")),alt:"Simple Screen"} h1{{tr("Снимок экрана")}}}
        div{class:"capture-grid",
            for (i,(symbol,title)) in [("screen","Весь экран"),("region","Выбрать область")].into_iter().enumerate(){
                Button{key:"{symbol}",class:"capture",variant:if i==0{ButtonVariant::Primary}else{ButtonVariant::Outline},
                    onclick:action(app,move|a,_|a.guard(||a.capture(i))),
                    span{class:"capture-icon",{icon(symbol)}}span{class:"capture-title",{tr(title)}}kbd{"{keys[i]}"}
                }
            }
        }
        section{class:"settings",
            div{class:"settings-title",h2{{tr("Горячие клавиши")}}span{class:"muted",{tr("Нажмите сочетание, чтобы изменить")}}}
            for (i,title) in ["Весь экран","Выбранная область"].into_iter().enumerate(){
                div{class:"settings-row",key:"{i}",label{r#for:"key-{i}",{tr(title)}}
                    Button{id:"key-{i}",class:"shortcut",variant:ButtonVariant::Outline,
                        "aria-pressed":selected==Some(i),
                        onclick:action(app,move|a,_|a.start_recording(i)),
                        if selected==Some(i){{tr("Нажмите клавиши…")}}else{"{keys[i]}"}
                    }
                }
            }
            h2{class:"settings-subtitle",{tr("Интерфейс")}}
            div{class:"settings-row",label{r#for:"theme",{tr("Тема")}}
                select{id:"theme",value:current().theme_id(),onchange:action(app,|a,e:FormEvent|a.set_preferences(Preferences{theme:if e.value()=="dark"{Theme::Dark}else{Theme::Light},..current()})),
                    option{value:"light",selected:current().theme==Theme::Light,{tr("Светлая")}}
                    option{value:"dark",selected:current().theme==Theme::Dark,{tr("Тёмная")}}
                }
            }
            div{class:"settings-row",label{r#for:"language",{tr("Язык")}}
                select{id:"language",value:current().lang(),onchange:action(app,|a,e:FormEvent|a.set_preferences(Preferences{language:if e.value()=="en"{Language::English}else{Language::Russian},..current()})),
                    option{value:"ru",selected:current().language==Language::Russian,"Русский"}
                    option{value:"en",selected:current().language==Language::English,"English"}
                }
            }
        }
        footer{class:"home-footer",p{role:"status",if selected.is_some(){{tr("Нажмите сочетание. Esc отменяет запись.")}}else{{tr(&notice)}}}
            Button{variant:ButtonVariant::Secondary,onclick:action(app,|a,_|a.register(true)),{tr("Применить")}}
        }
    }}
}

const TOOLS: [(Tool, &str, &str); 4] = [
    (Tool::Move, "move", "Выбор"),
    (Tool::Arrow, "arrow", "Стрелка"),
    (Tool::Text, "text", "Текст"),
    (Tool::Blur, "blur", "Размытие"),
];
fn editor(app: &Rc<App>) -> Element {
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
    rsx! {main{class:"editor",
        header{class:"toolbar",h1{{tr("Разметка")}}
            ToggleGroup{horizontal:true, pressed:Some(HashSet::from([index])),aria_label:tr("Инструменты"),
                on_pressed_change:action(app,|a,selected:HashSet<usize>|if let Some(&i)=selected.iter().next(){a.guard(||{a.editor.finish_caption()?;a.editor.select_tool(TOOLS[i].0);Ok(())})}),
                for (i,(_,symbol,name)) in TOOLS.into_iter().enumerate(){
                    ToggleItem{index:i,key:"{symbol}",aria_label:tr(name), {icon(symbol)} {tr(name)}}
                }
            }
            span{class:"dimensions","{w} × {h} px"}
        }
        section{class:"inspector",aria_label:tr("Настройки инструмента"),
            if tool==Tool::Arrow{
                ToggleGroup{horizontal:true, pressed:Some(HashSet::from([style])),aria_label:tr("Форма стрелки"),
                    on_pressed_change:action(app,|a,styles:HashSet<usize>|if let Some(&i)=styles.iter().next(){a.editor.style.set(i)}),
                    for (i,name) in ["Прямая","Дуга","Двойная"].into_iter().enumerate(){ToggleItem{key:"{i}",index:i,{tr(name)}}}
                }
            }
            if matches!(tool,Tool::Text|Tool::Arrow){
                div{class:"palette",role:"group",aria_label:tr("Цвет"),
                    for (i,(name,[r,g,b])) in COLORS.into_iter().enumerate(){
                        Button{key:"{i}",class:"swatch",variant:ButtonVariant::Ghost,aria_label:tr(name),title:tr(name),aria_pressed:i==color,
                            style:"--swatch:rgb({r},{g},{b})",onclick:action(app,move|a,_|{a.editor.color.set(i);if a.editor.caption.anchor.get().is_some(){a.editor.caption.input.set_focus();crate::ui::redraw(a.editor.hwnd());}}),span{}}
                    }
                }
            }else{
                span{class:"muted",if tool==Tool::Blur{{tr("Обведите участок снимка мышью")}}else{{tr("Перетащите объект на новое место")}}}
            }
        }
        div{class:"canvas-slot",aria_label:tr("Холст снимка")}
        footer{class:"editor-footer",
            Button{variant:ButtonVariant::Ghost,size:ButtonSize::Sm,onclick:action(app,|a,_|a.guard(||{a.back();Ok(())})),{icon("back")} {tr("К захвату")}}
            p{role:"status",{tr(&status)}}
            Button{variant:ButtonVariant::Outline,disabled:!ed.can_undo(),onclick:action(app,|a,_|a.guard(||{a.editor.finish_caption()?;a.editor.undo();Ok(())})),{icon("undo")} {tr("Отменить")}}
            Button{variant:ButtonVariant::Outline,onclick:action(app,|a,_|a.guard(||a.copy())),{icon("copy")} {tr("Скопировать")}}
            Button{onclick:action(app,|a,_|a.guard(||a.save())),{icon("save")} {tr("Сохранить PNG…")}}
        }
    }}
}

fn icon(name: &str) -> Element {
    let path=match name{
        "screen"=>"M3 4h18v13H3z M9 21h6 M12 17v4",
        "region"=>"M8 3H3v5 M16 3h5v5 M3 16v5h5 M21 16v5h-5",
        "move"=>"M5 3l14 10-7 1-3 7z",
        "arrow"=>"M4 20L20 4 M9 4h11v11",
        "text"=>"M4 7V4h16v3 M12 4v16 M8 20h8",
        "blur"=>"M5 5h1v1H5z M11 5h1v1h-1z M17 5h1v1h-1z M5 11h1v1H5z M11 11h1v1h-1z M17 11h1v1h-1z M5 17h1v1H5z M11 17h1v1h-1z M17 17h1v1h-1z",
        "copy"=>"M9 8h11v13H9z M15 5V3H4v13h2",
        "save"=>"M4 3h12l4 4v14H4z M8 3v6h8V3 M8 21v-7h8v7",
        "undo"=>"M9 4L3 10l6 6 M4 10h10a6 6 0 0 1 3 11",
        _=>"M14 5l-7 7 7 7",
    };
    rsx! {svg{view_box:"0 0 24 24",fill:"none",stroke:"currentColor",stroke_width:"1.65",stroke_linecap:"round",stroke_linejoin:"round","aria-hidden":"true",path{d:path}}}
}
