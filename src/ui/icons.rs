use dioxus::prelude::*;

pub(super) fn icon(name: &str) -> Element {
    let path = match name {
        "screen" => "M3 4h18v13H3z M9 21h6 M12 17v4",
        "region" => "M8 3H3v5 M16 3h5v5 M3 16v5h5 M21 16v5h-5",
        "move" => "M5 3l14 10-7 1-3 7z",
        "arrow" => "M4 20L20 4 M9 4h11v11",
        "text" => "M4 7V4h16v3 M12 4v16 M8 20h8",
        "frame" => "M7 4h10a4 4 0 0 1 4 4v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V8a4 4 0 0 1 4-4z",
        "blur" => "M5 5h1v1H5z M11 5h1v1h-1z M17 5h1v1h-1z M5 11h1v1H5z M11 11h1v1h-1z M17 11h1v1h-1z M5 17h1v1H5z M11 17h1v1h-1z M17 17h1v1h-1z",
        "copy" => "M9 8h11v13H9z M15 5V3H4v13h2",
        "save" => "M4 3h12l4 4v14H4z M8 3v6h8V3 M8 21v-7h8v7",
        "undo" => "M9 4L3 10l6 6 M4 10h10a6 6 0 0 1 3 11",
        _ => "M14 5l-7 7 7 7",
    };
    rsx! {
        svg {
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.65",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            path { d: path }
        }
    }
}
