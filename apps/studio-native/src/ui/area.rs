//! The web Studio's fields of several lines, as the class lists of its
//! `<textarea>`s draw them: the size of the type and the height of its line,
//! the room around the text, the corners, the fill and the border. A page
//! names the web's recipe and the rows the web gives it, and the field's
//! height follows — the rows in that room — so it holds exactly the lines
//! the web's does, where a height chosen by eye cut the last of them.

use nsh_core::{
    element::{Input, SubmitBehavior},
    prelude::*,
};

use super::{
    controls::typed_input,
    palette,
    parts::{MONO, SERIF},
};

/// The face a field is set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// The system's.
    System,
    /// The web's `font-mono`: what is written for a machine, or in columns.
    Mono,
    /// The web's `font-serif-editorial`: what is written to be read aloud.
    Editorial,
}

impl Face {
    /// The family the field is given, none for the system's own.
    pub(super) fn family(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::Mono => Some(MONO),
            Self::Editorial => Some(SERIF),
        }
    }
}

/// A field on a card: white by day, and at night the page's `#141413`, one
/// step below the card, as the web's `bg-white` is there (`dark:bg-[#141413]`).
fn on_card() -> AdaptiveColor {
    AdaptiveColor::rgb(0x00FF_FFFF, 0x0014_1413)
}

/// How the web Studio draws one of its fields of several lines: what the
/// class list of its `<textarea>` says of its type, its line, the room
/// around the text, its corners, its fill and its border. Its height is
/// not among them: that is the rows in that room ([`Self::height`]).
///
/// The web's borders of a field differ in tint by page (`#E5E2D9`; black at
/// a tenth or a twelfth by day, white so at night), within a step of one
/// another: all are drawn as the one [`palette::border`], as the client's
/// one-line fields are. The settings drawer's are its own, and are kept.
#[derive(Debug, Clone, Copy)]
pub struct AreaStyle {
    /// The type's size.
    size: f32,
    /// A line's height.
    line: f32,
    /// The room at the left and right of the text.
    pad_x: f32,
    /// The room above and below the text.
    pad_y: f32,
    /// The corners.
    radius: f32,
    /// The face.
    face: Face,
    /// The fill.
    fill: fn() -> AdaptiveColor,
    /// The border.
    border: fn() -> AdaptiveColor,
}

impl AreaStyle {
    #[allow(
        clippy::too_many_arguments,
        reason = "what a class list says of a field: its type, its line, the room on either side \
                  and above and below, its corners, its face, its fill and its border"
    )]
    const fn new(
        size: f32,
        line: f32,
        pad_x: f32,
        pad_y: f32,
        radius: f32,
        face: Face,
        fill: fn() -> AdaptiveColor,
        border: fn() -> AdaptiveColor,
    ) -> Self {
        Self {
            size,
            line,
            pad_x,
            pad_y,
            radius,
            face,
            fill,
            border,
        }
    }

    /// How tall the field is with `rows` lines of text in it: the lines,
    /// the room above and below, and the border — the box the browser
    /// gives a `<textarea rows>` under `box-sizing: border-box`.
    #[must_use]
    pub fn height(self, rows: u32) -> f32 {
        // A count of lines, never large.
        #[allow(clippy::cast_precision_loss)]
        let lines = rows.max(1) as f32;
        self.line * lines + 2.0 * self.pad_y + 2.0
    }

    /// `p-2.5 text-xs` on the page's cream, a line of 16: the Advanced API
    /// Lab's prompt and completion, the clone wizard's transcript.
    pub const CREAM: Self = Self::new(
        12.0,
        16.0,
        10.0,
        10.0,
        12.0,
        Face::System,
        palette::inner,
        palette::border,
    );

    /// `p-2.5 text-xs leading-relaxed` on the page's cream: the Music page's
    /// prompt, the Transcribe page's reference script.
    pub const CREAM_RELAXED: Self = Self::new(
        12.0,
        19.5,
        10.0,
        10.0,
        12.0,
        Face::System,
        palette::inner,
        palette::border,
    );

    /// `p-2.5 font-mono text-xs` on the page's cream: the Music page's
    /// lyrics, the wizard's data.
    pub const CREAM_MONO: Self = Self::new(
        12.0,
        16.0,
        10.0,
        10.0,
        12.0,
        Face::Mono,
        palette::inner,
        palette::border,
    );

    /// `p-3 font-mono text-xs leading-relaxed` on the page's cream: the
    /// Decide page's state.
    pub const STATE: Self = Self::new(
        12.0,
        19.5,
        12.0,
        12.0,
        12.0,
        Face::Mono,
        palette::inner,
        palette::border,
    );

    /// `p-2 font-mono text-[11px] rounded-lg` on a card: the Decide page's
    /// options. A line is what a page leaves a type of 11: one and a half
    /// of it, the root's `line-height`.
    pub const OPTIONS: Self = Self::new(
        11.0,
        16.5,
        8.0,
        8.0,
        8.0,
        Face::Mono,
        palette::card,
        palette::border,
    );

    /// `p-2 text-xs` on a card: the wizard's idea of its data.
    pub const CARD: Self = Self::new(
        12.0,
        16.0,
        8.0,
        8.0,
        12.0,
        Face::System,
        on_card,
        palette::border,
    );

    /// `px-3 py-1.5 text-xs rounded-lg` on a card: the `F5-TTS` form's
    /// transcript.
    pub const CARD_SNUG: Self = Self::new(
        12.0,
        16.0,
        12.0,
        6.0,
        8.0,
        Face::System,
        on_card,
        palette::border,
    );

    /// `px-3 py-2 text-xs` on a card: the Video page's negative prompt.
    pub const CARD_WIDE: Self = Self::new(
        12.0,
        16.0,
        12.0,
        8.0,
        12.0,
        Face::System,
        on_card,
        palette::border,
    );

    /// `px-3 py-2.5 text-xs leading-relaxed` on a card: the Video page's
    /// prompt.
    pub const CARD_RELAXED: Self = Self::new(
        12.0,
        19.5,
        12.0,
        10.0,
        12.0,
        Face::System,
        on_card,
        palette::border,
    );

    /// `p-3 text-sm` on the page's cream, the browser's own line of 20: the
    /// `F5-TTS` workbench's text.
    pub const PROSE_PLAIN: Self = Self::new(
        14.0,
        20.0,
        12.0,
        12.0,
        12.0,
        Face::System,
        palette::inner,
        palette::border,
    );

    /// `p-3 text-sm leading-relaxed` on the page's cream: the `VoxCPM`
    /// workbench's text.
    pub const PROSE: Self = Self::new(
        14.0,
        22.75,
        12.0,
        12.0,
        12.0,
        Face::System,
        palette::inner,
        palette::border,
    );

    /// `p-3.5 font-serif-editorial text-sm leading-relaxed` on the page's
    /// cream: the `IndexTTS` workbench's script.
    pub const EDITORIAL: Self = Self::new(
        14.0,
        22.75,
        14.0,
        14.0,
        12.0,
        Face::Editorial,
        palette::inner,
        palette::border,
    );

    /// `px-3 py-2 text-sm` on a card at four fifths: the Realtime page's
    /// instructions.
    pub const INSTRUCTIONS: Self = Self::new(
        14.0,
        20.0,
        12.0,
        8.0,
        12.0,
        Face::System,
        palette::veiled,
        palette::border,
    );

    /// `px-3 py-2 text-xs` on the drawer's cream: the settings drawer's
    /// system prompt.
    pub const SETTINGS: Self = Self::new(
        12.0,
        16.0,
        12.0,
        8.0,
        12.0,
        Face::System,
        palette::settings_fill,
        palette::settings_line,
    );

    /// `p-2 font-mono text-[11px] rounded-lg` on the drawer's white: the
    /// settings drawer's JSON schema. A line is what the drawer's `text-sm`
    /// leaves a type of 11 — twenty fourteenths of it — so seven lines are
    /// the 110 the browser measures.
    pub const SETTINGS_SCHEMA: Self = Self::new(
        11.0,
        20.0 / 14.0 * 11.0,
        8.0,
        8.0,
        8.0,
        Face::Mono,
        palette::settings_card,
        palette::settings_line,
    );
}

/// The web Studio's `<textarea rows>` in `style`, bound both ways to
/// `page`: `rows` lines tall ([`AreaStyle::height`]), Return makes a new
/// line, and its border takes the brand's color while it has the focus.
pub fn area<S: Clone + 'static>(
    page: fn() -> Signal<S>,
    placeholder: &'static str,
    style: AreaStyle,
    rows: u32,
    get: impl Fn(&S) -> String + Copy + 'static,
    set: impl Fn(&mut S, String) + Copy + 'static,
) -> Input {
    area_bound(
        placeholder,
        style,
        rows,
        move || page().with(get),
        move |value| {
            page().update(|state| set(state, value));
        },
    )
}

/// [`area`] for a field whose state is not a page's: read through `get`
/// and written through `set`.
pub fn area_bound(
    placeholder: &'static str,
    style: AreaStyle,
    rows: u32,
    get: impl Fn() -> String + 'static,
    set: impl Fn(String) + 'static,
) -> Input {
    let input = typed_input()
        .multiline(true)
        .submit_behavior(SubmitBehavior::Newline)
        .value(get)
        .on_change(move |text: &str| set(text.to_owned()))
        .placeholder(placeholder)
        .label(placeholder)
        .text_size(px(style.size))
        .line_height(px(style.line))
        .h(px(style.height(rows)))
        .px(px(style.pad_x))
        .py(px(style.pad_y))
        .rounded(px(style.radius))
        .border_1()
        .border_color(style.border)
        .bg(style.fill)
        .text_color(palette::text)
        .focus(|s| s.border_color(palette::accent))
        .w_full();
    match style.face.family() {
        Some(family) => input.font_family(family),
        None => input,
    }
}

#[cfg(test)]
impl AreaStyle {
    /// Every recipe.
    const fn all() -> [Self; 15] {
        [
            Self::CREAM,
            Self::CREAM_RELAXED,
            Self::CREAM_MONO,
            Self::STATE,
            Self::OPTIONS,
            Self::CARD,
            Self::CARD_SNUG,
            Self::CARD_WIDE,
            Self::CARD_RELAXED,
            Self::PROSE_PLAIN,
            Self::PROSE,
            Self::EDITORIAL,
            Self::INSTRUCTIONS,
            Self::SETTINGS,
            Self::SETTINGS_SCHEMA,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{AreaStyle, Face, MONO, SERIF};

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    /// What the browser measured for each of the web's textareas at the
    /// rows it gives it: a recipe must stand as tall.
    #[test]
    fn test_should_stand_as_tall_as_the_web_measured_its_textareas() {
        let measured: [(AreaStyle, u32, f32); 18] = [
            (AreaStyle::CREAM, 2, 54.0),
            (AreaStyle::CREAM_RELAXED, 4, 100.0),
            (AreaStyle::CREAM_RELAXED, 5, 119.5),
            (AreaStyle::CREAM_MONO, 4, 86.0),
            (AreaStyle::CREAM_MONO, 5, 102.0),
            (AreaStyle::STATE, 5, 123.5),
            (AreaStyle::OPTIONS, 3, 67.5),
            (AreaStyle::CARD, 2, 50.0),
            (AreaStyle::CARD_SNUG, 2, 46.0),
            (AreaStyle::CARD_WIDE, 2, 50.0),
            (AreaStyle::CARD_RELAXED, 4, 100.0),
            (AreaStyle::PROSE_PLAIN, 4, 106.0),
            (AreaStyle::PROSE, 6, 162.5),
            (AreaStyle::EDITORIAL, 8, 212.0),
            (AreaStyle::INSTRUCTIONS, 2, 58.0),
            (AreaStyle::SETTINGS, 3, 66.0),
            (AreaStyle::SETTINGS_SCHEMA, 7, 128.0),
            (AreaStyle::SETTINGS_SCHEMA, 1, 33.71),
        ];
        for (style, rows, height) in measured {
            assert!(
                near(style.height(rows), height),
                "{style:?} at {rows} rows: {} against the web's {height}",
                style.height(rows),
            );
        }
    }

    /// Every recipe's line holds its type, and its room is room.
    #[test]
    fn test_should_give_every_recipe_a_line_taller_than_its_type() {
        for style in AreaStyle::all() {
            assert!(
                style.line >= style.size,
                "{style:?}: a line shorter than its type"
            );
            assert!(style.height(1) > style.line, "{style:?}");
        }
    }

    /// A field asked for no rows is one line tall, never nothing.
    #[test]
    fn test_should_give_no_rows_one_line() {
        assert_eq!(AreaStyle::CREAM.height(0), AreaStyle::CREAM.height(1));
    }

    /// Only the monospace and the editorial recipes are set in a family of
    /// their own; the system's takes the page's.
    #[test]
    fn test_should_set_a_family_only_where_the_web_does() {
        assert_eq!(Face::System.family(), None);
        assert_eq!(Face::Mono.family(), Some(MONO));
        assert_eq!(Face::Editorial.family(), Some(SERIF));
        for style in AreaStyle::all() {
            assert_eq!(
                style.face.family().is_some(),
                style.face != Face::System,
                "{style:?}"
            );
        }
    }
}
