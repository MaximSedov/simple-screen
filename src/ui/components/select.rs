use dioxus::prelude::*;
use dioxus_primitives::select::{
    Select, SelectItemIndicator, SelectList, SelectOption, SelectTrigger, SelectValue,
};

type ChoiceValue = &'static str;

#[component]
pub fn SettingChoice(
    id: &'static str,
    label: &'static str,
    selected: ReadSignal<Option<ChoiceValue>>,
    choices: [(ChoiceValue, &'static str); 2],
    on_change: Callback<ChoiceValue>,
) -> Element {
    rsx! {
        div { class: "settings-row",
            label { r#for: id, {label} }
            Select {
                class: "dx-select",
                value: Some(selected),
                on_value_change: move |value| {
                    if let Some(value) = value {
                        on_change.call(value)
                    }
                },
                SelectTrigger { id, class: "dx-select-trigger", aria_label: label,
                    SelectValue {}
                    svg {
                        class: "dx-select-expand-icon",
                        view_box: "0 0 24 24",
                        fill: "none",
                        stroke: "currentColor",
                        stroke_width: "1.7",
                        "aria-hidden": "true",
                        path { d: "m6 9 6 6 6-6" }
                    }
                }
                SelectList { class: "dx-select-list", aria_label: label,
                    for (index, (value, text)) in choices.into_iter().enumerate() {
                        SelectOption::<ChoiceValue> {
                            key: "{value}",
                            class: "dx-select-option",
                            index,
                            value,
                            text_value: text.to_owned(),
                            {text}
                            SelectItemIndicator {
                                span {
                                    class: "dx-select-check-icon",
                                    "aria-hidden": "true",
                                    "✓"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
