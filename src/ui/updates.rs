use super::components::button::{Button, ButtonSize, ButtonVariant};
use crate::preferences::tr;
use dioxus::prelude::*;
use semver::Version;
use serde::Deserialize;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/MaximSedov/simple-screen/releases";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

#[derive(Clone, PartialEq, Debug)]
enum Check {
    Idle,
    Checking,
    Current,
    Available { tag: String, has_exe: bool },
    Failed,
}

fn compare(release: Release, installed: &str) -> Check {
    let tag = release.tag_name;
    let Ok(latest) = Version::parse(tag.strip_prefix('v').unwrap_or(&tag)) else {
        return Check::Failed;
    };
    let installed = Version::parse(installed).expect("Cargo package version");
    if latest.cmp_precedence(&installed).is_gt() {
        Check::Available {
            tag,
            has_exe: release
                .assets
                .iter()
                .any(|asset| asset.name == "simple-screen.exe"),
        }
    } else {
        Check::Current
    }
}

#[component]
pub fn UpdateCheck() -> Element {
    let mut state = use_signal(|| Check::Idle);
    let status = state();
    rsx! {
        div { class: "update-row",
            span { class: "muted",
                {tr("Версия")}
                " {VERSION}"
            }
            span { role: "status", class: "muted update-status",
                match status {
                    Check::Current => rsx! {
                        {tr("Установлена последняя версия.")}
                    },
                    Check::Failed => rsx! {
                        {tr("Не удалось проверить обновления.")}
                    },
                    Check::Available { ref tag, has_exe: true } => rsx! {
                        a { href: "{RELEASES}/download/{tag}/simple-screen.exe",
                            {tr("Скачать")}
                            " {tag} (.exe)"
                        }
                    },
                    Check::Available { ref tag, has_exe: false } => rsx! {
                        a { href: "{RELEASES}/tag/{tag}",
                            {tr("Открыть релиз")}
                            " {tag}"
                        }
                    },
                    _ => rsx! {},
                }
            }
            Button {
                id: "check-updates",
                size: ButtonSize::Sm,
                variant: ButtonVariant::Outline,
                disabled: status == Check::Checking,
                onclick: move |_| {
                    if state() == Check::Checking {
                        return;
                    }
                    state.set(Check::Checking);
                    spawn(async move {
                        let release = document::eval(
                                r#"
                                        const response = await fetch("https://api.github.com/repos/MaximSedov/simple-screen/releases/latest",
                                            {cache:"no-store", credentials:"omit", signal:AbortSignal.timeout(12000)});
                                        if (!response.ok) throw new Error("Release check failed");
                                        const {tag_name, assets} = await response.json();
                                        return {tag_name, assets:assets.map(({name})=>({name}))};
                                    "#,
                            )
                            .join::<Release>()
                            .await;
                        state.set(release.map(|r| compare(r, VERSION)).unwrap_or(Check::Failed));
                    });
                },
                if status == Check::Checking {
                    {tr("Проверка…")}
                } else {
                    {tr("Проверить обновления")}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(tag: &str, assets: &[&str]) -> Check {
        compare(
            Release {
                tag_name: tag.into(),
                assets: assets
                    .iter()
                    .map(|name| Asset {
                        name: (*name).into(),
                    })
                    .collect(),
            },
            "0.1.2",
        )
    }
    #[test]
    fn only_a_newer_release_with_a_windows_binary_offers_an_exe() {
        assert_eq!(
            check("v0.1.10", &["simple-screen.exe"]),
            Check::Available {
                tag: "v0.1.10".into(),
                has_exe: true
            }
        );
        assert_eq!(
            check("0.2.0", &["USER_GUIDE.md"]),
            Check::Available {
                tag: "0.2.0".into(),
                has_exe: false
            }
        );
        for tag in ["v0.1.1", "v0.1.2", "v0.1.2+local"] {
            assert_eq!(check(tag, &[]), Check::Current);
        }
        assert_eq!(check("invalid", &[]), Check::Failed);
    }
}
