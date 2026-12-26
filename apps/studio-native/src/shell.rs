//! The shell: the rail of tabs on the left, the telemetry bar on top with the
//! user, and the selected page between them (the web Studio's `StudioShell`).
//! A page, once opened, stays mounted and is only hidden, so a reply
//! streaming in it is not cut by switching away.

use std::{rc::Rc, time::Duration};

use nsh_base::{MenuEvent, alert_dialog, button, menu, menu_separator, theme};
use nsh_core::{keymap::When, prelude::*};

use crate::{
    api::{
        self,
        dto::{ModelState, StudioUser, format_bytes},
    },
    pages::{
        asr::asr_page, chat::chat_page, decide::decide_page, music::music_page,
        realtime::realtime_page, runtime::runtime_page, speech::speech_page, svg::svg_page,
        train::train_page, video::video_page,
    },
    store::{self, READY_GLOW_MS, Tab, active_job_count, active_user},
    ui::{
        controls::{
            self, AvatarSide, avatar, avatar_tint, ghost_icon_button, menu_entry, menu_heading,
            primary_button,
        },
        icons::{IconName, Tint, icon, spinning},
        logo, palette, parts, web,
    },
};

/// The whole surface under the window's title bar.
pub fn shell() -> impl IntoElement {
    // The notices' clock starts here, where its owner is the app's own.
    store::start_notice_clock();
    let new_user_open = signal(false);
    let renaming = signal(None::<StudioUser>);
    // The window's width in points, as the root is laid out: what the web
    // sizes in `vw` is a share of it.
    let viewport = signal(0.0_f32);
    // ⌘+Enter on the page that names it, from its text box alone: the web
    // Studio's textareas take it themselves. Elsewhere the key goes on as if
    // nothing were bound.
    let shortcut = nsh_core::element::on_key_with_handle(
        "mod+enter",
        KeyOptions {
            when: When::Always,
            ..Default::default()
        },
        move |_| {
            if store::page_text_focused().get() {
                page_shortcut();
            }
        },
    );
    effect(move || shortcut.set_pass_through(!store::page_text_focused().get()));
    view()
        .flex_row()
        .flex_1()
        .on_layout(move |bounds: &Bounds<Points>| viewport.set(bounds.size.width.0))
        .child(rail())
        .child(
            view()
                .flex_1()
                .flex_col()
                .child(header(new_user_open, renaming, viewport))
                .child(notice_banner())
                .child(model_notices())
                .child(pages()),
        )
        .child(when(new_user_open, move || new_user_dialog(new_user_open)))
        .child(when(
            move || renaming.with(Option::is_some),
            move || rename_user_dialog(renaming),
        ))
        .child(js_sandbox_page())
}

/// The page that runs JavaScript and TypeScript blocks (the web Studio's
/// browser worker, here a web view of one pixel, bound once and ready once
/// it has loaded; see `store::run_code`).
fn js_sandbox_page() -> impl IntoElement {
    let view_ref = element_ref();
    store::attach_js_sandbox(view_ref);
    web_view_html(
        crate::api::sandbox::SANDBOX_HTML.to_owned(),
        Some("https://tensa.sandbox/"),
    )
    .size(px(1.0))
    .opacity(0.0)
    // Only its own origin: the page may go nowhere, so a script cannot leave.
    .allow_navigation(["tensa.sandbox"])
    .element_ref(&view_ref)
    .on_load(|_: &WebNavigation| {
        store::js_sandbox_ready().set(store::JsSandboxReady(true));
    })
}

/// ⌘+Enter on the page that names it: compose, generate, or say the text as
/// the live stream (the `VoxCPM` text box's own, as the web Studio's).
fn page_shortcut() {
    match store::tab().get() {
        Tab::Music => {
            let _ = crate::store::music::generate();
        }
        Tab::Video => {
            let _ = crate::store::video::generate();
        }
        Tab::Speech if crate::store::speech::takes_shortcut() => {
            let _ = crate::store::speech::generate_live();
        }
        _ => {}
    }
}

fn rail() -> impl IntoElement {
    view()
        // The web's `w-[68px]`, on `#F2EFE7` — `#181816` at night.
        .w(px(68.0))
        .flex_col()
        .items_center()
        .py_3()
        .bg(AdaptiveColor::rgb(0x00F2_EFE7, 0x0018_1816))
        .border_r_1()
        .border_r_color(move || theme().border)
        .child(logo_button())
        .child(
            view()
                .flex_1()
                .flex_col()
                .items_center()
                .gap_1()
                .children(Tab::ALL.into_iter().map(rail_item)),
        )
        .child(theme_button())
}

/// The theme's toggle, as the web's: the sun while dark and the moon while
/// light, named for where it goes.
fn theme_button() -> impl IntoElement {
    let dark = move || dark();
    button()
        .on_press(store::toggle_appearance)
        .accessibility_label(move || {
            SharedString::from(if dark() {
                "Switch to light theme"
            } else {
                "Switch to dark theme"
            })
        })
        // The web's: `mt-2 h-9 w-9 rounded-xl border border-[#E5E2D9]
        // bg-white/70`, `#222220` at night, its glyph `#57544C`, `#A3A199`.
        .mt_2()
        .size(px(36.0))
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border)
        .bg(AdaptiveColor {
            light: Hsla::white().opacity(0.7),
            dark: AdaptiveColor::rgb(0x0022_2220, 0x0022_2220).light,
        })
        .child(
            icon()
                .name(move || {
                    if dark() {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    }
                })
                .size(16.0)
                .tint(move || Tint::from(AdaptiveColor::rgb(0x0057_544C, 0x00A3_A199))),
        )
}

/// The logo, a button back to the Chat as the web Studio's rail makes it.
fn logo_button() -> impl IntoElement {
    button()
        .on_press(|| store::select(Tab::Chat))
        .accessibility_label("Tensa Studio")
        // The web's: `mb-3 h-10 w-10`, so the tabs start 12 under it.
        .mb_3()
        .size(px(40.0))
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .active(|s| s.opacity(0.7))
        .child(logo::logo(36.0))
}

fn rail_item(tab: Tab) -> impl IntoElement {
    let selected = move || store::tab().with(|current| *current == tab);
    // The web's active item: `#C66545` by day, `#E89174` at night, on a wash
    // of the brand's orange.
    let foreground = move || {
        if selected() {
            palette::accent_deep()
        } else {
            theme().muted_foreground
        }
    };
    let jobs_active =
        move || tab == Tab::Runtime && store::jobs().with(|jobs| active_job_count(jobs)) > 0;
    button()
        .disabled(move || !tab.available())
        .disabled_style(|s| s.opacity(0.35))
        .on_press(move || store::select(tab))
        // The web's: `h-12 w-13 rounded-xl`, its glyph 18, its label `mt-0.5
        // text-[10px] leading-none`.
        .w(px(52.0))
        .h(px(48.0))
        .flex_col()
        .items_center()
        .justify_center()
        .relative()
        .rounded(px(12.0))
        .active(|s| s.opacity(0.7))
        .style_when(selected, |s| s.bg(theme().primary.opacity(0.15)))
        .accessibility_label(tab.label())
        .child(
            icon()
                .name(icon_for(tab))
                .size(18.0)
                .tint(move || Tint::from(foreground())),
        )
        .child(
            view().mt_0p5().child(
                text(tab.label())
                    .text_size(px(10.0))
                    .line_height(px(10.0))
                    .text_color(foreground),
            ),
        )
        // The work in flight shows on the Runtime item, as a pulsing dot.
        .child(when(jobs_active, move || job_dot(jobs_active)))
}

/// A small dot in the corner of the rail item, pulsing while `active` says
/// there is work: the web Studio's `animate-pulse` dot.
fn job_dot(active: impl Fn() -> bool + 'static) -> impl IntoElement {
    let bright = signal(true);
    let pulsing = bright;
    drop(spawn(async move {
        while active() {
            pulsing.set(!pulsing.get_untracked());
            timer(Duration::from_millis(600)).await;
        }
    }));
    view()
        .absolute()
        .top(px(6.0))
        .right(px(8.0))
        .size(px(8.0))
        .rounded(px(4.0))
        .bg(move || theme().primary)
        .opacity(move || if bright.get() { 1.0 } else { 0.35_f32 })
        .test_id("runtime-job-dot")
        .label("Jobs running")
}

fn icon_for(tab: Tab) -> IconName {
    match tab {
        Tab::Chat => IconName::Chat,
        Tab::Realtime => IconName::Radio,
        Tab::Decide => IconName::Scale,
        Tab::Speech => IconName::AudioLines,
        Tab::Transcribe => IconName::Mic,
        Tab::Music => IconName::Music,
        Tab::Video => IconName::Film,
        Tab::Svg => IconName::Shapes,
        Tab::Train => IconName::Flame,
        Tab::Runtime => IconName::Cpu,
    }
}

fn header(
    new_user_open: Signal<bool>,
    renaming: Signal<Option<StudioUser>>,
    viewport: Signal<f32>,
) -> impl IntoElement {
    let has_status = move || store::runtime().with(|state| state.status.is_some());
    // The web's: the brand, the device and its memory at the left; the
    // resident models and the user at the right, between them what is left.
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(44.0))
        .px_4()
        .gap_3()
        // The web's `bg-[#FAF9F5]/95`, `#161614` at night: a shade above
        // the page, under the band.
        .bg(AdaptiveColor::rgb(0x00FA_F9F5, 0x0016_1614))
        .border_b_1()
        .border_b_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .min_w_0()
                .child(brand())
                // The web's hairline between the brand and the device.
                .child(view().w(px(1.0)).h(px(14.0)).bg(move || theme().border))
                // As the web's: the device and its memory while the server
                // says how it is, the wordmark alone until it does.
                .child(when(has_status, move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(device_label())
                        .child(tier_pill())
                        .child(memory_bar())
                }))
                .child(when(
                    move || !has_status(),
                    || {
                        text("Tensa Studio")
                            .text_xs()
                            .text_color(move || theme().muted_foreground)
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2p5()
                // As the web's: the pills take no more than a share of the
                // window (`max-w-[46vw]`), and scroll sideways past it, so
                // the rest of the bar keeps its place however many models
                // are resident. The share is of the window, in points: a
                // share of this group would be a share of what the pills
                // themselves make it, and the scroll view would keep a
                // frame narrower than its content.
                .child(
                    scroll()
                        .horizontal()
                        .scrollbar(nsh_core::ScrollbarSetting::Hidden)
                        .max_w(move || px(viewport.get() * 0.46))
                        .child(model_pills()),
                )
                .child(user_menu(new_user_open, renaming)),
        )
}

/// The wordmark, as the web's header writes it: `Tensa` at 13 points,
/// semibold and tight, then `STUDIO` at 11, medium, wide and upper.
fn brand() -> impl IntoElement {
    view()
        .flex_row()
        .items_baseline()
        .gap_1()
        // The web Studio's brand is `select-none`.
        .select_none()
        .child(
            text("Tensa")
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .letter_spacing(px(-0.325))
                .text_color(move || theme().foreground),
        )
        .child(
            text("STUDIO")
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .letter_spacing(px(0.275))
                .text_color(AdaptiveColor::rgb(0x008C_897F, 0x008E_8C84)),
        )
}

fn device_label() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        // The web's `h-2 w-2 rounded-full bg-emerald-500` before the name.
        .child(view().size(px(8.0)).rounded(px(4.0)).bg(palette::emerald))
        .child(
            text(move || {
                store::runtime().with(|state| {
                    state.status.as_ref().map_or_else(
                        || "no server".to_owned(),
                        |status| status.device_name.clone(),
                    )
                })
            })
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || theme().foreground),
        )
}

/// The backend's name in a pill, as the web's header: the Metal tier when
/// the server names one, else the backend (`rounded-md border px-1.5
/// py-0.5 font-mono text-[10px] uppercase`); nothing until the server says.
fn tier_pill() -> impl IntoElement {
    let tier = move || {
        store::runtime().with(|state| {
            state.status.as_ref().map(|status| {
                status
                    .metal_tier
                    .clone()
                    .unwrap_or_else(|| status.backend.clone())
                    .to_uppercase()
            })
        })
    };
    when(
        move || tier().is_some(),
        move || {
            let tier = tier().unwrap_or_default();
            view()
                .px_1p5()
                .py_0p5()
                .rounded(px(6.0))
                .border_1()
                .border_color(palette::border())
                .bg(move || AdaptiveColor::rgb(0x00F2_EFE7, 0x0022_2220))
                .child(
                    text(tier)
                        .text_size(px(10.0))
                        .font_family(parts::MONO)
                        .text_color(move || AdaptiveColor::rgb(0x0057_564F, 0x00A3_A199)),
                )
        },
    )
}

/// The device's memory: a bar of what is held, and the figures, as the web
/// Studio's header shows them (`gap-2`: a bar 96 by 6, the figures in the
/// monospace face at 11 points).
#[allow(clippy::cast_precision_loss)] // a ratio of byte counts
fn memory_bar() -> impl IntoElement {
    let fraction = move || {
        store::runtime().with(|state| {
            state.status.as_ref().map_or(0.0, |status| {
                if status.memory_budget_bytes == 0 {
                    0.0
                } else {
                    status.device_allocated_bytes as f32 / status.memory_budget_bytes as f32
                }
            })
        })
    };
    let used = move || {
        store::runtime().with(|state| {
            state.status.as_ref().map_or_else(String::new, |status| {
                format!(
                    "{} / {}",
                    format_bytes(status.device_allocated_bytes),
                    format_bytes(status.memory_budget_bytes)
                )
            })
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .w(px(96.0))
                .h(px(6.0))
                .rounded_full()
                .overflow_hidden()
                .bg(palette::border())
                .child(
                    view()
                        .h_full()
                        .w(move || px(96.0 * fraction().clamp(0.0, 1.0)))
                        .rounded_full()
                        .bg(move || {
                            let used = fraction();
                            if used >= 0.85 {
                                AdaptiveColor::rgb(0x00EF_4444, 0x00F8_7171)
                            } else if used >= 0.65 {
                                AdaptiveColor::rgb(0x00F5_9E0B, 0x00FB_BF24)
                            } else {
                                palette::accent()
                            }
                        }),
                ),
        )
        .child(
            text(used)
                .text_size(px(11.0))
                .font_family(parts::MONO)
                .text_color(AdaptiveColor::rgb(0x006B_6A64, 0x00A3_A199)),
        )
}

fn model_pills() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(when(
            || store::runtime().with(|state| store::resident_models(state).is_empty()),
            || {
                text("On-demand · 0 resident")
                    .text_size(px(11.0))
                    .text_color(palette::text_subtle())
            },
        ))
        .child(each(
            || {
                store::runtime().with(|state| {
                    store::resident_models(state)
                        .into_iter()
                        .map(|model| (model.descriptor.id.clone(), model.state, model.pinned))
                        .collect::<Vec<_>>()
                })
            },
            |(id, _, _)| id.clone(),
            |model, _| model_pill(model),
        ))
}

/// A model in the header as the web Studio's pill: amber and counting while
/// it loads, grey and turning while it unloads, green once ready (a check
/// for a moment after it became so), with the way to unload it.
fn model_pill(model: ReadSignal<(String, ModelState, bool)>) -> impl IntoElement {
    let loading = move || model.with(|(_, state, _)| *state == ModelState::Loading);
    let unloading = move || model.with(|(_, state, _)| *state == ModelState::Unloading);
    let ready = move || model.with(|(_, state, _)| *state == ModelState::Ready);
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(when(loading, move || loading_pill(model)))
        .child(when(unloading, move || unloading_pill(model)))
        .child(when(ready, move || ready_pill(model)))
}

/// How a pill is tinted, as the web Studio's classes give it by
/// appearance: its line's color and how much of it, its fill's, and its
/// words'.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PillLook {
    /// The line round it.
    line: AdaptiveColor,
    /// Its fill.
    fill: AdaptiveColor,
    /// Its words and its glyphs.
    ink: AdaptiveColor,
}

/// A color at `light` of itself by day and `dark` by night.
fn share(color: AdaptiveColor, light: f32, dark: f32) -> AdaptiveColor {
    AdaptiveColor::new(color.light.opacity(light), color.dark.opacity(dark))
}

/// Tailwind's `amber-500`: the pill's tint by day while it loads.
fn amber_500() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00F5_9E0B, 0x00F5_9E0B)
}

/// Tailwind's `emerald-500`: the ready pill's tint and its dot.
fn emerald_500() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0010_B981, 0x0010_B981)
}

/// The loading pill: `border-amber-500/45 bg-amber-500/12 text-amber-800`
/// by day, `border-amber-400/40 bg-amber-500/15 text-amber-200` by night.
fn loading_look() -> PillLook {
    PillLook {
        line: share(AdaptiveColor::rgb(0x00F5_9E0B, 0x00FB_BF24), 0.45, 0.40),
        fill: share(amber_500(), 0.12, 0.15),
        ink: AdaptiveColor::rgb(0x0092_400E, 0x00FD_E68A),
    }
}

/// The unloading pill: `border-[#D4D0C4] bg-[#F2EFE7] text-[#6B6A64]` by
/// day, `border-[#343430] bg-[#222220] text-[#9E9C94]` by night.
fn unloading_look() -> PillLook {
    PillLook {
        line: AdaptiveColor::rgb(0x00D4_D0C4, 0x0034_3430),
        fill: AdaptiveColor::rgb(0x00F2_EFE7, 0x0022_2220),
        ink: AdaptiveColor::rgb(0x006B_6A64, 0x009E_9C94),
    }
}

/// The ready pill: `border-emerald-600/30 bg-emerald-500/10 text-emerald-700`
/// by day, `border-emerald-500/30 bg-emerald-500/15 text-emerald-300` by
/// night.
fn ready_look() -> PillLook {
    PillLook {
        line: share(AdaptiveColor::rgb(0x0005_9669, 0x0010_B981), 0.30, 0.30),
        fill: share(emerald_500(), 0.10, 0.15),
        ink: AdaptiveColor::rgb(0x0004_7857, 0x006E_E7B7),
    }
}

/// The ready pill for a moment after it became so:
/// `border-emerald-500/70 bg-emerald-500/20 text-emerald-800` by day,
/// `border-emerald-400/70 bg-emerald-500/25 text-emerald-200` by night.
fn just_ready_look() -> PillLook {
    PillLook {
        line: share(AdaptiveColor::rgb(0x0010_B981, 0x0034_D399), 0.70, 0.70),
        fill: share(emerald_500(), 0.20, 0.25),
        ink: AdaptiveColor::rgb(0x0006_5F46, 0x00A7_F3D0),
    }
}

/// A pill's frame: rounded full, its line and its fill, read again as it glows.
fn pill_frame(look: Rc<dyn Fn() -> PillLook>) -> View {
    let fill = {
        let look = Rc::clone(&look);
        move || look().fill
    };
    let line = move || look().line;
    view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .py_0p5()
        .flex_shrink_0()
        .rounded(px(999.0))
        .border_1()
        .border_color(line)
        .bg(fill)
}

/// When the model's current load began, in unix milliseconds: the notice's
/// start, else what the runtime said of it, else now.
fn model_started_at(model_id: &str) -> u64 {
    store::runtime().with(|state| {
        state
            .notices
            .iter()
            .find(|notice| notice.model_id == model_id)
            .map(|notice| notice.started_at_ms)
            .or_else(|| {
                state
                    .models
                    .iter()
                    .find(|model| model.descriptor.id == model_id)
                    .and_then(|model| model.loading_started_at_unix_ms)
            })
            .unwrap_or_else(api::dto::unix_millis)
    })
}

/// Whether the model's load is its first since the server started.
fn model_first_load(model_id: &str) -> bool {
    store::runtime().with(|state| {
        state
            .notices
            .iter()
            .find(|notice| notice.model_id == model_id)
            .map_or_else(
                || {
                    state
                        .models
                        .iter()
                        .find(|model| model.descriptor.id == model_id)
                        .is_none_or(|model| model.load_count.unwrap_or(0) == 0)
                },
                |notice| notice.first_load,
            )
    })
}

/// How long the model has been loading, in whole seconds, by the clock
/// that moves while it does.
fn model_elapsed_secs(model_id: &str) -> u64 {
    store::notice_clock()
        .get()
        .saturating_sub(model_started_at(model_id))
        / 1000
}

/// The loading pill: a spinner, the model, and `加载中 {n}s` (`首次启动`
/// on its first load) counting as the web Studio's does.
fn loading_pill(model: ReadSignal<(String, ModelState, bool)>) -> impl IntoElement {
    let look = loading_look();
    let model_id = move || model.with(|(id, _, _)| id.clone());
    pill_frame(Rc::new(move || look))
        .child(spinning(
            IconName::LoaderCircle,
            12.0,
            AdaptiveColor::rgb(0x00D9_7757, 0x00FC_D34D),
        ))
        .child(pill_name(model_id, move || look.ink))
        .child(
            // `rounded-full bg-amber-500/15 px-1.5 py-0.2 font-mono text-[10px]
            // text-amber-900 dark:bg-amber-400/15 dark:text-amber-100`.
            view()
                .rounded(px(999.0))
                .px_1p5()
                .bg(share(
                    AdaptiveColor::rgb(0x00F5_9E0B, 0x00FB_BF24),
                    0.15,
                    0.15,
                ))
                .child(
                    text(move || {
                        let id = model_id();
                        let word = if model_first_load(&id) {
                            "首次启动"
                        } else {
                            "加载中"
                        };
                        SharedString::from(format!("{word} {}s", model_elapsed_secs(&id)))
                    })
                    .text_size(px(10.0))
                    .font_family(parts::MONO)
                    .text_color(AdaptiveColor::rgb(0x0078_350F, 0x00FE_F3C7)),
                ),
        )
}

/// The unloading pill: a spinner, the model, and `卸载中`.
fn unloading_pill(model: ReadSignal<(String, ModelState, bool)>) -> impl IntoElement {
    let look = unloading_look();
    let model_id = move || model.with(|(id, _, _)| id.clone());
    pill_frame(Rc::new(move || look))
        .child(spinning(IconName::LoaderCircle, 12.0, look.ink))
        .child(pill_name(model_id, move || look.ink))
        .child(
            text("卸载中")
                .text_size(px(10.0))
                .text_color(move || look.ink.opacity(0.8)),
        )
}

/// A pill's model, at 11 points medium in the pill's ink.
fn pill_name(
    model_id: impl Fn() -> String + 'static,
    ink: impl Fn() -> AdaptiveColor + 'static,
) -> impl IntoElement {
    text(move || SharedString::from(model_id()))
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
}

/// Whether the model became ready a moment ago, so its pill still glows.
fn model_just_ready(model_id: &str) -> bool {
    let now = store::notice_clock().get();
    store::runtime().with(|state| {
        state
            .ready_at_ms
            .get(model_id)
            .is_some_and(|ready_at| now.saturating_sub(*ready_at) < READY_GLOW_MS)
    })
}

/// The ready pill: a dot (a check while it glows), the model, its pin, and
/// the way to unload it.
fn ready_pill(model: ReadSignal<(String, ModelState, bool)>) -> impl IntoElement {
    let model_id = move || model.with(|(id, _, _)| id.clone());
    let glowing = move || model_just_ready(&model_id());
    // The pill glows for a moment after the model became ready.
    let look: Rc<dyn Fn() -> PillLook> = Rc::new(move || {
        if glowing() {
            just_ready_look()
        } else {
            ready_look()
        }
    });
    let ink: Rc<dyn Fn() -> AdaptiveColor> = Rc::new({
        let look = Rc::clone(&look);
        move || look().ink
    });
    pill_frame(look)
        .child(when(glowing, move || {
            // `CheckCircle2 text-emerald-600 dark:text-emerald-300`.
            icon()
                .name(IconName::CheckCircle)
                .size(12.0)
                .tint(move || Tint::from(AdaptiveColor::rgb(0x0005_9669, 0x006E_E7B7)))
        }))
        .child(when(
            move || !glowing(),
            // `h-1.5 w-1.5 rounded-full bg-emerald-500`.
            move || view().size(px(6.0)).rounded(px(3.0)).bg(emerald_500()),
        ))
        // The model alone says it is ready (the green does); its pin is
        // said small, as the web's.
        .child(pill_name(model_id, {
            let ink = Rc::clone(&ink);
            move || ink()
        }))
        .child(when(move || model.with(|(_, _, pinned)| *pinned), {
            let ink = Rc::clone(&ink);
            move || {
                // `text-[9px] uppercase opacity-75`.
                text("PIN").text_size(px(9.0)).text_color({
                    let ink = Rc::clone(&ink);
                    move || ink().opacity(0.75)
                })
            }
        }))
        // `rounded-full p-0.5 hover:bg-emerald-600/20` round a 12-point
        // glyph in the pill's ink: 16 on a side.
        .child(
            button()
                .on_press(move || store::unload_model(Some(&model_id())))
                .accessibility_label(move || SharedString::from(format!("Unload {}", model_id())))
                .size(px(16.0))
                .items_center()
                .justify_center()
                .rounded(px(999.0))
                .hover(|s| s.bg(AdaptiveColor::rgb(0x0005_9669, 0x0005_9669).opacity(0.2)))
                .child(icon().name(IconName::Power).size(12.0).tint({
                    let ink = Rc::clone(&ink);
                    move || Tint::from(ink())
                })),
        )
}

fn user_menu(
    new_user_open: Signal<bool>,
    renaming: Signal<Option<StudioUser>>,
) -> impl IntoElement {
    // Read as the active user changes: the avatar is whoever is active.
    let name = move || active_user().map_or_else(|| "Default".to_owned(), |user| user.name);
    let color = move || {
        active_user().map_or_else(palette::accent, |user| {
            AdaptiveColor::from(avatar_tint(&user.avatar_color).light)
        })
    };
    // The app owns the menu's open state, so a row's action can close it.
    let open = signal(false);
    menu()
        .open(move || Some(open.get()))
        .on_open_change(move |event: &MenuEvent| {
            if let MenuEvent::OpenChange(next, _) = event {
                open.set(*next);
                if *next {
                    drop(spawn(store::load_users()));
                }
            }
        })
        .offset(px(4.0))
        .popup_style(|s| {
            s.p_1()
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_md()
        })
        // The web's trigger: the user's avatar, their name, and a chevron.
        .trigger(
            button()
                .accessibility_label(move || SharedString::from(name()))
                .accessibility_description(
                    "Switch or manage Studio users (supports concurrent multi-user Chat)",
                )
                .px_2p5()
                .py_1()
                .rounded(px(999.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().card)
                .active(|s| s.bg(move || theme().accent))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(avatar(AvatarSide::Switcher, color, name))
                        .child(
                            text(name)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .max_w(px(110.0))
                                .number_of_lines(1)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            icon()
                                .name(IconName::ChevronDown)
                                .size(12.0)
                                .tint(move || Tint::from(theme().muted_foreground)),
                        ),
                ),
        )
        .child(menu_heading("Studio Users"))
        .child(
            text("Isolated chats & settings per user (multi-tab ready)")
                .text_size(px(10.0))
                .px_2()
                .pb_1()
                .text_color(move || theme().muted_foreground),
        )
        .child(user_error_line())
        .child(each(
            || {
                store::users()
                    .with(|users| users.iter().map(|user| user.id.clone()).collect::<Vec<_>>())
            },
            Clone::clone,
            move |id, _| user_row(id, renaming, open),
        ))
        .child(
            menu_separator()
                .h(px(1.0))
                .my_1()
                .bg(move || theme().border),
        )
        .child(menu_entry("New user…", move || {
            open.set(false);
            new_user_open.set(true);
        }))
}

/// The last error of the users' actions, in the menu in red until the next
/// switch or create, as the web Studio's menu shows it.
fn user_error_line() -> impl IntoElement {
    when(
        move || store::user_error().with(|error| error.0.is_some()),
        move || {
            view()
                .mx_1()
                .mb_1()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .border_1()
                .border_color(move || theme().destructive.opacity(0.3))
                .bg(move || theme().destructive.opacity(0.1))
                .child(
                    text(move || {
                        SharedString::from(
                            store::user_error().with(|error| error.0.clone().unwrap_or_default()),
                        )
                    })
                    .text_size(px(11.0))
                    .text_color(move || theme().destructive),
                )
        },
    )
}

fn user_row(
    id: ReadSignal<String>,
    renaming: Signal<Option<StudioUser>>,
    menu_open: Signal<bool>,
) -> impl IntoElement {
    let user =
        move || store::users().with(|users| users.iter().find(|user| user.id == id.get()).cloned());
    let current = move || store::config().with(|config| config.user_id == id.get());
    let dot = move || {
        user().map_or(AdaptiveColor::TRANSPARENT, |user| {
            AdaptiveColor::from(avatar_tint(&user.avatar_color).light)
        })
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded_md()
        .style_when(current, |s| s.bg(theme().accent.opacity(0.15)))
        // As the web's row: the user's avatar with its initial.
        .child(avatar(AvatarSide::Row, dot, move || {
            user().map_or_else(String::new, |user| user.name)
        }))
        .child(
            button()
                .on_press(move || {
                    if let Some(user) = user() {
                        // The user shown changes: the menu goes.
                        menu_open.set(false);
                        store::select_user(&user);
                    }
                })
                .accessibility_label(move || {
                    SharedString::from(format!(
                        "Switch to {}",
                        user().map_or_default(|user| user.name)
                    ))
                })
                .flex_col()
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    text(move || SharedString::from(user().map_or_default(|user| user.name)))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        SharedString::from(user().map_or_else(String::new, |user| {
                            format!("{} chats · {}", user.conversation_count, user.id)
                        }))
                    })
                    .text_size(px(10.0))
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(row_glyph_button(
            IconName::Pencil,
            move || {
                SharedString::from(format!(
                    "Rename {}",
                    user().map_or_else(|| "user".to_owned(), |user| user.name)
                ))
            },
            move || {
                if let Some(user) = user() {
                    // The dialog takes over; the menu goes.
                    menu_open.set(false);
                    renaming.set(Some(user));
                }
            },
        ))
        .child(when(
            move || id.get() != DEFAULT_USER_ID,
            move || {
                row_glyph_button(
                    IconName::Trash,
                    || SharedString::from("Delete user and their chats"),
                    move || confirm_delete_user(&id.get_untracked()),
                )
            },
        ))
}

/// Deleting a user takes every chat of theirs with no way back, so it asks
/// first (the web's menu does not: one press on its row's bin is enough).
fn confirm_delete_user(id: &str) {
    let id = id.to_owned();
    drop(spawn(async move {
        let answer = alert_dialog()
            .title("Delete this user?")
            .description("Their chats and settings go with them, from the server as well.")
            .cancel("cancel", "Cancel")
            .destructive("delete", "Delete")
            .show()
            .await;
        if matches!(answer, Ok(answer) if answer.action.as_deref() == Some("delete")) {
            store::delete_user(&id);
        }
    }));
}

/// A small square button of one glyph on the surface, named by `label`.
fn row_glyph_button(
    name: IconName,
    label: impl Fn() -> SharedString + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .size(px(26.0))
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .active(|s| s.bg(move || theme().accent))
        .accessibility_label(label)
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(theme().muted_foreground)),
        )
}

/// The user that cannot go: the server's own profile.
const DEFAULT_USER_ID: &str = "default";

fn new_user_dialog(open: Signal<bool>) -> impl IntoElement {
    let name = signal(String::new());
    let color = store::new_user_color();
    let create = move || {
        if store::create_user(&name.get_untracked(), &color.get_untracked()) {
            // The next one starts on the color after, as the web Studio's form.
            color.set(store::next_avatar_color().to_owned());
            open.set(false);
        }
    };
    web::form_dialog(
        "Add New User",
        move || open.set(false),
        view()
            .flex_col()
            .gap_4()
            // As the web's form: Enter sends it, and a blank name cannot.
            .child(
                controls::input_bound(move || name.get(), move |text| name.set(text))
                    .placeholder("e.g. Alice, Team...")
                    .label("Name")
                    .submit_behavior(SubmitBehavior::Submit)
                    .on_submit(move |_: &str| create())
                    .w_full(),
            )
            .child(color_swatches(color))
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .justify_end()
                    .child(web::card_button(
                        web::Look::Fill,
                        "Add",
                        Some(IconName::Plus),
                        move || name.with(|name| name.trim().is_empty()),
                        create,
                    )),
            ),
    )
}

/// The avatar's colors to choose from, as the web Studio's new-user form:
/// one swatch each, the chosen one ringed.
fn color_swatches(color: Signal<String>) -> impl IntoElement {
    view().flex_row().items_center().gap_1p5().children(
        store::AVATAR_PALETTE
            .iter()
            .map(|swatch| color_swatch(swatch, color)),
    )
}

/// One swatch of the avatar colors: pressed, it is the one chosen.
fn color_swatch(swatch: &'static str, color: Signal<String>) -> impl IntoElement {
    let chosen = move || color.with(|color| color == swatch);
    button()
        .on_press(move || color.set(swatch.to_owned()))
        .accessibility_label(SharedString::from(format!("Select color {swatch}")))
        .size(px(16.0))
        .rounded(px(8.0))
        .bg(AdaptiveColor::from(avatar_tint(swatch).light))
        .border_2()
        .border_color(move || {
            if chosen() {
                theme().foreground
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .active(|s| s.opacity(0.7))
}

fn rename_user_dialog(renaming: Signal<Option<StudioUser>>) -> impl IntoElement {
    let user = renaming.get_untracked();
    let draft = signal(
        user.as_ref()
            .map_or_else(String::new, |user| user.name.clone()),
    );
    let save = move || {
        if let Some(user) = &user {
            store::rename_user(&user.id, &draft.get_untracked());
        }
        renaming.set(None);
    };
    let submit = save.clone();
    web::form_dialog(
        "Rename user",
        move || renaming.set(None),
        view()
            .flex_col()
            .gap_4()
            // Enter saves it too, as the web's inline field does.
            .child(
                controls::input_bound(move || draft.get(), move |text| draft.set(text))
                    .placeholder("Name")
                    .label("Name")
                    .submit_behavior(SubmitBehavior::Submit)
                    .on_submit(move |_: &str| submit())
                    .w_full(),
            )
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .justify_end()
                    .child(primary_button("Save", save)),
            ),
    )
}

/// The model startup notices, as the web Studio floats them over the page:
/// a model being loaded with its time so far, then ready or failed.
fn model_notices() -> impl IntoElement {
    dynamic(move || {
        let notices = store::runtime().with(|state| state.notices.clone());
        if notices.is_empty() {
            return view().into_element();
        }
        // Floating over the top of the page, as the web's: centered, above
        // everything, taking no room in the flow, and letting a press
        // through where no card is to what is under it (the header).
        view()
            .absolute()
            .pointer_events(PointerEvents::BoxNone)
            .top(px(12.0))
            .left(px(0.0))
            .right(px(0.0))
            .z_index(40)
            .flex_col()
            .items_center()
            .gap_2()
            .px_4()
            .children(notices.iter().map(notice_card))
            .into_element()
    })
}

/// A notice's colors and glyph, by where the load stands.
struct NoticeLook {
    /// The card's fill.
    surface: AdaptiveColor,
    /// Its words.
    ink: AdaptiveColor,
    /// Its accent: the border's tint, the pill, the glyph.
    accent: AdaptiveColor,
    /// Its glyph.
    glyph: IconName,
    /// Its glyph's own tint, where the web gives it one.
    glyph_tint: AdaptiveColor,
}

/// The colors and glyph of a notice in `phase`.
fn notice_look(phase: store::NoticePhase) -> NoticeLook {
    use store::NoticePhase;
    match phase {
        NoticePhase::Loading => NoticeLook {
            surface: AdaptiveColor::rgb(0x00FF_FDF8, 0x001E_1C17),
            ink: AdaptiveColor::rgb(0x0014_1413, 0x00F4_F3EE),
            accent: AdaptiveColor::rgb(0x00F5_9E0B, 0x00FB_BF24),
            glyph: IconName::LoaderCircle,
            glyph_tint: AdaptiveColor::rgb(0x00D9_7757, 0x00FC_D34D),
        },
        NoticePhase::Ready => NoticeLook {
            surface: AdaptiveColor::rgb(0x00F3_FCF7, 0x0010_241B),
            ink: AdaptiveColor::rgb(0x0002_2C22, 0x00D1_FAE5),
            accent: AdaptiveColor::rgb(0x0010_B981, 0x0034_D399),
            glyph: IconName::CheckCircle,
            glyph_tint: AdaptiveColor::rgb(0x0005_9669, 0x006E_E7B7),
        },
        NoticePhase::Failed => NoticeLook {
            surface: AdaptiveColor::rgb(0x00FF_F6F6, 0x0026_1414),
            ink: AdaptiveColor::rgb(0x0045_0A0A, 0x00FE_E2E2),
            accent: AdaptiveColor::rgb(0x00EF_4444, 0x00F8_7171),
            glyph: IconName::AlertCircle,
            glyph_tint: AdaptiveColor::rgb(0x00DC_2626, 0x00FC_A5A5),
        },
    }
}

/// What a notice says: its headline, the pill after it, and the line under.
fn notice_words(notice: &store::ModelNotice, elapsed_ms: u64) -> (String, String, String) {
    use store::NoticePhase;
    let model_id = &notice.model_id;
    match notice.phase {
        NoticePhase::Loading => (
            if notice.first_load {
                format!("正在首次启动模型 {model_id}")
            } else {
                format!("正在加载模型 {model_id}")
            },
            format!("已耗时 {}s", elapsed_ms / 1000),
            if notice.first_load {
                "这是首次启动该模型，需要加载权重并初始化 GPU 管线，会额外花一些时间，请稍候…"
                    .to_owned()
            } else {
                "正在将模型权重载入显存，完成后会自动开始推理…".to_owned()
            },
        ),
        NoticePhase::Ready => (
            format!("模型 {model_id} 已启动就绪"),
            format!("耗时 {}", compact_duration(elapsed_ms)),
            "模型已完成加载并常驻显存，后续请求将直接响应。".to_owned(),
        ),
        NoticePhase::Failed => (
            format!("模型 {model_id} 启动失败"),
            // No pill under a failure, as the web's.
            String::new(),
            notice
                .error
                .clone()
                .unwrap_or_else(|| "模型加载过程发生错误，请检查模型权重或日志。".to_owned()),
        ),
    }
}

/// The pill after a notice's headline: how long it has taken, as the web's.
fn notice_pill(pill_text: Rc<SharedString>, accent: AdaptiveColor) -> impl IntoElement {
    text(move || (*pill_text).clone())
        .text_size(px(10.0))
        .font_family(parts::MONO)
        .font_weight(FontWeight::MEDIUM)
        .text_color(accent)
        .rounded(px(999.0))
        .px_1p5()
        .py_0p5()
        .bg(accent.opacity(0.15))
}

/// One startup notice: its glyph, what it says, and the way to dismiss it.
fn notice_card(notice: &store::ModelNotice) -> impl IntoElement {
    let NoticeLook {
        surface,
        ink,
        accent,
        glyph,
        glyph_tint,
    } = notice_look(notice.phase);
    let loading = notice.phase == store::NoticePhase::Loading;
    let elapsed_ms = if notice.phase == store::NoticePhase::Loading {
        store::notice_clock()
            .get()
            .saturating_sub(notice.started_at_ms)
    } else {
        notice.elapsed_ms.unwrap_or(0)
    };
    let (title, pill_text, detail) = notice_words(notice, elapsed_ms);
    let has_pill = !pill_text.is_empty();
    let pill_text = Rc::new(SharedString::from(pill_text));
    let id = notice.model_id.clone();
    view()
        .w_full()
        .max_w(px(576.0))
        .flex_row()
        .items_start()
        .gap_3()
        .rounded(px(16.0))
        .border_1()
        .border_color(accent.opacity(0.4))
        .bg(surface)
        .px_4()
        .py_2p5()
        .child(
            view()
                .size(px(24.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .bg(accent.opacity(0.15))
                .child(when(loading, move || spinning(glyph, 14.0, glyph_tint)))
                .child(when(!loading, move || {
                    icon()
                        .name(glyph)
                        .size(16.0)
                        .tint(move || Tint::from(glyph_tint))
                })),
        )
        .child(
            view()
                .flex_col()
                .gap_1()
                .items_start()
                .flex_1()
                .min_w_0()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            text(title)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink),
                        )
                        .child(when(
                            move || has_pill,
                            move || notice_pill(Rc::clone(&pill_text), accent),
                        )),
                )
                .child(
                    text(detail)
                        .text_size(px(11.0))
                        .text_color(ink.opacity(0.8)),
                ),
        )
        .child(
            button()
                .on_press(move || store::dismiss_notice(&id))
                .accessibility_label("Dismiss the notice")
                .size(px(24.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .active(|s| s.bg(accent.opacity(0.15)))
                .child(
                    icon()
                        .name(IconName::XClose)
                        .size(12.0)
                        .tint(move || Tint::from(ink)),
                ),
        )
}

/// `{ms}ms`, `{s:.1}s` or `{m}m {s}s`, as the web Studio's notices count.
fn compact_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        #[allow(clippy::cast_precision_loss)] // a few seconds in milliseconds
        {
            format!("{:.1}s", ms as f64 / 1000.0)
        }
    } else {
        format!("{}m {}s", ms / 60_000, (ms % 60_000) / 1000)
    }
}

fn notice_banner() -> impl IntoElement {
    when(
        move || store::notice().with(Option::is_some),
        move || {
            let notice = store::notice();
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .bg(move || theme().destructive.opacity(0.1))
                .child(
                    text(move || notice.with(|notice| notice.clone().unwrap_or_default()))
                        .text_xs()
                        .flex_1()
                        .text_color(move || theme().destructive),
                )
                .child(ghost_icon_button(IconName::XClose, "Dismiss", move || {
                    store::notice().set(None);
                }))
        },
    )
}

fn pages() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Chat)),
            || page(Tab::Chat, chat_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Realtime)),
            || page(Tab::Realtime, realtime_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Decide)),
            || page(Tab::Decide, decide_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Speech)),
            || page(Tab::Speech, speech_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Transcribe)),
            || page(Tab::Transcribe, asr_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Music)),
            || page(Tab::Music, music_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Video)),
            || page(Tab::Video, video_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Svg)),
            || page(Tab::Svg, svg_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Train)),
            || page(Tab::Train, train_page()),
        ))
        .child(when(
            move || store::mounted().with(|mounted| mounted.has(Tab::Runtime)),
            || page(Tab::Runtime, runtime_page()),
        ))
}

fn page(tab: Tab, content: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .min_h_0()
        .style_when(
            move || store::tab().with(|current| *current != tab),
            Styled::hidden,
        )
        .child(content)
}
