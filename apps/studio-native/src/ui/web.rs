//! The web Studio's own pieces, drawn as it draws them: its 12px text, its
//! white cards on the cream page, its boxes within them, its segmented
//! switches and chips, its small buttons. A page that mirrors the web uses
//! these instead of the app's older controls.

use std::rc::Rc;

use nsh_base::{
    SelectEntry, SelectItem, button, dialog, select,
    text_view::{
        Block, CodeBlock, Document, Inline, TextViewElement, TextViewLinkPressEvent, TextViewPart,
        TextViewParts, text_view,
    },
    theme,
};
use nsh_core::{element::Styled, prelude::*};

use super::{
    area::Face,
    controls::typed_input,
    icons::{IconName, Tint, icon},
    palette,
    parts::MONO,
};
use crate::store::mic::{CLIP_LEVEL, MicMeter};

/// A white card with its border, 16 of padding.
pub fn card() -> View {
    view()
        .rounded(px(16.0))
        .border_1()
        .border_color(palette::border)
        .bg(palette::card)
        .p_4()
}

/// A box inside a card: the page's cream behind a softer border.
pub fn inner_box() -> View {
    view()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border_soft)
        .bg(palette::inner)
}

/// Text shown as it is, in the monospace face, every space and line break
/// kept, to be selected and copied: what the web Studio shows in a `<pre>`
/// or with `whitespace-pre-wrap` (a model's source, a transcript), where
/// Markdown would read its marks as formatting.
pub fn verbatim(text: String) -> TextViewElement {
    let document = Document::new(vec![Block::CodeBlock(CodeBlock::new(None, text))]);
    text_view().document(document).selectable(true).w_full()
}

/// Text shown as it is, to be selected and copied, in whatever face and size
/// it is given: paragraphs whose marks are only characters, a line of one
/// ending where the text does. What the web Studio shows in a `<p>` with
/// `whitespace-pre-wrap` (a transcript), where Markdown would read its marks
/// as formatting.
pub fn plain(text: impl Fn() -> String + 'static) -> TextViewElement {
    text_view()
        .document(move || Document::new(paragraphs_of(&text())))
        .selectable(true)
        .w_full()
}

/// `text` as paragraphs: a blank line ends one, a line break is kept as a
/// hard one.
fn paragraphs_of(text: &str) -> Vec<Block> {
    text.split("\n\n")
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(|paragraph| {
            let mut inlines = Vec::new();
            for (index, line) in paragraph.split('\n').enumerate() {
                if index > 0 {
                    inlines.push(Inline::Break);
                }
                inlines.push(Inline::text(line.trim_end_matches('\r')));
            }
            Block::paragraph(inlines)
        })
        .collect()
}

/// The line the web gives `size` points of text at a page's root: Tailwind's
/// own for its steps (`text-xs` is 12 on 16, `text-2xl` 24 on 32), one and a
/// half of the size otherwise (its `line-height: 1.5` under a `text-[11px]`;
/// under a `text-xs` ancestor the browser gives the smaller text four
/// thirds of it instead).
#[must_use]
pub fn line_of(size: f32) -> f32 {
    match size {
        12.0 => 16.0,
        14.0 => 20.0,
        16.0 => 24.0,
        18.0 | 20.0 => 28.0,
        24.0 => 32.0,
        30.0 => 36.0,
        36.0 => 40.0,
        other => other * 1.5,
    }
}

/// Words the web sets in strong (`<strong>`): semibold, in the text's own color.
#[must_use]
pub fn strong(words: impl Into<String>) -> Inline {
    Inline::Strong {
        content: vec![Inline::text(words)],
    }
}

/// Words the web sets in code (`<code class="font-mono">`): the monospace face, as the sentence's
/// other words.
#[must_use]
pub fn code(words: impl Into<String>) -> Inline {
    Inline::Code { code: words.into() }
}

/// Words the web makes a link of, going to `url`; a press on it is the sentence's to report.
#[must_use]
pub fn link(words: impl Into<String>, url: impl Into<String>) -> Inline {
    Inline::Link {
        url: url.into(),
        title: None,
        content: vec![Inline::text(words)],
    }
}

/// The props of [`Sentence`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct SentenceProps {
    /// Its words, with what the web sets apart in them.
    pub inlines: Prop<Vec<Inline>>,
    /// The points of its words.
    #[prop(default = 12.0)]
    pub size: Prop<f32>,
    /// The tone of its words.
    #[prop(default)]
    pub tone: Prop<Tint>,
    /// How heavy its words are; `None` is the usual weight.
    #[prop(default)]
    pub weight: Prop<Option<FontWeight>>,
}

/// What a [`Sentence`] reports.
#[derive(Event)]
pub enum SentenceEvent {
    /// A press on its link, with where the link says it goes.
    LinkPress(String),
}

/// A sentence with words set apart in it — `<strong>`, `<code>`, a link —
/// as the web Studio's reads: one paragraph that wraps word by word as the
/// browser's does, not in pieces; `size` points on the web's line for them
/// ([`line_of`]) in `tone`, its strong words in the text's color, its link
/// in the accent.
#[component]
pub fn Sentence(props: SentenceProps, cx: Scope<SentenceEvent>) -> impl IntoElement {
    let size = move || props.size.get();
    let tone = move || props.tone.get().adaptive();
    provide_context(
        TextViewParts::new()
            .part(TextViewPart::Root, move |s| {
                let weight = props.weight.get();
                s.text_size(move || px(size()))
                    .line_height(move || px(line_of(size())))
                    .text_color(tone)
                    .font_weight(weight.unwrap_or(FontWeight::NORMAL))
            })
            .part(TextViewPart::Strong, |s| {
                s.text_color(move || theme().foreground)
            })
            .part(TextViewPart::Code, move |s| {
                s.text_size(move || px(size()))
                    .text_color(tone)
                    .font_family(MONO)
                    .bg(AdaptiveColor::default())
                    .p(px(0.0))
                    .rounded(px(0.0))
            })
            .part(TextViewPart::Link, |s| {
                s.text_color(palette::accent())
                    .font_weight(FontWeight::MEDIUM)
                    .no_underline()
            }),
    );
    text_view()
        .document(Document::new(vec![Block::paragraph(
            props.inlines.get_untracked(),
        )]))
        .on_link_press(move |event: &TextViewLinkPressEvent| {
            cx.emit(SentenceEvent::LinkPress(event.url.to_string()));
        })
        .w_full()
}

/// A figure, an id, a command: the monospace face at `size` points.
pub fn text_mono(
    content: impl IntoReactive<SharedString>,
    size: f32,
    tone: impl Fn() -> AdaptiveColor + 'static,
) -> Text {
    text(content)
        .text_size(px(size))
        .font_family(MONO)
        .text_color(tone)
}

/// What the dot before a card's title says about the card's subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    /// Nothing running, nothing finished.
    Idle,
    /// Working now.
    Running,
    /// Finished well.
    Done,
}

impl Dot {
    fn color(self) -> AdaptiveColor {
        match self {
            Self::Idle => palette::idle_dot(),
            Self::Running => palette::accent(),
            Self::Done => palette::ok(),
        }
    }
}

/// A card's title: a dot saying how its subject is, then its name.
pub fn card_title(
    label: impl IntoReactive<SharedString> + 'static,
    dot: impl Fn() -> Dot + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(dot_view(dot))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text),
        )
}

/// A dot of 8 points, in the color of `state`.
pub fn dot_view(state: impl Fn() -> Dot + 'static) -> impl IntoElement {
    view()
        .size(px(8.0))
        .rounded(px(4.0))
        .bg(move || state().color())
}

/// The glyph at the left of a page's head: `size` points of it in the
/// brand's orange, in a rounded wash of it `edge` points wide (the web
/// Studio's `h-9 w-9 rounded-xl bg-[#D97757]/12` beside a page's title,
/// `wash` its share of the color).
pub fn head_icon(name: IconName, edge: f32, size: f32, wash: f32) -> impl IntoElement {
    view()
        .size(px(edge))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(12.0))
        .bg(palette::accent().opacity(wash))
        .child(
            icon()
                .name(name)
                .size(size)
                .tint(move || Tint::from(palette::accent())),
        )
}

/// One segment of a segmented switch.
#[derive(Clone)]
pub struct Segment<T> {
    /// What it says.
    pub label: &'static str,
    /// Its glyph, if any.
    pub icon: Option<IconName>,
    /// What choosing it means.
    pub value: T,
    /// A count that follows its label, as the web's `Voice Cloning (3)`
    /// words it: the bare number, which the switch puts in parentheses.
    pub suffix: Option<Rc<dyn Fn() -> String>>,
}

impl<T> Segment<T> {
    /// A segment of a label and a value.
    pub fn new(label: &'static str, value: T) -> Self {
        Self {
            label,
            icon: None,
            value,
            suffix: None,
        }
    }

    /// The segment with a glyph before its label.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The segment with a count after its label, which the switch words as
    /// the web does (`Voice Cloning (3)`): the bare number, in parentheses.
    pub fn suffix(mut self, suffix: impl Fn() -> String + 'static) -> Self {
        self.suffix = Some(Rc::new(suffix));
        self
    }
}

/// How the web Studio draws a segmented switch's segments, as its class
/// lists give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentSize {
    /// `gap-1.5 rounded-lg px-3 py-1 text-xs font-medium`: most pages'.
    Regular,
    /// The same with its segments touching, as the Music page's header's
    /// do (`inline-flex … p-0.5`, no gap between them).
    Flush,
    /// `gap-1.5 rounded-md px-2.5 py-1 text-[11px] font-medium` in a
    /// `rounded-lg` track: the SVG page's toolbar.
    Small,
    /// `rounded px-2 py-0.5 text-[10px] font-medium`, 4 apart: the SVG
    /// page's canvas and zoom switches.
    Tiny,
}

impl SegmentSize {
    /// The track's corners, and the room it leaves around its segments.
    fn track(self) -> (f32, f32) {
        match self {
            Self::Regular | Self::Flush => (12.0, 2.0),
            Self::Small | Self::Tiny => (8.0, 2.0),
        }
    }

    /// Between two segments.
    fn gap(self) -> f32 {
        match self {
            Self::Regular | Self::Tiny => 4.0,
            Self::Flush | Self::Small => 0.0,
        }
    }

    /// A segment's corners, its room on either side and above and below.
    fn segment(self) -> (f32, f32, f32) {
        match self {
            Self::Regular | Self::Flush => (8.0, 12.0, 4.0),
            Self::Small => (6.0, 10.0, 4.0),
            Self::Tiny => (4.0, 8.0, 2.0),
        }
    }

    /// Its words' size, their line's, and its glyph's (none at 0): the
    /// words stand on a line of four thirds of their size, as under the
    /// toolbar's `text-xs`.
    fn text(self) -> (f32, f32, f32) {
        let size = match self {
            Self::Regular | Self::Flush => 12.0,
            Self::Small => 11.0,
            Self::Tiny => 10.0,
        };
        let glyph = match self {
            Self::Regular | Self::Flush | Self::Small => 14.0,
            Self::Tiny => 0.0,
        };
        (size, size * 4.0 / 3.0, glyph)
    }
}

/// The web Studio's segmented switch: a tan track with the chosen segment
/// lifted out of it in white.
pub fn segmented<T: Copy + PartialEq + 'static>(
    segments: Vec<Segment<T>>,
    chosen: impl Fn() -> T + 'static,
    pick: impl Fn(T) + 'static,
) -> impl IntoElement {
    segmented_as(SegmentSize::Regular, segments, chosen, pick)
}

/// [`segmented`] with its segments at `size`.
pub fn segmented_as<T: Copy + PartialEq + 'static>(
    size: SegmentSize,
    segments: Vec<Segment<T>>,
    chosen: impl Fn() -> T + 'static,
    pick: impl Fn(T) + 'static,
) -> impl IntoElement {
    let chosen = Rc::new(chosen);
    let pick = Rc::new(pick);
    let (track_radius, track_pad) = size.track();
    let (radius, pad_x, pad_y) = size.segment();
    let (text_size, line, glyph_size) = size.text();
    let mut row = view()
        .flex_row()
        .items_center()
        .gap(px(size.gap()))
        .rounded(px(track_radius))
        .border_1()
        .border_color(palette::border)
        .bg(palette::track)
        .p(px(track_pad));
    for segment in segments {
        let value = segment.value;
        let style_chosen = chosen.clone();
        let glyph_chosen = chosen.clone();
        let text_chosen = chosen.clone();
        let suffix_chosen = chosen.clone();
        let pick = pick.clone();
        let glyph = segment.icon.filter(|_| glyph_size > 0.0);
        let suffix = segment.suffix.clone();
        let suffix_name = suffix.clone();
        row = row.child(
            button()
                .on_press(move || pick(value))
                // Said as the web's button reads, a count in its own words.
                .accessibility_label(move || {
                    SharedString::from(match suffix_name.as_ref().map(|suffix| suffix()) {
                        Some(count) if !count.is_empty() => {
                            format!("{} ({count})", segment.label)
                        }
                        _ => segment.label.to_owned(),
                    })
                })
                .flex_row()
                .items_center()
                .gap_1p5()
                .rounded(px(radius))
                .px(px(pad_x))
                .py(px(pad_y))
                .style_when(
                    move || style_chosen() == value,
                    |s| s.bg(palette::segment()),
                )
                .children(glyph.map(|name| {
                    icon().name(name).size(glyph_size).tint(move || {
                        Tint::from(if glyph_chosen() == value {
                            palette::text()
                        } else {
                            palette::text_muted()
                        })
                    })
                }))
                // The web writes a count into the label's own words
                // (`Voice Cloning (3)`): a space, not the row's gap.
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .child(
                            text(segment.label)
                                .text_size(px(text_size))
                                .line_height(px(line))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    if text_chosen() == value {
                                        palette::text()
                                    } else {
                                        palette::text_muted()
                                    }
                                }),
                        )
                        .children(suffix.map(|suffix| {
                            text(move || {
                                let count = suffix();
                                SharedString::from(if count.is_empty() {
                                    String::new()
                                } else {
                                    format!(" ({count})")
                                })
                            })
                            .text_size(px(text_size))
                            .line_height(px(line))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if suffix_chosen() == value {
                                    palette::text()
                                } else {
                                    palette::text_muted()
                                }
                            })
                        })),
                ),
        );
    }
    row
}

/// The web's switch of two equal columns (`grid grid-cols-2 gap-1
/// rounded-xl border p-0.5`, its chosen one `bg-white shadow-2xs`): as wide
/// as its column, each half as wide as the other.
pub fn two_way_switch(
    left: &'static str,
    right: &'static str,
    right_chosen: impl Fn() -> bool + 'static,
    pick_right: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let right_chosen = Rc::new(right_chosen);
    let pick_right = Rc::new(pick_right);
    view()
        .w_full()
        .flex_row()
        .gap_1()
        .p_0p5()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::border)
        .bg(palette::track)
        .child(two_way_segment(
            left,
            false,
            Rc::clone(&right_chosen),
            Rc::clone(&pick_right),
        ))
        .child(two_way_segment(right, true, right_chosen, pick_right))
}

/// One half of [`two_way_switch`]: `rounded-lg py-1 text-xs font-medium`.
fn two_way_segment(
    label: &'static str,
    is_right: bool,
    right_chosen: Rc<impl Fn() -> bool + 'static>,
    pick_right: Rc<impl Fn(bool) + 'static>,
) -> impl IntoElement {
    let fill_chosen = Rc::clone(&right_chosen);
    button()
        .on_press(move || pick_right(is_right))
        .accessibility_label(label)
        .flex_1()
        .min_w_0()
        .py_1()
        .rounded(px(8.0))
        .style_when(
            move || fill_chosen() == is_right,
            |s| s.bg(palette::segment()),
        )
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if right_chosen() == is_right {
                        palette::text()
                    } else {
                        palette::text_muted()
                    }
                }),
        )
}

/// A page's title to assistive technology: the web Studio's `<h1>`. NSH's
/// `header` role at level 1, which macOS shows `VoiceOver` as a heading it
/// lists and jumps by.
pub fn heading<T: Accessible>(element: T) -> T {
    element
        .role(AccessibilityRole::Header)
        .accessibility_level(1_u32)
}

/// The web Studio's chip: a pill that is the brand's fill when chosen, a
/// bordered white pill otherwise.
pub fn chip(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    pill_button(label, 11.0, false, 2.0, on, press)
}

/// A mono chip (`30s`, `1m`): as [`chip`], in the monospace face.
pub fn mono_chip(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    pill_button(label, 10.0, true, 2.0, on, press)
}

/// The web Studio's smaller chip, 10 points (`px-2.5 py-0.5 text-[10px]`):
/// the speed, pitch and tone presets.
pub fn small_chip(
    label: &'static str,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    pill_button(label, 10.0, false, 2.0, on, press)
}

/// The Video page's prompt presets, a pill with more room above and below
/// its words (`rounded-full px-2.5 py-1 text-[11px]`): never chosen, only
/// pressed.
pub fn prompt_chip(label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    // Its line of 16.5 is drawn at 17, so the room above and under its
    // words gives the half back: 26.5 tall, as the web's.
    pill_button(label, 11.0, false, 3.75, || false, press)
}

/// The web's snugger chip (`rounded-full px-2 py-0.5 text-[10px]`): the
/// `VoxCPM` speed presets in mono, its pitch presets in the page's face.
pub fn snug_chip(
    label: &'static str,
    mono: bool,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    pill_button_as(label, 10.0, mono, 8.0, 2.0, on, press)
}

/// A chip that is never chosen, only pressed: a sample text to fill the
/// field with. As [`small_chip`], in the web's `text-[#57564F]`.
pub fn plain_chip(label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    let label = Rc::new(label);
    let text_label = label.clone();
    button()
        .on_press(press)
        .accessibility_label(move || SharedString::from(*label))
        .rounded(px(999.0))
        .px_2p5()
        .py_0p5()
        .border_1()
        .border_color(palette::border())
        .child(
            text(move || SharedString::from(*text_label))
                .text_size(px(10.0))
                .text_color(palette::text_body()),
        )
}

/// A chip: `size` points, mono or not, the brand's fill when chosen.
fn pill_button(
    label: &'static str,
    size: f32,
    mono: bool,
    pad_y: f32,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    pill_button_as(label, size, mono, 10.0, pad_y, on, press)
}

#[allow(clippy::too_many_arguments)] // a chip is its words, their size and face, the room round them, its state and its press
fn pill_button_as(
    label: &'static str,
    size: f32,
    mono: bool,
    pad_x: f32,
    pad_y: f32,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let on = Rc::new(on);
    let border_on = on.clone();
    let fill_on = on.clone();
    let off_on = on.clone();
    let text_on = on;
    button()
        .on_press(press)
        .accessibility_label(label)
        .rounded(px(999.0))
        .px(px(pad_x))
        .py(px(pad_y))
        .border_1()
        .border_color(move || {
            if border_on() {
                palette::accent()
            } else {
                palette::border()
            }
        })
        .style_when(move || fill_on(), |s| s.bg(palette::accent()))
        .style_when(move || !off_on(), |s| s.bg(palette::card()))
        .child(
            text(label)
                .text_size(px(size))
                .font_weight(FontWeight::MEDIUM)
                .when(mono, |text| text.font_family(MONO))
                .text_color(move || {
                    if text_on() {
                        palette::on_accent()
                    } else {
                        palette::text_muted()
                    }
                }),
        )
}

/// The model's badge (`METAL3`): `rounded-full border border-[#D97757]/35
/// bg-[#D97757]/10 px-2 py-0.5 font-mono text-[10px] font-medium`, its words
/// the brand's deeper orange.
pub fn accent_badge(content: impl IntoReactive<SharedString> + 'static) -> impl IntoElement {
    view()
        .rounded(px(999.0))
        .border_1()
        .border_color(palette::accent().opacity(0.35))
        .bg(palette::accent().opacity(0.1))
        .px_2()
        .py_0p5()
        .child(text_mono(content, 10.0, palette::accent_deep))
}

/// A bordered badge in the monospace face (`-16 LUFS · 24-bit · …`).
pub fn mono_badge(content: impl IntoReactive<SharedString> + 'static) -> impl IntoElement {
    view()
        .rounded(px(999.0))
        .border_1()
        .border_color(palette::border)
        .bg(palette::inner)
        .px_2p5()
        .py_0p5()
        .child(text_mono(content, 10.0, palette::text_muted))
}

/// A pill of a figure (`100 BPM`, `D major`): `fill` behind it.
pub fn figure(
    content: impl IntoReactive<SharedString> + 'static,
    fill: AdaptiveColor,
    tone: AdaptiveColor,
) -> impl IntoElement {
    view()
        .rounded(px(4.0))
        .bg(fill)
        .px_2()
        .py_0p5()
        .child(text_mono(content, 11.0, move || tone))
}

/// How one of the web Studio's buttons is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// The brand's fill under white words (`Load`, `Speak Now`).
    Fill,
    /// The brand's wash and half its border, its deeper words (`Pin`, `AI
    /// Reading Annotation`).
    Tint,
    /// A warning's wash and border in amber, amber words (`Unload All Idle`).
    Warn,
    /// A card's white under a hairline, the page's words (`Refresh`,
    /// `Generate & Save WAV`).
    Plain,
    /// The danger's wash and border, red words (`Unload`, `Clear Take`).
    Danger,
    /// The danger's fill under white words (`Stop`).
    DangerFill,
    /// The success's fill under white words (`Mount Live`, `Send`).
    OkFill,
    /// The success's wash and a share of its border, its deeper words (`Main
    /// Chat`).
    OkTint,
    /// The page's ink under the page's words, inverted (`Compare Base vs
    /// Tuned`, `Merge Offline`).
    InkFill,
    /// A card's white under a hairline, muted words at the usual weight
    /// (`Refresh`, `Cancel`, the sample prompts: the `F5-TTS` workbench's).
    Quiet,
    /// The brand's fill under white words of medium weight (the `F5-TTS`
    /// workbench's Add Voice / Import `LoRA`, Save Voice Profile).
    FillMedium,
}

impl Look {
    /// Its fill, its border (none under a fill), its words, how heavy they
    /// are, and its fill while pressed: what each of the web's class lists
    /// says of it.
    fn colors(
        self,
    ) -> (
        AdaptiveColor,
        Option<AdaptiveColor>,
        AdaptiveColor,
        FontWeight,
        AdaptiveColor,
    ) {
        match self {
            Self::Fill => (
                palette::accent(),
                None,
                palette::on_accent(),
                FontWeight::SEMIBOLD,
                palette::accent_deep(),
            ),
            Self::Tint => (
                palette::accent().opacity(0.1),
                Some(palette::accent().opacity(0.5)),
                palette::accent_deep(),
                FontWeight::MEDIUM,
                palette::accent().opacity(0.2),
            ),
            Self::Warn => (
                palette::warn_wash().opacity(0.1),
                Some(palette::warn_line().opacity(0.4)),
                palette::warn(),
                FontWeight::SEMIBOLD,
                palette::warn_wash().opacity(0.2),
            ),
            Self::Plain => (
                palette::card(),
                Some(palette::border()),
                palette::text(),
                FontWeight::MEDIUM,
                palette::track(),
            ),
            Self::Danger => (
                palette::danger().opacity(0.1),
                Some(palette::danger().opacity(0.35)),
                palette::danger(),
                FontWeight::MEDIUM,
                palette::danger().opacity(0.2),
            ),
            Self::DangerFill => (
                palette::danger_fill(),
                None,
                palette::on_accent(),
                FontWeight::SEMIBOLD,
                palette::danger_deep(),
            ),
            Self::OkFill => (
                palette::ok_fill(),
                None,
                palette::on_accent(),
                FontWeight::SEMIBOLD,
                palette::ok(),
            ),
            Self::OkTint => (
                palette::emerald().opacity(0.1),
                Some(palette::ok_fill().opacity(0.3)),
                palette::ok(),
                FontWeight::SEMIBOLD,
                palette::emerald().opacity(0.2),
            ),
            Self::InkFill => (
                palette::text(),
                None,
                palette::on_ink(),
                FontWeight::SEMIBOLD,
                palette::ink_pressed(),
            ),
            Self::Quiet => (
                palette::card(),
                Some(palette::border()),
                palette::text_muted(),
                FontWeight::NORMAL,
                palette::track(),
            ),
            Self::FillMedium => (
                palette::accent(),
                None,
                palette::on_accent(),
                FontWeight::MEDIUM,
                palette::accent_deep(),
            ),
        }
    }
}

/// A button's measures, as the web Studio's class lists name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `px-2 py-0.5 text-[11px] rounded-lg`: the least a bordered button
    /// holds, 20.67 tall (the wizard's Clean & Deduplicate).
    Snug,
    /// `px-2.5 py-1 text-[11px] rounded-lg`: a row's button, 24 tall.
    Compact,
    /// The same on a line of one and a half (no `text-xs` above it: Decide's
    /// Attach Image and its adders): 26.5 tall.
    CompactTall,
    /// `gap-1 rounded-lg px-2 py-1 text-[11px]`: a saved voice's Preview,
    /// with less room around its words.
    CompactNarrow,
    /// `px-2.5 py-1 text-xs rounded-lg gap-1`: 26 tall, its words 12 points
    /// on the web's 16 (a saved voice's Clone This Voice).
    CompactText,
    /// `px-2.5 py-1 text-xs rounded-xl gap-1.5`: the same with a panel's
    /// corners (the wizard's Quick Guide).
    CompactTextPanel,
    /// `px-2.5 py-1.5 text-xs rounded-lg`: a card's button, 28 tall.
    Card,
    /// `px-3 py-1.5 text-xs rounded-xl`: a panel's head, 28 tall.
    Panel,
    /// `px-3 py-2 text-xs rounded-xl gap-1.5`: a panel's head with more
    /// room, 34 tall (the music library's Refresh).
    PanelTall,
    /// `px-3 py-1.5 text-xs rounded-lg gap-1.5`: a card row's inline
    /// action, 28 tall.
    InlineAction,
    /// `gap-1.5 px-4 py-2 text-xs rounded-xl`: a page's button, 32 tall.
    Standard,
    /// `px-4 py-2 text-xs rounded-xl gap-2`: a page's own action, 32
    /// tall, its glyph 16 points as the web's `h-4`.
    PageAction,
    /// `px-5 py-2 text-xs rounded-xl gap-2`: a wider action, 32 tall,
    /// its glyph 16 points.
    WideAction,
    /// `px-3 py-2 text-xs rounded-xl gap-1.5`: a synthesis's Stop, 32
    /// tall, its glyph 14 points as the web's `h-3.5`.
    Danger,
    /// `px-4 py-2.5 text-sm rounded-xl`: a card's one action, 40 tall.
    Big,
    /// `w-full px-4 py-2.5 text-xs rounded-xl gap-2`: the wizard's own
    /// action, 36 tall and the whole width.
    Roomy,
    /// `gap-1 rounded-lg px-3 py-1 text-xs`: a card head's filled action, 24
    /// tall, its glyph 14 points (the `F5-TTS` workbench's Add Voice /
    /// Import `LoRA`).
    HeadAction,
    /// `gap-1.5 rounded-lg px-4 py-1.5 text-xs`: a form's action, 30 tall —
    /// the 28 of its own room, stretched as its footer row does to the
    /// bordered Cancel beside it (Save Voice Profile).
    FormAction,
}

impl Shape {
    /// How tall it stands without an edge: its line and its room above and
    /// below ([`Self::height`] adds the edge).
    fn body(self) -> f32 {
        match self {
            // `text-[11px]` on the 14.67 line a `text-xs` leaves it
            Self::Snug => 18.0 + 2.0 / 3.0,
            Self::Compact | Self::CompactNarrow => 22.0 + 2.0 / 3.0,
            // the same on a line of one and a half
            Self::CompactTall => 24.5,
            // `text-xs` on its own 16
            Self::CompactText | Self::CompactTextPanel | Self::HeadAction => 24.0,
            Self::Card | Self::Panel | Self::InlineAction => 28.0,
            // ... stretched to the 30 of the bordered button beside it
            Self::FormAction => 30.0,
            Self::PanelTall
            | Self::Standard
            | Self::PageAction
            | Self::WideAction
            | Self::Danger => 32.0,
            Self::Big => 40.0,
            Self::Roomy => 36.0,
        }
    }

    /// How tall it stands in `look`: its body, and the hairline a look with
    /// an edge draws within it (`box-sizing: border-box`).
    fn height(self, look: Look) -> f32 {
        self.body() + if look.colors().1.is_some() { 2.0 } else { 0.0 }
    }

    /// Its words' size.
    fn text(self) -> f32 {
        match self {
            Self::Snug | Self::Compact | Self::CompactTall | Self::CompactNarrow => 11.0,
            Self::CompactText
            | Self::CompactTextPanel
            | Self::Card
            | Self::Panel
            | Self::PanelTall
            | Self::InlineAction
            | Self::Standard
            | Self::PageAction
            | Self::WideAction
            | Self::Danger
            | Self::Roomy
            | Self::HeadAction
            | Self::FormAction => 12.0,
            Self::Big => 14.0,
        }
    }

    /// Its corners.
    fn radius(self) -> f32 {
        match self {
            Self::Snug
            | Self::Compact
            | Self::CompactTall
            | Self::CompactNarrow
            | Self::CompactText
            | Self::Card
            | Self::InlineAction
            | Self::HeadAction
            | Self::FormAction => 8.0,
            Self::CompactTextPanel
            | Self::Panel
            | Self::PanelTall
            | Self::Standard
            | Self::PageAction
            | Self::WideAction
            | Self::Danger
            | Self::Big
            | Self::Roomy => 12.0,
        }
    }

    /// What stands beside its words: the class lists give a fill more than
    /// the rest.
    fn padding(self, look: Look) -> f32 {
        let filled = matches!(
            look,
            Look::Fill | Look::DangerFill | Look::OkFill | Look::InkFill | Look::FillMedium
        );
        match self {
            Self::Snug | Self::CompactNarrow => 8.0,
            Self::Card if filled => 12.0,
            Self::Compact
            | Self::CompactTall
            | Self::CompactText
            | Self::CompactTextPanel
            | Self::Card => 10.0,
            Self::InlineAction
            | Self::Danger
            | Self::Panel
            | Self::PanelTall
            | Self::HeadAction => 12.0,
            Self::Standard | Self::PageAction | Self::Big | Self::Roomy | Self::FormAction => 16.0,
            Self::WideAction => 20.0,
        }
    }

    /// Between its glyph and its words, and between them and what leads.
    fn gap(self) -> f32 {
        match self {
            Self::Snug
            | Self::Compact
            | Self::CompactTall
            | Self::CompactNarrow
            | Self::CompactText
            | Self::Card
            | Self::HeadAction => 4.0,
            Self::Panel
            | Self::PanelTall
            | Self::InlineAction
            | Self::Danger
            | Self::Standard
            | Self::FormAction => 6.0,
            Self::CompactTextPanel
            | Self::PageAction
            | Self::WideAction
            | Self::Big
            | Self::Roomy => 8.0,
        }
    }

    /// Its glyph's size: the class lists' `h-3` in a row, `h-3.5` in a
    /// card, `h-4` on a page's own action.
    fn glyph(self) -> f32 {
        match self {
            Self::Snug | Self::Compact | Self::CompactTall | Self::CompactNarrow => 12.0,
            Self::CompactText
            | Self::CompactTextPanel
            | Self::Card
            | Self::Panel
            | Self::PanelTall
            | Self::InlineAction
            | Self::Standard
            | Self::Danger
            | Self::Roomy
            | Self::HeadAction
            | Self::FormAction => 14.0,
            Self::PageAction | Self::WideAction | Self::Big => 16.0,
        }
    }
}

/// One of the web Studio's buttons: `shape`'s measures, drawn in `look`,
/// its whole width when `wide`, `before` drawn ahead of its glyph and its
/// words, the glyph in `glyph_tint` when it has a tint of its own and
/// `glyph_size` points across when the call says so over the shape's own.
#[allow(
    clippy::too_many_arguments,
    reason = "a button is its shape, its look, its width, what leads its words, its glyph, the \
              glyph's own tint and size, the words, their name for assistive technology, when \
              they cannot be pressed and what a press does; a struct to carry them would say it \
              no shorter"
)]
fn shaped<B: IntoElement>(
    shape: Shape,
    look: Look,
    wide: bool,
    before: Option<B>,
    glyph: impl Fn() -> Option<IconName> + 'static,
    glyph_tint: Option<AdaptiveColor>,
    glyph_size: Option<f32>,
    turning: impl Fn() -> bool + 'static,
    label: impl IntoReactive<SharedString> + 'static,
    // The name follows the words where they follow the page: a button
    // saying `Mounting...` is called that, not `Mount Live`.
    accessibility: impl IntoReactive<SharedString> + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let (fill, border, tone, weight, pressed) = look.colors();
    let line = border.unwrap_or(palette::accent());
    let size = glyph_size.unwrap_or(shape.glyph());
    let glyph = Rc::new(glyph);
    let turning = Rc::new(turning);
    let spinner_on = Rc::clone(&turning);
    let still_on = Rc::clone(&turning);
    let still_glyph = Rc::clone(&glyph);
    let named_glyph = Rc::clone(&glyph);
    // A glyph colored apart from the words keeps its tint only while it
    // still: the web Studio's loader turns in the words' color.
    let glyph_tint = glyph_tint.unwrap_or(tone);
    button()
        .on_press(on_press)
        .disabled(disabled)
        .accessibility_label(accessibility.into_reactive().map(Some))
        .h(px(shape.height(look)))
        .when(wide, Styled::w_full)
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(shape.gap()))
        .rounded(px(shape.radius()))
        .px(px(shape.padding(look)))
        .bg(fill)
        .when(border.is_some(), move |button| {
            button.border_1().border_color(line)
        })
        .active(move |style| style.bg(pressed))
        .disabled_style(|style| style.opacity(0.5))
        .children(before.map(B::into_element))
        // While the button works, the web Studio's `Loader2` turns in the
        // glyph's place: the same slot, so nothing moves, and the same tint.
        .child(when(
            move || spinner_on(),
            move || {
                view()
                    .size(px(size))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .animate_spin()
                    .child(
                        icon()
                            .name(IconName::LoaderCircle)
                            .size(size)
                            .tint(move || Tint::from(tone)),
                    )
            },
        ))
        .child(when(
            move || !still_on() && still_glyph().is_some(),
            move || {
                let glyph = Rc::clone(&named_glyph);
                icon()
                    .name(move || glyph().unwrap_or_default())
                    .size(size)
                    .tint(move || Tint::from(glyph_tint))
            },
        ))
        .child(
            text(label)
                .text_size(px(shape.text()))
                .font_weight(weight)
                .text_color(tone),
        )
}

/// One of the web Studio's buttons of `shape`, saying `label`, with a glyph
/// that follows the page before its words; inert while `disabled` says so.
pub fn shaped_button(
    shape: Shape,
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button_as(
        shape,
        look,
        SharedString::from(label),
        label,
        move || glyph,
        || false,
        disabled,
        on_press,
    )
}

/// [`shaped_button`] with its glyph `glyph_size` points across, where the
/// web's class list gives the shape's room a glyph of another size.
pub fn shaped_button_sized(
    shape: Shape,
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    glyph_size: f32,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button_sized_as(
        shape,
        look,
        SharedString::from(label),
        label,
        move || glyph,
        glyph_size,
        || false,
        disabled,
        on_press,
    )
}

/// [`shaped_button_sized`] whose words follow the page's state, and whose
/// glyph turns into the web Studio's loader while `turning` says so.
#[allow(
    clippy::too_many_arguments,
    reason = "as [`shaped_button_as`], with the glyph's own size"
)]
pub fn shaped_button_sized_as(
    shape: Shape,
    look: Look,
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: &'static str,
    glyph: impl Fn() -> Option<IconName> + 'static,
    glyph_size: f32,
    turning: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        shape,
        look,
        false,
        nothing,
        glyph,
        None,
        Some(glyph_size),
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// [`shaped_button`] whose words follow the page's state, named
/// `accessibility` for assistive technology (a name that may follow the
/// page too), and whose glyph follows it too, turning into the web
/// Studio's loader while `turning` says so.
#[allow(
    clippy::too_many_arguments,
    reason = "a button is its shape, its look, its words, their name for assistive technology, \
              its glyph, when the glyph turns, when it cannot be pressed and what a press does"
)]
pub fn shaped_button_as(
    shape: Shape,
    look: Look,
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: impl IntoReactive<SharedString> + 'static,
    glyph: impl Fn() -> Option<IconName> + 'static,
    turning: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        shape,
        look,
        false,
        nothing,
        glyph,
        None,
        None,
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// [`shaped_button_as`] whose glyph has a tint of its own, as the web
/// Studio's buttons whose glyph is colored apart from their words: the
/// data's `Inspect` tick is the success's green, the guide's book the
/// brand's orange. While the button works, its loader turns in the words'
/// color, as theirs do.
#[allow(
    clippy::too_many_arguments,
    reason = "as [`shaped_button_as`], with the glyph's own tint"
)]
pub fn tinted_button_as(
    shape: Shape,
    look: Look,
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: impl IntoReactive<SharedString> + 'static,
    glyph: impl Fn() -> Option<IconName> + 'static,
    glyph_tint: AdaptiveColor,
    turning: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        shape,
        look,
        false,
        nothing,
        glyph,
        Some(glyph_tint),
        None,
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// The web's compact button, as the rows of its pages have them
/// (`px-2.5 py-1 text-[11px]`): 24 tall, 11 points.
pub fn compact_button(
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button(Shape::Compact, look, label, glyph, disabled, on_press)
}

/// [`compact_button`] whose words follow the page's state.
pub fn compact_button_as(
    look: Look,
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: &'static str,
    glyph: Option<IconName>,
    turning: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button_as(
        Shape::Compact,
        look,
        label,
        accessibility,
        move || glyph,
        turning,
        disabled,
        on_press,
    )
}

/// [`compact_button`] with `before` drawn ahead of its words: the spinner
/// a `Load` waits behind.
pub fn compact_button_before<B: IntoElement>(
    look: Look,
    before: B,
    label: &'static str,
    glyph: Option<IconName>,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped(
        Shape::Compact,
        look,
        false,
        Some(before),
        move || glyph,
        None,
        None,
        || false,
        SharedString::from(label),
        label,
        disabled,
        on_press,
    )
}

/// The web's button of a card (`px-2.5 py-1.5 text-xs`): 28 tall, 12
/// points.
pub fn card_button(
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button(Shape::Card, look, label, glyph, disabled, on_press)
}

/// The web's button of a panel's head (`px-3 py-1.5 text-xs rounded-xl`):
/// 28 tall, 12 points.
pub fn panel_button(
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button(Shape::Panel, look, label, glyph, disabled, on_press)
}

/// The brand's button at the web's size (`px-4 py-2 text-xs rounded-xl`):
/// 32 tall, 12 points.
pub fn accent_button(
    label: &'static str,
    glyph: Option<IconName>,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button(
        Shape::Standard,
        Look::Fill,
        label,
        glyph,
        disabled,
        on_press,
    )
}

/// [`accent_button`] with a label and a glyph that follow the page's state,
/// named `accessibility` for assistive technology; the glyph turns into the
/// web Studio's loader while `turning` says so.
pub fn accent_button_as(
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: &'static str,
    glyph: impl Fn() -> Option<IconName> + 'static,
    turning: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button_as(
        Shape::PageAction,
        Look::Fill,
        label,
        accessibility,
        glyph,
        turning,
        disabled,
        on_press,
    )
}

/// [`accent_button`] whose glyph turns into the web Studio's loader while
/// `working` says so.
pub fn accent_button_working(
    shape: Shape,
    label: &'static str,
    glyph: Option<IconName>,
    working: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button_as(
        shape,
        Look::Fill,
        SharedString::from(label),
        label,
        move || glyph,
        working,
        disabled,
        on_press,
    )
}

/// [`border_button`] whose glyph turns into the web Studio's loader while
/// `working` says so.
pub fn border_button_working(
    shape: Shape,
    label: &'static str,
    glyph: Option<IconName>,
    working: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button_as(
        shape,
        Look::Plain,
        SharedString::from(label),
        label,
        move || glyph,
        working,
        disabled,
        on_press,
    )
}

/// A card row's inline action in `look`, whose glyph turns into the web
/// Studio's loader while `working` says so.
pub fn inline_action_button_working(
    look: Look,
    label: &'static str,
    glyph: Option<IconName>,
    working: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button_as(
        Shape::InlineAction,
        look,
        SharedString::from(label),
        label,
        move || glyph,
        working,
        disabled,
        on_press,
    )
}

/// A bordered button at the web's size (`px-4 py-2 text-xs rounded-xl`).
pub fn border_button(
    label: &'static str,
    glyph: Option<IconName>,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    shaped_button(
        Shape::Standard,
        Look::Plain,
        label,
        glyph,
        disabled,
        on_press,
    )
}

/// The page's one action, full width (`px-4 py-2.5 text-sm`): 40 tall, 14
/// points; its glyph turns into the web Studio's loader while `turning`
/// says so.
pub fn big_accent_button(
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: &'static str,
    glyph: impl Fn() -> IconName + 'static,
    turning: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        Shape::Big,
        Look::Fill,
        true,
        nothing,
        move || Some(glyph()),
        None,
        None,
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// [`big_accent_button`] in another look (the SVG page's red Stop).
pub fn big_button_as(
    look: Look,
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: &'static str,
    glyph: impl Fn() -> IconName + 'static,
    turning: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        Shape::Big,
        look,
        true,
        nothing,
        move || Some(glyph()),
        None,
        None,
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// The wizard's own action, the whole width and with room (`px-4 py-2.5
/// text-xs`): 38 tall; its glyph turns into the web Studio's loader while
/// `turning` says so, and assistive technology hears its words as they are.
pub fn launch_button(
    label: impl IntoReactive<SharedString> + 'static,
    accessibility: impl IntoReactive<SharedString> + 'static,
    glyph: impl Fn() -> IconName + 'static,
    turning: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let nothing: Option<View> = None;
    shaped(
        Shape::Roomy,
        Look::Fill,
        true,
        nothing,
        move || Some(glyph()),
        None,
        None,
        turning,
        label,
        accessibility,
        disabled,
        on_press,
    )
}

/// The web's red action, white on the danger's fill (`px-3 py-2
/// rounded-xl`): a synthesis's Stop.
pub fn danger_button(
    label: &'static str,
    glyph: Option<IconName>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    shaped_button(
        Shape::Danger,
        Look::DangerFill,
        label,
        glyph,
        || false,
        on_press,
    )
}

/// A bar as wide as it is laid out, `height` tall, showing `fraction` of a
/// whole in the brand's color over the track's tan (memory against budget).
pub fn fraction_bar(height: f32, fraction: impl Fn() -> f32 + 'static) -> impl IntoElement {
    let width = signal(0.0_f32);
    view()
        .w_full()
        .h(px(height))
        .rounded(px(height / 2.0))
        .overflow_hidden()
        .bg(palette::border_soft())
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
        .child(
            view()
                .h_full()
                .rounded(px(height / 2.0))
                .bg(palette::accent())
                .w(move || px(width.get() * fraction().clamp(0.0, 1.0))),
        )
}

/// The input as the page's text box that takes ⌘+Enter itself, as the web
/// Studio's textareas do ([`crate::store::page_text_focused`]): the shortcut
/// generates only while it has the keyboard focus.
pub fn takes_page_shortcut(input: nsh_core::element::Input) -> nsh_core::element::Input {
    input
        .on_focus(|| crate::store::page_text_focused().set(true))
        .on_blur(|| crate::store::page_text_focused().set(false))
}

/// The web Studio's `MicRecorder`: the record button (the brand's, red while
/// it records), and beside it the web's `flex-1` column — what the button
/// leaves, however narrow the card is — with the word over the bar (`REC
/// 1.2s`, else `Ready (16-bit WAV)`), breaking where the web's does in a
/// narrow one, its clip badge, and the bar itself, colored by the last peak
/// (red clipping, amber loud, green otherwise). `toggle` starts and stops
/// the recording.
pub fn mic_recorder(
    meter: impl Fn() -> MicMeter + Copy + 'static,
    start_label: &'static str,
    stop_label: &'static str,
    toggle: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    view().w_full().flex_col().items_start().child(
        view()
            .w_full()
            .flex_row()
            .items_center()
            .gap_3()
            .child(record_button(meter, start_label, stop_label, toggle))
            .child(
                view()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap_1()
                    .child(mic_status(meter))
                    .child(mic_bar(meter)),
            ),
    )
}

/// [`mic_recorder`] as a flex item sized by its content, as the web's stands
/// in a row of a wrap (the `F5-TTS` form's): its column only as wide as the
/// word over its bar, and so narrower while it records (`REC 1.2s`).
pub fn mic_recorder_snug(
    meter: impl Fn() -> MicMeter + Copy + 'static,
    start_label: &'static str,
    stop_label: &'static str,
    toggle: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(record_button(meter, start_label, stop_label, toggle))
        .child(
            view()
                .w(move || px(mic_status_width(meter())))
                .flex_col()
                .gap_1()
                .child(mic_status(meter))
                .child(mic_bar(meter)),
        )
}

/// How wide the recorder's column stands when its content sizes it: its
/// word, and the clip badge beside it while it shows.
fn mic_status_width(meter: MicMeter) -> f32 {
    let word = measure_text(
        &format!("{} 12px {MONO}", FontWeight::NORMAL.0),
        &meter.status(),
    )
    .0;
    if meter.clipping {
        word + measure_text(
            &format!(
                "{} 10px -apple-system, system-ui, sans-serif",
                FontWeight::SEMIBOLD.0
            ),
            "Clipping detected (peak ≥ 0.92)",
        )
        .0 + 12.0
    } else {
        word
    }
}

/// [`mic_recorder`] on one line, as the web's `compact` recorder (a drop
/// zone's): the button names the elapsed time while it records, and the bar
/// and its `CLIP` show only then.
pub fn mic_recorder_compact(
    meter: impl Fn() -> MicMeter + Copy + 'static,
    start_label: &'static str,
    stop_label: &'static str,
    toggle: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            button()
                .on_press(toggle)
                .accessibility_label(move || {
                    SharedString::from(if meter().recording {
                        stop_label
                    } else {
                        start_label
                    })
                })
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_1p5()
                .rounded(px(8.0))
                .text_xs()
                .style_when(
                    move || meter().recording,
                    |style| style.bg(palette::danger_fill()),
                )
                .style_when(
                    move || !meter().recording,
                    |style| {
                        style
                            .border_1()
                            .border_color(palette::border())
                            .bg(palette::card())
                    },
                )
                .active(|style| style.opacity(0.85))
                .child(
                    icon()
                        .name(move || {
                            if meter().recording {
                                IconName::Square
                            } else {
                                IconName::Mic
                            }
                        })
                        .size(14.0)
                        .tint(move || {
                            Tint::from(if meter().recording {
                                palette::on_accent()
                            } else {
                                palette::text()
                            })
                        }),
                )
                .child(
                    text(move || {
                        SharedString::from(if meter().recording {
                            format!("{} ({}s)", stop_label, meter().elapsed_secs())
                        } else {
                            start_label.to_owned()
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || {
                        if meter().recording {
                            palette::on_accent()
                        } else {
                            palette::text()
                        }
                    }),
                ),
        )
        .child(when(
            move || meter().recording,
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(view().w(px(80.0)).h(px(8.0)).child(mic_bar(meter)))
                    .child(when(
                        move || meter().clipping,
                        || {
                            text("CLIP")
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::danger())
                        },
                    ))
            },
        ))
}

/// The recorder's button: the brand's while idle, red while it records; the
/// microphone or the stop square, and the label the page gives each.
fn record_button(
    meter: impl Fn() -> MicMeter + Copy + 'static,
    start_label: &'static str,
    stop_label: &'static str,
    toggle: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    button()
        .on_press(toggle)
        .accessibility_label(move || {
            SharedString::from(if meter().recording {
                stop_label
            } else {
                start_label
            })
        })
        .flex_row()
        .items_center()
        .gap_2()
        .px_4()
        .py_2p5()
        .rounded(px(12.0))
        .style_when(
            move || meter().recording,
            |style| style.bg(palette::danger_fill()),
        )
        .style_when(
            move || !meter().recording,
            |style| style.bg(palette::accent()),
        )
        .active(|style| style.opacity(0.85))
        .child(
            icon()
                .name(move || {
                    if meter().recording {
                        IconName::Square
                    } else {
                        IconName::Mic
                    }
                })
                .size(16.0)
                .tint(move || Tint::from(palette::on_accent())),
        )
        .child(
            text(move || {
                SharedString::from(if meter().recording {
                    stop_label
                } else {
                    start_label
                })
            })
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette::on_accent),
        )
}

/// The word over the bar, and the badge once a chunk clipped (latched until
/// the next recording, as the web's is).
fn mic_status(meter: impl Fn() -> MicMeter + Copy + 'static) -> impl IntoElement {
    view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        // The word gives up its width to the column it is in, down to its
        // shortest break, as a browser's flex item does.
        .child(
            text(move || SharedString::from(meter().status()))
                .flex_1()
                .min_w_0()
                .text_xs()
                .font_family(MONO)
                .text_color(palette::text_caption()),
        )
        .child(when(
            move || meter().clipping,
            || {
                text("Clipping detected (peak ≥ 0.92)")
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(4.0))
                    .bg(palette::danger().opacity(0.15))
                    .text_color(palette::danger())
            },
        ))
}

/// The recorder's level: as wide as its column, colored by the last peak
/// (red clipping, amber loud, green otherwise) and standing as wide as the
/// louder of the level and the peak's share.
fn mic_bar(meter: impl Fn() -> MicMeter + Copy + 'static) -> impl IntoElement {
    view()
        .w_full()
        .h(px(10.0))
        .rounded(px(5.0))
        // The web's `bg-[#ECE9DF]`, `#262624` at night: a well that shows on the card.
        .bg(palette::well())
        .child(
            view()
                .h_full()
                .rounded(px(5.0))
                .bg(move || {
                    let peak = meter().peak;
                    if peak >= CLIP_LEVEL {
                        palette::danger()
                    } else if peak >= 0.72 {
                        palette::accent()
                    } else {
                        palette::ok()
                    }
                })
                .w(move || relative(meter().width())),
        )
}

/// A round button of one glyph with no border, as the web Studio's ghost
/// icon buttons beside a player (Restart); dimmed while `disabled`.
pub fn icon_ghost(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .disabled(disabled)
        .accessibility_label(label)
        .size(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(16.0))
        .active(|s| s.bg(palette::track()))
        .disabled_style(|s| s.opacity(0.45))
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(palette::text_body())),
        )
}

/// A square of one glyph, 32 on a side, bordered.
pub fn icon_square(
    name: IconName,
    label: &'static str,
    on_press: impl Fn() + 'static,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    button()
        .on_press(on_press)
        .disabled(disabled)
        .accessibility_label(label)
        .size(px(32.0))
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .border_1()
        .border_color(palette::border)
        .active(|s| s.bg(palette::track()))
        .disabled_style(|s| s.opacity(0.45))
        .child(
            icon()
                .name(name)
                .size(14.0)
                .tint(move || Tint::from(palette::text_body())),
        )
}

/// A one-line field of the settings drawer, as the web's `px-3 py-2
/// text-xs rounded-xl` on the drawer's cream: 34 tall, bound to a value
/// read through `get` and written through `set`; `masked` hides what is
/// typed (the web's `type="password"`).
pub fn settings_field(
    placeholder: &'static str,
    masked: bool,
    get: impl Fn() -> String + 'static,
    set: impl Fn(String) + 'static,
) -> nsh_core::element::Input {
    typed_input()
        .masked(masked)
        .multiline(false)
        .value(get)
        .on_change(move |text: &str| set(text.to_owned()))
        .placeholder(placeholder)
        .label(placeholder)
        .h(px(34.0))
        .px_3()
        .text_xs()
        .rounded(px(12.0))
        .border_1()
        .border_color(palette::settings_line())
        .bg(palette::settings_fill())
        .text_color(palette::text)
        .focus(|s| s.border_color(palette::accent))
        .w_full()
}

/// How much room a one-line field gives its words, as the web's class
/// lists do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// `px-2 py-1`: 26 tall — a compact input or select.
    Short,
    /// `px-2.5 py-1.5`: 30 tall.
    Regular,
    /// `px-2.5 py-2`: 34 tall.
    Tall,
    /// `px-3 py-1.5`: 30 tall, a little more at either side.
    RegularWide,
    /// `px-3 py-2`: 34 tall, a little more at either side.
    TallWide,
    /// `px-1.5 py-1`: 26 tall, less at either side (a number field beside a
    /// text one).
    Narrow,
}

impl Room {
    /// How tall the field stands.
    fn height(self) -> f32 {
        match self {
            Self::Short | Self::Narrow => 26.0,
            Self::Regular | Self::RegularWide => 30.0,
            Self::Tall | Self::TallWide => 34.0,
        }
    }

    /// The room at either side of its words.
    fn pad_x(self) -> f32 {
        match self {
            Self::Narrow => 6.0,
            Self::Short => 8.0,
            Self::Regular | Self::Tall => 10.0,
            Self::RegularWide | Self::TallWide => 12.0,
        }
    }
}

/// A one-line field's fill, as the web's: the page's cream, or the white
/// of the card it sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// `bg-[#FAF9F5]`.
    Cream,
    /// `bg-white`.
    White,
}

impl Fill {
    fn color(self) -> AdaptiveColor {
        match self {
            Self::Cream => palette::inner(),
            Self::White => palette::card(),
        }
    }
}

/// How the web Studio dresses a one-line field or a select: the room around
/// its words, what it is filled with, and how its words are set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dress {
    /// How much room around its words.
    pub room: Room,
    /// What it is filled with.
    pub fill: Fill,
    /// The family its words are set in.
    pub face: Face,
    /// How heavy its words are.
    pub weight: FontWeight,
    /// Whether what is typed shows: the web's `type="password"` hides it.
    pub secret: bool,
    /// Its corners (`rounded-lg`: 8).
    pub radius: f32,
}

impl Dress {
    /// A field's in the room and on the fill the web gives it: the system's
    /// face, its words the usual weight, and shown.
    #[must_use]
    pub const fn new(room: Room, fill: Fill) -> Self {
        Self {
            room,
            fill,
            face: Face::System,
            weight: FontWeight::NORMAL,
            secret: false,
            radius: 8.0,
        }
    }

    /// With the web's larger corners (`rounded-xl`: 12).
    #[must_use]
    pub const fn rounded(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// With its words in the monospace face (`font-mono`).
    #[must_use]
    pub const fn mono(mut self) -> Self {
        self.face = Face::Mono;
        self
    }

    /// With its words the web's `font-medium`.
    #[must_use]
    pub const fn medium(mut self) -> Self {
        self.weight = FontWeight::MEDIUM;
        self
    }

    /// Hiding what is typed (the web's `type="password"`).
    #[must_use]
    pub const fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// The CSS `font` its words are measured in: the weight, 12 points, the
    /// family (the web's monospace stack; its first is what the client's
    /// `MONO` names too).
    fn font(self) -> String {
        let family = match self.face {
            Face::Mono => MONO,
            Face::System | Face::Editorial => "-apple-system, system-ui, sans-serif",
        };
        format!("{} 12px {family}", self.weight.0)
    }
}

/// A one-line field of a page's state at the web's size, bound both ways.
pub fn small_field<S: Clone + 'static>(
    page: fn() -> Signal<S>,
    placeholder: &'static str,
    mono: bool,
    get: impl Fn(&S) -> String + Copy + 'static,
    set: impl Fn(&mut S, String) + Copy + 'static,
) -> nsh_core::element::Input {
    let dress = if mono {
        Dress::new(Room::Regular, Fill::Cream).mono()
    } else {
        Dress::new(Room::Regular, Fill::Cream)
    };
    field_in(page, placeholder, dress, get, set)
}

/// A one-line field dressed as the web gives it, bound both ways.
pub fn field_in<S: Clone + 'static>(
    page: fn() -> Signal<S>,
    placeholder: &'static str,
    dress: Dress,
    get: impl Fn(&S) -> String + Copy + 'static,
    set: impl Fn(&mut S, String) + Copy + 'static,
) -> nsh_core::element::Input {
    typed_input()
        .masked(dress.secret)
        .multiline(false)
        .value(move || page().with(get))
        .on_change(move |text: &str| {
            let value = text.to_owned();
            page().update(|state| set(state, value));
        })
        .placeholder(placeholder)
        .label(placeholder)
        .h(px(dress.room.height()))
        .px(px(dress.room.pad_x()))
        .text_xs()
        .when(dress.face == Face::Mono, |input| input.font_family(MONO))
        .font_weight(dress.weight)
        .rounded(px(dress.radius))
        .border_1()
        .border_color(palette::border)
        .bg(dress.fill.color())
        .text_color(palette::text)
        .focus(|s| s.border_color(palette::accent))
        .w_full()
}

/// A field that hides what is typed (the web's `type="password"`), at the
/// web's `w-56 rounded-lg px-2.5 py-1 text-[11px]`: 224 wide and 26 tall,
/// a key beside a button.
pub fn short_secret_field<S: Clone + 'static>(
    page: fn() -> Signal<S>,
    placeholder: &'static str,
    get: impl Fn(&S) -> String + Copy + 'static,
    set: impl Fn(&mut S, String) + Copy + 'static,
) -> impl IntoElement {
    field_in(
        page,
        placeholder,
        Dress::new(Room::Short, Fill::Cream).secret(),
        get,
        set,
    )
    .w(px(224.0))
    .flex_shrink_0()
    .text_size(px(11.0))
}

/// How wide a `<select>` is on the web: as wide as its widest option, with
/// the room the trigger gives around it and the browser's room for its
/// chevron (16), inside its edge (2); with no option but the placeholder
/// (the web's single "none yet" one), as wide as that.
pub fn select_width(options: &[SharedString], placeholder: &str, dress: Dress) -> f32 {
    let font = dress.font();
    let only = if options.is_empty() {
        Some(measure_text(&font, placeholder).0)
    } else {
        None
    };
    let widest = options
        .iter()
        .map(|title| measure_text(&font, title).0)
        .chain(only)
        .fold(0.0_f32, f32::max);
    widest + 2.0 * dress.room.pad_x() + 2.0 + 16.0
}

/// [`select_width`] for a choice's options and its placeholder.
fn widest_of(titles: &[(SharedString, SharedString)], placeholder: &str, dress: Dress) -> f32 {
    let options: Vec<SharedString> = titles.iter().map(|(_, title)| title.clone()).collect();
    select_width(&options, placeholder, dress)
}

/// A choice at the web's size: a trigger naming the one chosen, as wide as
/// the widest of its options, as the browser's own `<select>` is.
pub fn small_choice(
    current: impl Fn() -> Option<SharedString> + 'static,
    items: Vec<(SharedString, SharedString)>,
    placeholder: &'static str,
    label: &'static str,
    on_pick: impl Fn(&SharedString) + 'static,
) -> impl IntoElement {
    choice_in(
        current,
        items,
        placeholder,
        label,
        on_pick,
        Dress::new(Room::Regular, Fill::Cream),
    )
}

/// [`small_choice`] dressed as the web gives it.
pub fn choice_in(
    current: impl Fn() -> Option<SharedString> + 'static,
    items: Vec<(SharedString, SharedString)>,
    placeholder: &'static str,
    label: &'static str,
    on_pick: impl Fn(&SharedString) + 'static,
    dress: Dress,
) -> impl IntoElement {
    let titles: Vec<(SharedString, SharedString)> = items
        .iter()
        .map(|(value, title)| (value.clone(), title.clone()))
        .collect();
    let min_width = widest_of(&titles, placeholder, dress);
    let items: Vec<SelectItem> = items
        .into_iter()
        .map(|(value, title)| SelectItem::new(value, title))
        .collect();
    let current = Rc::new(current);
    let shown = current.clone();
    // The chosen one's title, as the web's select shows it.
    let titles = Rc::new(titles);
    let title_of = move || {
        shown().map(|value| {
            titles
                .iter()
                .find(|(candidate, _)| *candidate == value)
                .map_or(value, |(_, title)| title.clone())
        })
    };
    select()
        .items(items)
        .value(move || current())
        .on_change(move |next: &Option<SharedString>| {
            if let Some(value) = next {
                on_pick(value);
            }
        })
        .accessibility_label(label)
        .offset(px(4.0))
        .popup_style(|s| {
            s.p_1()
                .rounded(px(8.0))
                .border_1()
                .border_color(palette::border)
                .bg(palette::card)
        })
        .render_item(|entry: &SelectEntry| {
            view().px_2().py_1().child(
                text(entry.title.clone())
                    .text_xs()
                    .text_color(palette::text),
            )
        })
        .trigger(
            // The web's is the browser's own `<select>`: its words at the
            // left, the chevron at the right, as wide as its widest option.
            // Chrome stands a select a pixel taller than an input of the
            // same room (31 for `py-1.5`, 27 for `py-1`).
            view()
                .h(px(dress.room.height() + 1.0))
                .min_w(px(min_width))
                .px(px(dress.room.pad_x()))
                .flex_row()
                .items_center()
                .gap_1()
                .rounded(px(dress.radius))
                .border_1()
                .border_color(palette::border)
                .bg(dress.fill.color())
                .child(
                    text(move || title_of().unwrap_or_else(|| placeholder.into()))
                        .text_xs()
                        .when(dress.face == Face::Mono, |words| words.font_family(MONO))
                        .font_weight(dress.weight)
                        .text_color(palette::text)
                        .flex_1(),
                )
                .child(
                    icon()
                        .name(IconName::ChevronDown)
                        .size(12.0)
                        .tint(move || Tint::from(palette::text_muted())),
                ),
        )
}

/// A label over a field: 11 points, muted.
pub fn field_label(label: &'static str) -> impl IntoElement {
    text(label)
        .text_size(px(11.0))
        .text_color(palette::text_muted)
}

/// The name of a form's field over it, as the web Studio's forms word them
/// (`text-xs font-medium`): 12 points, medium, in `tone`.
pub fn form_label(label: &'static str, tone: impl Fn() -> AdaptiveColor + 'static) -> Text {
    text(label)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(tone)
}

/// A small form in a dialog, as a desktop app draws one: a card 400 points
/// wide and as tall as its content, centered over a backdrop a press on
/// which runs `close` (Escape too). `nsh_base`'s dialog has no look of its
/// own, and its form sheet fills the window on macOS; so the card and the
/// backdrop are the app's own, as the expanded artifact's are. `title` names
/// the dialog for assistive technology.
pub fn form_dialog(
    title: &'static str,
    close: impl Fn() + Copy + 'static,
    body: impl IntoElement,
) -> impl IntoElement {
    dialog()
        .label(title)
        .on_cancel(close)
        .child(overlay().inset_0().bg(palette::scrim()).on_press(close))
        .child(
            overlay()
                .inset_0()
                .p_4()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    // Its own press, so one inside the card is not the
                    // backdrop's.
                    view()
                        .on_press(|| {})
                        .w(px(400.0))
                        .flex_col()
                        .gap_4()
                        .p_6()
                        .rounded(move || theme().radius)
                        .border_1()
                        .border_color(move || theme().border)
                        .bg(move || theme().background)
                        .shadow_lg()
                        .child(
                            text(title)
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(body),
                ),
        )
}

/// A copy button as the web draws it: a glyph and a word, 10 points.
pub fn copy_button(
    copied: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let copied = Rc::new(copied);
    let glyph_copied = copied.clone();
    let tint_copied = copied.clone();
    let word_copied = copied;
    button()
        .on_press(press)
        .accessibility_label("Copy")
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            icon()
                .name(move || {
                    if glyph_copied() {
                        IconName::Check
                    } else {
                        IconName::Copy
                    }
                })
                .size(12.0)
                .tint(move || {
                    Tint::from(if tint_copied() {
                        palette::ok()
                    } else {
                        palette::text_subtle()
                    })
                }),
        )
        .child(
            text(move || SharedString::from(if word_copied() { "Copied" } else { "Copy" }))
                .text_size(px(10.0))
                .text_color(palette::text_subtle),
        )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_keep_a_transcripts_line_breaks_and_paragraphs_as_text() {
        let document = Document::new(paragraphs_of("First line.\nSecond line.\n\nNew paragraph."));
        assert_eq!(
            document.plain_text(),
            "First line.\nSecond line.\n\nNew paragraph."
        );
        // Marks are characters: nothing here would be read as formatting.
        let marked = Document::new(paragraphs_of("*not emphasis* # not a title"));
        assert_eq!(marked.plain_text(), "*not emphasis* # not a title");
        assert_eq!(paragraphs_of(""), Vec::<Block>::new());
    }

    #[test]
    fn test_should_give_each_text_size_the_line_the_web_does() {
        // Tailwind's steps, then a size under the root's `line-height: 1.5`.
        for (size, line) in [
            (12.0, 16.0),
            (14.0, 20.0),
            (16.0, 24.0),
            (18.0, 28.0),
            (20.0, 28.0),
            (24.0, 32.0),
            (30.0, 36.0),
            (36.0, 40.0),
            (11.0, 16.5),
            (10.0, 15.0),
        ] {
            assert!(
                (line_of(size) - line).abs() < 0.001,
                "{size} points on {}",
                line_of(size)
            );
        }
    }

    #[test]
    fn test_should_word_a_sentence_apart_as_the_web_does() {
        // Each keeps its words: a mark is not a character of them.
        assert_eq!(strong("Advanced API Lab").plain_text(), "Advanced API Lab");
        assert_eq!(
            code("/v1/train/sessions/*").plain_text(),
            "/v1/train/sessions/*"
        );
        let guided = link("Guided Fine-Tuning", "#guided-fine-tuning");
        assert_eq!(guided.plain_text(), "Guided Fine-Tuning");
        assert!(matches!(
            guided,
            Inline::Link { ref url, .. } if url == "#guided-fine-tuning"
        ));
    }

    #[test]
    fn test_should_stand_a_bordered_button_at_the_height_the_web_measured() {
        // Its line and its room, and the edge Chrome draws inside.
        for (shape, height) in [
            (Shape::Snug, 20.0 + 2.0 / 3.0),
            (Shape::Compact, 24.0 + 2.0 / 3.0),
            (Shape::CompactText, 26.0),
            (Shape::CompactTextPanel, 26.0),
            (Shape::Card, 30.0),
            (Shape::Panel, 30.0),
            (Shape::PanelTall, 34.0),
            (Shape::Standard, 34.0),
            (Shape::HeadAction, 26.0),
            (Shape::FormAction, 32.0),
        ] {
            assert!(
                (shape.height(Look::Plain) - height).abs() < 0.001,
                "{shape:?} stands at {}",
                shape.height(Look::Plain)
            );
        }
        // The wizard's own action has no edge: 36; the `F5-TTS` workbench's
        // filled ones stand their body alone: 24, and the 30 the footer row
        // stretches the save to.
        assert!((Shape::Roomy.height(Look::Fill) - 36.0).abs() < 0.001);
        assert!((Shape::HeadAction.height(Look::FillMedium) - 24.0).abs() < 0.001);
        assert!((Shape::FormAction.height(Look::FillMedium) - 30.0).abs() < 0.001);
    }

    #[test]
    fn test_should_give_a_room_its_height_and_its_side_room_as_the_web_does() {
        for (room, height, pad_x) in [
            (Room::Short, 26.0, 8.0),
            (Room::Regular, 30.0, 10.0),
            (Room::RegularWide, 30.0, 12.0),
            (Room::Tall, 34.0, 10.0),
            (Room::TallWide, 34.0, 12.0),
            (Room::Narrow, 26.0, 6.0),
        ] {
            assert_eq!(room.height(), height, "{room:?}");
            assert_eq!(room.pad_x(), pad_x, "{room:?}");
        }
    }

    #[test]
    fn test_should_touch_the_segments_of_a_flush_switch_and_count_in_its_name() {
        // The Music page's header: Regular's segments, no gap between them.
        assert_eq!(SegmentSize::Flush.gap(), 0.0);
        assert_eq!(SegmentSize::Regular.gap(), 4.0);
        assert_eq!(SegmentSize::Flush.track(), SegmentSize::Regular.track());
        assert_eq!(SegmentSize::Flush.segment(), SegmentSize::Regular.segment());
        assert_eq!(SegmentSize::Flush.text(), SegmentSize::Regular.text());
        // A count is the switch's to word: the segment gives the bare number.
        let count = Segment::new("Library", true).suffix(|| "1".to_owned());
        assert_eq!(count.suffix.map(|count| count()).as_deref(), Some("1"));
    }
}
