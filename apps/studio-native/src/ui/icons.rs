//! The rail's icons: lucide's glyphs (lucide-react, ISC), stroked in a 24 × 24
//! box with the tint. Drawn on a canvas, as the Rust gallery draws its own,
//! so they follow the appearance: the tint is read in the canvas's binding.

use std::f32::consts::{PI, TAU};

use nsh_core::{
    canvas::{LineCap, LineJoin},
    prelude::*,
};

/// A glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum IconName {
    /// A speech bubble.
    Chat,
    /// A telephone handset.
    Phone,
    /// A telephone handset put down.
    PhoneOff,
    /// Vertical bars of sound.
    AudioLines,
    /// A microphone.
    Mic,
    /// A radio: a dot between two arcs on each side.
    Radio,
    /// A flame: the Training Studio.
    Flame,
    /// A lightning bolt: a few-step adapter's badge.
    Zap,
    /// A ring missing its upper-right arc: lucide's `loader-circle`
    /// (`Loader2`), which the web Studio turns while something works.
    LoaderCircle,
    /// A wand with four sparks: lucide's `Wand2` (`wand-sparkles`).
    Wand,
    /// A note.
    Music,
    /// A film frame.
    Film,
    /// A balance scale.
    Scale,
    /// A speedometer: a dial and its needle.
    Gauge,
    /// A picture with a plus: attach an image.
    ImagePlus,
    /// A triangle, a square and a circle.
    Shapes,
    /// A four-pointed spark with two small ones.
    Sparkles,
    /// A chip.
    Cpu,
    /// The sun.
    Sun,
    /// The moon.
    Moon,
    /// An arrow up.
    ArrowUp,
    /// A filled square.
    Square,
    /// A terminal: a prompt and a cursor.
    Terminal,
    /// A plus.
    #[default]
    Plus,
    /// A trash can.
    Trash,
    /// A pencil.
    Pencil,
    /// Three sliders.
    Sliders,
    /// Two sheets.
    Copy,
    /// A tick.
    Check,
    /// A ring with a tick: the load that became ready.
    CheckCircle,
    /// A ring with a mark: the load that failed.
    AlertCircle,
    /// A branch forking.
    Fork,
    /// A filled play triangle.
    Play,
    /// Two filled pause bars.
    Pause,
    /// An arrow down into a tray.
    Download,
    /// An arrow up out of a tray.
    Upload,
    /// A speaker with its two arcs of sound.
    Volume,
    /// A speaker put on mute.
    VolumeX,
    /// Circular arrows: retry.
    Refresh,
    /// An arrow circling back counter-clockwise: start over, as lucide's
    /// `RotateCcw`.
    RotateCcw,
    /// A power symbol: a circle open at the top and a stroke through it.
    Power,
    /// A disc: a ring with a dot.
    Disc,
    /// A library: four spines, the last leaning.
    Library,
    /// A bookmark with a plus.
    Bookmark,
    /// A magnifier.
    Search,
    /// A magnifier with a minus in it: smaller.
    ZoomOut,
    /// A magnifier with a plus in it: larger.
    ZoomIn,
    /// Three sheets stacked, the top one whole: a dataset.
    Layers,
    /// A picture: a frame with a sun and a mountain in it.
    Image,
    /// A pushpin, standing on its point.
    Pin,
    /// A clock wound back: the history.
    History,
    /// A die showing five.
    Dice,
    /// A chevron pointing down.
    ChevronDown,
    /// A chevron pointing up.
    ChevronUp,
    /// A chevron pointing right.
    ChevronRight,
    /// A cross: dismiss.
    XClose,
    /// The assistant's warm spark: six spokes around a dot.
    WarmSpark,
    /// A panel with its left column marked: the sidebar toggle.
    PanelLeft,
    /// Two arrows out to opposite corners: expand.
    Expand,
    /// Scissors: a cut.
    Scissors,
    /// A pulse: a line that peaks and dips twice.
    Activity,
    /// A database: a disc over two lines of ones.
    Database,
    /// An arrow pointing right.
    ArrowRight,
    /// An open book: a spine between two pages.
    BookOpen,
    /// A ring with a question in it.
    HelpCircle,
    /// A speech bubble with a corner: a conversation.
    MessageSquare,
    /// A rocket.
    Rocket,
    /// A cloud with an arrow up out of it.
    CloudUpload,
    /// A frame open at its upper right, an arrow leaving for it.
    ExternalLink,
    /// A triangle with a mark: a warning.
    TriangleAlert,
    /// Two arrows, one going each way: a comparison.
    ArrowRightLeft,
}

nsh_core::static_reactive!(IconName: IconName);

/// A color for each appearance, as a prop (the gallery's `Tint`): a prop
/// crosses to TSX, which `AdaptiveColor` does not.
#[derive(Debug, Clone, Copy, Default, PartialEq, JsObject)]
pub struct Tint {
    /// In light appearance.
    pub light: Hsla,
    /// In dark appearance.
    pub dark: Hsla,
}

impl From<AdaptiveColor> for Tint {
    fn from(color: AdaptiveColor) -> Self {
        Self {
            light: color.light,
            dark: color.dark,
        }
    }
}

impl Tint {
    /// As the color the canvas draws with, following the appearance.
    #[must_use]
    pub fn adaptive(self) -> AdaptiveColor {
        AdaptiveColor::new(self.light, self.dark)
    }
}

/// The props of [`Icon`].
#[derive(Debug, Clone, Copy, PartialEq, Props)]
pub struct IconProps {
    /// The glyph.
    pub name: Prop<IconName>,
    /// Its width and height, in points.
    #[prop(default = 18.0)]
    pub size: Prop<f32>,
    /// Its color.
    pub tint: Prop<Tint>,
}

/// A glyph stroked with its tint, drawn again when the glyph, the tint or
/// the appearance changes.
#[component]
pub fn Icon(props: IconProps) -> impl IntoElement {
    view()
        .size(move || px(props.size.get()))
        .pointer_events(PointerEvents::None)
        .child(
            canvas(move || {
                let tint = color(props.tint.get().adaptive());
                let scale = props.size.get() / 24.0;
                let painter = Painter::new()
                    .scale(scale, scale)
                    .stroke_color(tint)
                    .fill_color(tint)
                    .line_width(2.0)
                    .line_cap(LineCap::Round)
                    .line_join(LineJoin::Round);
                props.name.get().draw(painter)
            })
            .size_full(),
        )
}

/// A glyph turning in place: the web Studio's `animate-spin`, one
/// clockwise turn a second, with its size and colour unchanged.
pub fn spinning(name: IconName, size: f32, tint: AdaptiveColor) -> impl IntoElement {
    view()
        .size(move || px(size))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .animate_spin()
        .child(icon().name(name).size(size).tint(move || Tint::from(tint)))
}

fn line(painter: Painter, points: &[f32]) -> Painter {
    let mut painter = painter.begin_path().move_to(points[0], points[1]);
    for xy in points[2..].as_chunks::<2>().0 {
        painter = painter.line_to(xy[0], xy[1]);
    }
    painter.stroke()
}

fn lines(painter: Painter, segments: &[[f32; 4]]) -> Painter {
    segments
        .iter()
        .fold(painter, |painter, segment| line(painter, segment))
}

fn rect(painter: Painter, left: f32, top: f32, width: f32, height: f32, radius: f32) -> Painter {
    let bounds = Bounds::new(point(px(left), px(top)), size(px(width), px(height)));
    painter.begin_path().round_rect(bounds, px(radius)).stroke()
}

fn circle(painter: Painter, cx: f32, cy: f32, radius: f32, fill: bool) -> Painter {
    let painter = painter.begin_path().arc(cx, cy, radius, 0.0, TAU);
    if fill {
        painter.fill()
    } else {
        painter.stroke()
    }
}

/// The tray under an arrow: a bracket along the bottom and up both sides.
fn tray(painter: Painter) -> Painter {
    line(
        painter,
        &[
            3.0, 17.0, 3.0, 19.0, 5.0, 21.0, 19.0, 21.0, 21.0, 19.0, 21.0, 17.0,
        ],
    )
}

/// A cubic curve on from where the path is: its two handles and its end.
fn curve(painter: Painter, first: [f32; 2], second: [f32; 2], to: [f32; 2]) -> Painter {
    let at = |[x, y]: [f32; 2]| point(px(x), px(y));
    painter.bezier_curve_to(at(first), at(second), at(to))
}

/// A closed polygon, stroked.
fn polygon(painter: Painter, points: &[f32]) -> Painter {
    let mut painter = painter.begin_path().move_to(points[0], points[1]);
    for xy in points[2..].as_chunks::<2>().0 {
        painter = painter.line_to(xy[0], xy[1]);
    }
    painter.close_path().stroke()
}

/// A picture: a frame with a sun and a mountain in it.
fn draw_picture(painter: Painter) -> Painter {
    let frame = rect(painter, 3.0, 3.0, 18.0, 18.0, 2.0);
    let sun = circle(frame, 9.0, 9.0, 2.0, false);
    lines(
        sun,
        &[
            [21.0, 15.0, 18.0, 12.0],
            [18.0, 12.0, 15.0, 12.0],
            [15.0, 12.0, 12.0, 15.0],
            [12.0, 15.0, 6.0, 21.0],
        ],
    )
}

/// A pushpin: the knob whole, the body widening to its wings above the
/// point, and the point below.
fn draw_pushpin(painter: Painter) -> Painter {
    let knob = rect(painter, 8.0, 2.0, 8.0, 4.5, 2.0);
    let body = polygon(
        knob,
        &[
            9.0, 6.5, 9.0, 10.76, 7.89, 12.55, 6.11, 13.45, 5.0, 15.24, 5.0, 16.0, 6.0, 17.0, 18.0,
            17.0, 19.0, 16.0, 19.0, 15.24, 17.89, 13.45, 16.11, 12.55, 15.0, 10.76, 15.0, 6.5,
        ],
    );
    line(body, &[12.0, 17.0, 12.0, 22.0])
}

/// The history: a clock's face open where an arrow turns back into it,
/// and its hands.
fn draw_history(painter: Painter) -> Painter {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    // The face from its left around its bottom and right to its top, then
    // bending in to the arrow's end.
    let face = painter
        .begin_path()
        .arc_counterclockwise(12.0, 12.0, 9.0, PI, PI + FRAC_PI_2)
        .arc_counterclockwise(12.0, 12.0, 9.0, TAU - FRAC_PI_2, TAU - 0.86 * PI)
        .line_to(3.0, 8.0)
        .stroke();
    // The arrow's head, and the hands.
    lines(
        face,
        &[
            [3.0, 3.0, 3.0, 8.0],
            [3.0, 8.0, 8.0, 8.0],
            [12.0, 7.0, 12.0, 12.0],
            [12.0, 12.0, 16.0, 14.0],
        ],
    )
}

/// A chip: its package, its die, and a pin at each of its eight places.
fn draw_cpu(painter: Painter) -> Painter {
    lines(
        rect(
            rect(painter, 4.0, 4.0, 16.0, 16.0, 2.0),
            9.0,
            9.0,
            6.0,
            6.0,
            1.0,
        ),
        &[
            [15.0, 2.0, 15.0, 4.0],
            [15.0, 20.0, 15.0, 22.0],
            [2.0, 15.0, 4.0, 15.0],
            [2.0, 9.0, 4.0, 9.0],
            [20.0, 15.0, 22.0, 15.0],
            [20.0, 9.0, 22.0, 9.0],
            [9.0, 2.0, 9.0, 4.0],
            [9.0, 20.0, 9.0, 22.0],
        ],
    )
}

/// The sun: a disc and eight rays.
fn draw_sun(painter: Painter) -> Painter {
    lines(
        circle(painter, 12.0, 12.0, 4.0, false),
        &[
            [12.0, 2.0, 12.0, 4.0],
            [12.0, 20.0, 12.0, 22.0],
            [4.93, 4.93, 6.34, 6.34],
            [17.66, 17.66, 19.07, 19.07],
            [2.0, 12.0, 4.0, 12.0],
            [20.0, 12.0, 22.0, 12.0],
            [6.34, 17.66, 4.93, 19.07],
            [19.07, 4.93, 17.66, 6.34],
        ],
    )
}

impl IconName {
    /// Draws the glyph in a 24 × 24 box.
    fn draw(self, painter: Painter) -> Painter {
        match self {
            IconName::Chat => line(
                rect(painter, 3.0, 3.0, 18.0, 14.0, 2.0),
                &[7.0, 17.0, 3.0, 21.0],
            ),
            IconName::Cpu => draw_cpu(painter),
            IconName::Zap => polygon(
                painter,
                &[
                    13.0, 2.0, 3.0, 14.0, 12.0, 14.0, 11.0, 22.0, 21.0, 10.0, 12.0, 10.0,
                ],
            ),
            IconName::Sun => draw_sun(painter),
            IconName::Moon => painter
                .begin_path()
                .arc(12.0, 12.0, 9.0, 0.9, 4.46)
                .arc_counterclockwise(16.0, 10.0, 8.0, 3.96, 1.4)
                .close_path()
                .stroke(),
            IconName::ArrowUp => line(
                line(painter, &[5.0, 12.0, 12.0, 5.0, 19.0, 12.0]),
                &[12.0, 5.0, 12.0, 19.0],
            ),
            IconName::Square => {
                let bounds = Bounds::new(point(px(5.0), px(5.0)), size(px(14.0), px(14.0)));
                painter.begin_path().round_rect(bounds, px(2.0)).fill()
            }
            IconName::Terminal => line(
                line(painter, &[5.0, 7.0, 10.0, 12.0, 5.0, 17.0]),
                &[12.0, 17.0, 19.0, 17.0],
            ),
            IconName::Plus => line(
                line(painter, &[5.0, 12.0, 19.0, 12.0]),
                &[12.0, 5.0, 12.0, 19.0],
            ),
            IconName::AudioLines
            | IconName::Radio
            | IconName::Flame
            | IconName::Mic
            | IconName::Music
            | IconName::Film
            | IconName::Shapes
            | IconName::Sparkles => self.draw_media(painter),
            IconName::Scale | IconName::Gauge | IconName::ImagePlus => self.draw_decide(painter),
            IconName::Trash
            | IconName::Pencil
            | IconName::Sliders
            | IconName::Copy
            | IconName::Check
            | IconName::CheckCircle
            | IconName::AlertCircle
            | IconName::Fork
            | IconName::Play
            | IconName::Pause
            | IconName::Download
            | IconName::Upload
            | IconName::Refresh
            | IconName::RotateCcw
            | IconName::Power
            | IconName::LoaderCircle
            | IconName::Wand => self.draw_tools(painter),
            IconName::Expand | IconName::Scissors => self.draw_frames(painter),
            IconName::Disc
            | IconName::Library
            | IconName::Bookmark
            | IconName::Search
            | IconName::ZoomOut
            | IconName::ZoomIn
            | IconName::Layers
            | IconName::Dice
            | IconName::ChevronDown
            | IconName::ChevronUp
            | IconName::ChevronRight
            | IconName::XClose
            | IconName::WarmSpark
            | IconName::PanelLeft => self.draw_studio(painter),
            IconName::Image => draw_picture(painter),
            IconName::Pin => draw_pushpin(painter),
            IconName::History => draw_history(painter),
            IconName::Phone | IconName::PhoneOff => self.draw_phone(painter),
            IconName::Activity | IconName::Database => self.draw_status(painter),
            IconName::ArrowRight
            | IconName::BookOpen
            | IconName::HelpCircle
            | IconName::MessageSquare
            | IconName::Rocket
            | IconName::CloudUpload
            | IconName::ExternalLink
            | IconName::TriangleAlert
            | IconName::ArrowRightLeft => self.draw_train(painter),
            IconName::Volume | IconName::VolumeX => self.draw_sound(painter),
        }
    }
}

impl IconName {
    /// What the Runtime page's side cards are named by: a pulse for the
    /// jobs, a stack of discs for the states kept.
    fn draw_status(self, painter: Painter) -> Painter {
        match self {
            IconName::Activity => line(
                painter,
                &[
                    2.0, 12.0, 4.5, 12.0, 6.4, 10.5, 8.8, 2.2, 9.2, 2.2, 14.8, 21.8, 15.2, 21.8,
                    17.6, 13.5, 19.5, 12.0, 22.0, 12.0,
                ],
            ),
            IconName::Database => {
                // A cylinder: the top disc whole, the sides, and the front
                // of the two lower rims (their lower halves, where a
                // cylinder's rims show).
                let disc = size(px(9.0), px(3.0));
                let front = |painter: Painter, y: f32| {
                    painter
                        .begin_path()
                        .ellipse(
                            point(px(12.0), px(y)),
                            disc,
                            Radians(0.0),
                            Radians(0.0),
                            Radians(PI),
                            false,
                        )
                        .stroke()
                };
                let top = painter
                    .begin_path()
                    .ellipse(
                        point(px(12.0), px(5.0)),
                        disc,
                        Radians(0.0),
                        Radians(0.0),
                        Radians(TAU),
                        false,
                    )
                    .stroke();
                let sides = lines(top, &[[3.0, 5.0, 3.0, 19.0], [21.0, 5.0, 21.0, 19.0]]);
                front(front(sides, 19.0), 12.0)
            }
            _ => painter,
        }
    }

    /// The glyphs of what opens and what cuts: two arrows out, scissors.
    fn draw_frames(self, painter: Painter) -> Painter {
        match self {
            IconName::Scissors => {
                let painter = circle(painter, 6.0, 6.0, 3.0, false);
                let painter = lines(
                    painter,
                    &[[8.12, 8.12, 12.0, 12.0], [20.0, 4.0, 8.12, 15.88]],
                );
                let painter = circle(painter, 6.0, 18.0, 3.0, false);
                lines(painter, &[[14.8, 14.8, 20.0, 20.0]])
            }
            IconName::Expand => lines(
                painter,
                &[
                    [15.0, 3.0, 21.0, 3.0],
                    [21.0, 3.0, 21.0, 9.0],
                    [9.0, 21.0, 3.0, 21.0],
                    [3.0, 21.0, 3.0, 15.0],
                    [21.0, 3.0, 14.0, 10.0],
                    [3.0, 21.0, 10.0, 14.0],
                ],
            ),
            _ => painter,
        }
    }

    /// The glyphs of the studio's own pages: a disc, a library, a bookmark,
    /// a magnifier (plain, with a minus, with a plus), a stack of sheets, a
    /// die.
    fn draw_studio(self, painter: Painter) -> Painter {
        match self {
            IconName::Disc => circle(
                circle(painter, 12.0, 12.0, 10.0, false),
                12.0,
                12.0,
                2.0,
                true,
            ),
            IconName::Library => lines(
                painter,
                &[
                    [16.0, 6.0, 20.0, 20.0],
                    [12.0, 6.0, 12.0, 20.0],
                    [8.0, 8.0, 8.0, 20.0],
                    [4.0, 4.0, 4.0, 20.0],
                ],
            ),
            IconName::WarmSpark => {
                let painter = lines(
                    painter,
                    &[
                        [12.0, 2.2, 12.0, 8.3],
                        [12.0, 15.7, 12.0, 21.8],
                        [2.2, 12.0, 8.3, 12.0],
                        [15.7, 12.0, 21.8, 12.0],
                        [5.07, 5.07, 9.38, 9.38],
                        [14.62, 14.62, 18.93, 18.93],
                        [18.93, 5.07, 14.62, 9.38],
                        [9.38, 14.62, 5.07, 18.93],
                    ],
                );
                circle(painter, 12.0, 12.0, 2.1, true)
            }
            IconName::PanelLeft => {
                let painter = rect(painter, 3.0, 3.0, 18.0, 18.0, 2.0);
                line(painter, &[9.0, 3.0, 9.0, 21.0])
            }
            IconName::ChevronDown => {
                lines(painter, &[[6.0, 9.0, 12.0, 15.0], [12.0, 15.0, 18.0, 9.0]])
            }
            IconName::ChevronUp => {
                lines(painter, &[[6.0, 15.0, 12.0, 9.0], [12.0, 9.0, 18.0, 15.0]])
            }
            IconName::ChevronRight => {
                lines(painter, &[[9.0, 6.0, 15.0, 12.0], [15.0, 12.0, 9.0, 18.0]])
            }
            IconName::XClose => lines(painter, &[[6.0, 6.0, 18.0, 18.0], [18.0, 6.0, 6.0, 18.0]]),
            IconName::Bookmark => lines(
                polygon(
                    painter,
                    &[5.0, 3.0, 19.0, 3.0, 19.0, 21.0, 12.0, 17.0, 5.0, 21.0],
                ),
                &[[12.0, 7.0, 12.0, 13.0], [9.0, 10.0, 15.0, 10.0]],
            ),
            IconName::Search => line(
                circle(painter, 11.0, 11.0, 8.0, false),
                &[21.0, 21.0, 16.65, 16.65],
            ),
            IconName::ZoomOut => lines(
                line(
                    circle(painter, 11.0, 11.0, 8.0, false),
                    &[21.0, 21.0, 16.65, 16.65],
                ),
                &[[8.0, 11.0, 14.0, 11.0]],
            ),
            IconName::ZoomIn => lines(
                line(
                    circle(painter, 11.0, 11.0, 8.0, false),
                    &[21.0, 21.0, 16.65, 16.65],
                ),
                &[[8.0, 11.0, 14.0, 11.0], [11.0, 8.0, 11.0, 14.0]],
            ),
            IconName::Layers => {
                // The top sheet whole, then the front edges of the two under
                // it: two chevrons.
                let top = polygon(painter, &[12.0, 2.5, 21.5, 7.0, 12.0, 11.5, 2.5, 7.0]);
                let under = line(top, &[2.5, 12.65, 12.0, 16.8, 21.5, 12.65]);
                line(under, &[2.5, 17.65, 12.0, 21.8, 21.5, 17.65])
            }
            IconName::Dice => {
                let painter = rect(painter, 3.0, 3.0, 18.0, 18.0, 2.0);
                let painter = circle(painter, 8.0, 8.0, 1.0, true);
                let painter = circle(painter, 16.0, 8.0, 1.0, true);
                let painter = circle(painter, 12.0, 12.0, 1.0, true);
                let painter = circle(painter, 8.0, 16.0, 1.0, true);
                circle(painter, 16.0, 16.0, 1.0, true)
            }
            _ => painter,
        }
    }

    /// The glyphs of sound and pictures.
    fn draw_media(self, painter: Painter) -> Painter {
        match self {
            IconName::AudioLines => lines(
                painter,
                &[
                    [2.0, 10.0, 2.0, 13.0],
                    [6.0, 6.0, 6.0, 17.0],
                    [10.0, 3.0, 10.0, 21.0],
                    [14.0, 8.0, 14.0, 15.0],
                    [18.0, 5.0, 18.0, 18.0],
                    [22.0, 10.0, 22.0, 13.0],
                ],
            ),
            IconName::Radio => {
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 10.0, 3.0 * PI / 4.0, 5.0 * PI / 4.0)
                    .stroke();
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 10.0, 7.0 * PI / 4.0, PI / 4.0)
                    .stroke();
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 5.7, 3.0 * PI / 4.0, 5.0 * PI / 4.0)
                    .stroke();
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 5.7, 7.0 * PI / 4.0, PI / 4.0)
                    .stroke();
                circle(painter, 12.0, 12.0, 2.0, true)
            }
            IconName::Flame => Self::draw_flame(painter),
            IconName::Mic => {
                let painter = line(painter, &[12.0, 19.0, 12.0, 22.0]);
                let painter = painter
                    .begin_path()
                    .move_to(19.0, 10.0)
                    .line_to(19.0, 12.0)
                    .arc(12.0, 12.0, 7.0, 0.0, PI)
                    .line_to(5.0, 10.0)
                    .stroke();
                rect(painter, 9.0, 2.0, 6.0, 13.0, 3.0)
            }
            IconName::Music => {
                let painter = line(painter, &[9.0, 18.0, 9.0, 5.0, 21.0, 3.0, 21.0, 16.0]);
                circle(
                    circle(painter, 6.0, 18.0, 3.0, false),
                    18.0,
                    16.0,
                    3.0,
                    false,
                )
            }
            IconName::Film => lines(
                rect(painter, 3.0, 3.0, 18.0, 18.0, 2.0),
                &[
                    [7.0, 3.0, 7.0, 21.0],
                    [3.0, 7.5, 7.0, 7.5],
                    [3.0, 12.0, 21.0, 12.0],
                    [3.0, 16.5, 7.0, 16.5],
                    [17.0, 3.0, 17.0, 21.0],
                    [17.0, 7.5, 21.0, 7.5],
                    [17.0, 16.5, 21.0, 16.5],
                ],
            ),
            IconName::Shapes => {
                let painter = polygon(painter, &[8.3, 10.0, 12.0, 3.0, 15.7, 10.0]);
                circle(
                    rect(painter, 3.0, 14.0, 7.0, 7.0, 1.0),
                    17.5,
                    17.5,
                    3.5,
                    false,
                )
            }
            IconName::Sparkles => {
                let painter = polygon(
                    painter,
                    &[
                        12.0, 3.0, 13.6, 10.4, 21.0, 12.0, 13.6, 13.6, 12.0, 21.0, 10.4, 13.6, 3.0,
                        12.0, 10.4, 10.4,
                    ],
                );
                lines(
                    painter,
                    &[
                        [20.0, 3.0, 20.0, 7.0],
                        [18.0, 5.0, 22.0, 5.0],
                        [4.0, 16.0, 4.0, 20.0],
                        [2.0, 18.0, 6.0, 18.0],
                    ],
                )
            }
            _ => painter,
        }
    }
}

impl IconName {
    /// The speaker, sounding and muted.
    fn draw_sound(self, painter: Painter) -> Painter {
        match self {
            IconName::Volume => {
                let speaker = polygon(
                    painter,
                    &[
                        4.0, 9.0, 8.0, 9.0, 13.0, 4.0, 13.0, 20.0, 8.0, 15.0, 4.0, 15.0,
                    ],
                );
                let near = speaker
                    .begin_path()
                    .arc(16.0, 12.0, 5.0, -PI / 2.0, PI / 2.0)
                    .stroke();
                near.begin_path()
                    .arc(19.5, 12.0, 9.0, -PI / 2.0, PI / 2.0)
                    .stroke()
            }
            IconName::VolumeX => lines(
                polygon(
                    painter,
                    &[
                        4.0, 9.0, 8.0, 9.0, 13.0, 4.0, 13.0, 20.0, 8.0, 15.0, 4.0, 15.0,
                    ],
                ),
                &[[17.0, 9.0, 22.0, 14.0], [22.0, 9.0, 17.0, 14.0]],
            ),
            _ => painter,
        }
    }

    /// The telephone: a handset, and the same put down.
    fn draw_phone(self, painter: Painter) -> Painter {
        match self {
            IconName::Phone => {
                let mut handset = painter.begin_path().move_to(4.0, 3.0);
                for xy in [
                    [9.0, 3.0],
                    [11.0, 8.0],
                    [8.5, 10.5],
                    [13.5, 15.5],
                    [16.0, 13.0],
                    [21.0, 15.0],
                    [21.0, 20.0],
                    [19.0, 21.0],
                    [12.0, 19.0],
                    [5.0, 12.0],
                    [3.0, 5.0],
                ] {
                    handset = handset.line_to(xy[0], xy[1]);
                }
                handset.close_path().fill()
            }
            IconName::PhoneOff => line(
                polygon(
                    painter,
                    &[
                        4.0, 3.0, 9.0, 3.0, 11.0, 8.0, 8.5, 10.5, 13.5, 15.5, 16.0, 13.0, 21.0,
                        15.0, 21.0, 20.0, 19.0, 21.0, 12.0, 19.0, 5.0, 12.0, 3.0, 5.0,
                    ],
                ),
                &[3.0, 3.0, 21.0, 21.0],
            ),
            _ => painter,
        }
    }

    /// The Decide page's glyphs.
    fn draw_decide(self, painter: Painter) -> Painter {
        match self {
            IconName::Gauge => {
                let painter = painter
                    .begin_path()
                    .arc(12.0, 14.0, 8.5, PI, 2.0 * PI)
                    .stroke();
                line(painter, &[12.0, 14.0, 15.5, 9.5])
            }
            IconName::ImagePlus => lines(
                circle(
                    rect(painter, 3.0, 3.0, 13.0, 13.0, 2.0),
                    7.0,
                    7.5,
                    1.6,
                    false,
                ),
                &[[15.0, 17.0, 15.0, 22.0], [12.5, 19.5, 17.5, 19.5]],
            ),
            IconName::Scale => {
                let painter = line(
                    painter,
                    &[
                        12.0, 3.0, 12.0, 21.0, 7.0, 21.0, 17.0, 21.0, 4.0, 7.0, 20.0, 7.0,
                    ],
                );
                let painter = painter.begin_path().arc(7.0, 10.0, 3.0, 0.0, PI).stroke();
                painter.begin_path().arc(17.0, 10.0, 3.0, 0.0, PI).stroke()
            }
            _ => painter,
        }
    }

    /// The Training Studio's flame: an outer tongue and a smaller one.
    fn draw_flame(painter: Painter) -> Painter {
        let painter = painter
            .begin_path()
            .move_to(12.0, 2.0)
            .bezier_curve_to(
                point(px(14.0), px(7.0)),
                point(px(19.0), px(9.0)),
                point(px(19.0), px(14.0)),
            )
            .bezier_curve_to(
                point(px(19.0), px(18.5)),
                point(px(15.5), px(22.0)),
                point(px(12.0), px(22.0)),
            )
            .bezier_curve_to(
                point(px(8.5), px(22.0)),
                point(px(5.0), px(18.5)),
                point(px(5.0), px(14.0)),
            )
            .bezier_curve_to(
                point(px(5.0), px(10.0)),
                point(px(8.0), px(8.0)),
                point(px(9.0), px(5.0)),
            )
            .bezier_curve_to(
                point(px(9.5), px(8.0)),
                point(px(11.0), px(9.5)),
                point(px(12.0), px(9.5)),
            )
            .bezier_curve_to(
                point(px(13.5), px(7.0)),
                point(px(12.5), px(4.5)),
                point(px(12.0), px(2.0)),
            )
            .close_path()
            .stroke();
        painter
            .begin_path()
            .move_to(12.0, 12.0)
            .bezier_curve_to(
                point(px(13.5), px(14.0)),
                point(px(15.0), px(15.0)),
                point(px(15.0), px(17.0)),
            )
            .bezier_curve_to(
                point(px(15.0), px(19.0)),
                point(px(13.5), px(20.0)),
                point(px(12.0), px(20.0)),
            )
            .bezier_curve_to(
                point(px(10.5), px(20.0)),
                point(px(9.0), px(19.0)),
                point(px(9.0), px(17.0)),
            )
            .bezier_curve_to(
                point(px(9.0), px(15.5)),
                point(px(10.5), px(14.0)),
                point(px(12.0), px(12.0)),
            )
            .close_path()
            .stroke()
    }

    /// The counter-clockwise arrow: the ring open at the upper left, where
    /// the arrow's corner is (lucide's `M3 3v5h5`), drawn from the top
    /// round to it.
    fn draw_rotate_ccw(painter: Painter) -> Painter {
        let painter = painter
            .begin_path()
            .arc(12.0, 12.0, 9.0, -2.0, 3.44)
            .stroke();
        line(painter, &[3.0, 3.0, 3.0, 8.0, 8.0, 8.0])
    }

    /// The ring is open at the upper right, as lucide's
    /// `M21 12a9 9 0 1 1-6.219-8.56`.
    fn draw_loader(painter: Painter) -> Painter {
        painter
            .begin_path()
            .arc(12.0, 12.0, 9.0, 0.0, 1.6 * PI)
            .stroke()
    }

    /// The diagonal wand, its join and four sparks: lucide's `Wand2`.
    fn draw_wand(painter: Painter) -> Painter {
        let painter = polygon(
            painter,
            &[21.64, 3.64, 20.36, 2.36, 2.36, 20.36, 3.64, 21.64],
        );
        lines(
            painter,
            &[
                [14.0, 7.0, 17.0, 10.0],
                [5.0, 6.0, 5.0, 10.0],
                [19.0, 14.0, 19.0, 18.0],
                [10.0, 2.0, 10.0, 4.0],
                [7.0, 8.0, 3.0, 8.0],
                [21.0, 16.0, 17.0, 16.0],
                [11.0, 3.0, 9.0, 3.0],
            ],
        )
    }

    /// The glyphs of actions: delete, edit, settings, copy, confirm, fork.
    fn draw_tools(self, painter: Painter) -> Painter {
        match self {
            IconName::Trash => lines(
                rect(painter, 5.0, 6.0, 14.0, 16.0, 2.0),
                &[
                    [3.0, 6.0, 21.0, 6.0],
                    [8.0, 6.0, 8.0, 4.0],
                    [8.0, 4.0, 10.0, 2.0],
                    [10.0, 2.0, 14.0, 2.0],
                    [14.0, 2.0, 16.0, 4.0],
                    [16.0, 4.0, 16.0, 6.0],
                    [10.0, 11.0, 10.0, 17.0],
                    [14.0, 11.0, 14.0, 17.0],
                ],
            ),
            IconName::Pencil => lines(
                polygon(painter, &[4.0, 16.0, 14.0, 6.0, 18.0, 10.0, 8.0, 20.0]),
                &[[15.0, 5.0, 19.0, 9.0], [3.0, 21.0, 6.5, 20.0]],
            ),
            IconName::Sliders => lines(
                painter,
                &[
                    [21.0, 4.0, 14.0, 4.0],
                    [10.0, 4.0, 3.0, 4.0],
                    [21.0, 12.0, 12.0, 12.0],
                    [8.0, 12.0, 3.0, 12.0],
                    [21.0, 20.0, 16.0, 20.0],
                    [12.0, 20.0, 3.0, 20.0],
                    [14.0, 2.0, 14.0, 6.0],
                    [8.0, 10.0, 8.0, 14.0],
                    [16.0, 18.0, 16.0, 22.0],
                ],
            ),
            IconName::Copy => line(
                rect(painter, 8.0, 8.0, 14.0, 14.0, 2.0),
                &[
                    6.0, 16.0, 5.0, 16.0, 3.0, 14.0, 3.0, 5.0, 5.0, 3.0, 14.0, 3.0, 16.0, 5.0,
                    16.0, 6.0,
                ],
            ),
            IconName::Check => line(painter, &[20.0, 6.0, 9.0, 17.0, 4.0, 12.0]),
            IconName::CheckCircle => {
                let painter = circle(painter, 12.0, 12.0, 9.0, false);
                line(painter, &[8.0, 12.0, 11.0, 15.0, 16.0, 9.0])
            }
            IconName::AlertCircle => {
                let painter = circle(painter, 12.0, 12.0, 9.0, false);
                let painter = line(painter, &[12.0, 7.0, 12.0, 13.0]);
                circle(painter, 12.0, 16.5, 0.6, true)
            }
            IconName::Fork => {
                let painter = line(painter, &[6.0, 9.0, 6.0, 12.0, 18.0, 12.0, 18.0, 9.0]);
                let painter = circle(painter, 6.0, 6.0, 3.0, false);
                let painter = circle(painter, 18.0, 6.0, 3.0, false);
                circle(
                    line(painter, &[12.0, 12.0, 12.0, 15.0]),
                    12.0,
                    18.0,
                    3.0,
                    false,
                )
            }
            IconName::Play => polygon(painter, &[6.0, 3.0, 20.0, 12.0, 6.0, 21.0]),
            IconName::Pause => {
                let painter = rect(painter, 6.0, 4.0, 4.0, 16.0, 1.0);
                rect(painter, 14.0, 4.0, 4.0, 16.0, 1.0)
            }
            IconName::Download => tray(line(
                line(painter, &[12.0, 3.0, 12.0, 15.0]),
                &[7.0, 10.0, 12.0, 15.0, 17.0, 10.0],
            )),
            IconName::Upload => tray(line(
                line(painter, &[12.0, 15.0, 12.0, 3.0]),
                &[7.0, 8.0, 12.0, 3.0, 17.0, 8.0],
            )),
            IconName::Refresh => {
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 8.0, -0.7, 4.3)
                    .stroke();
                line(painter, &[20.0, 3.5, 20.0, 8.0, 15.5, 8.0])
            }
            IconName::RotateCcw => Self::draw_rotate_ccw(painter),
            IconName::Power => {
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 9.0, -0.7, 3.84)
                    .stroke();
                line(painter, &[12.0, 2.0, 12.0, 12.0])
            }
            IconName::LoaderCircle => Self::draw_loader(painter),
            IconName::Wand => Self::draw_wand(painter),
            IconName::AudioLines
            | IconName::Mic
            | IconName::Music
            | IconName::Film
            | IconName::Shapes
            | IconName::Sparkles => self.draw_media(painter),
            _ => painter,
        }
    }
}

impl IconName {
    /// The glyphs of the Training Studio: lucide's, each drawn where its
    /// own path goes (an arc's center is its path's, found from the points
    /// it joins).
    fn draw_train(self, painter: Painter) -> Painter {
        const HALF: f32 = PI / 2.0;
        const THREE_HALVES: f32 = 3.0 * PI / 2.0;
        match self {
            IconName::ArrowRight => line(
                line(painter, &[5.0, 12.0, 19.0, 12.0]),
                &[12.0, 5.0, 19.0, 12.0, 12.0, 19.0],
            ),
            IconName::BookOpen => draw_book_open(painter),
            // The question: a hook that arcs over from the left, then bends
            // down and back to the middle; the dot below it.
            IconName::HelpCircle => {
                let hook = curve(
                    circle(painter, 12.0, 12.0, 10.0, false)
                        .begin_path()
                        .move_to(9.09, 9.0)
                        .arc(11.92, 10.0, 3.0, 3.481, TAU),
                    [14.92, 12.0],
                    [11.92, 13.0],
                    [11.92, 13.0],
                )
                .stroke();
                line(hook, &[12.0, 17.0, 12.01, 17.0])
            }
            IconName::MessageSquare => painter
                .begin_path()
                .move_to(21.0, 15.0)
                .arc(19.0, 15.0, 2.0, 0.0, HALF)
                .line_to(7.0, 17.0)
                .line_to(3.0, 21.0)
                .line_to(3.0, 5.0)
                .arc(5.0, 5.0, 2.0, PI, THREE_HALVES)
                .line_to(19.0, 3.0)
                .arc(19.0, 5.0, 2.0, THREE_HALVES, TAU)
                .close_path()
                .stroke(),
            IconName::Rocket => draw_rocket(painter),
            // A cloud whose top is one long arc and whose right foot a
            // short one; the arrow rises out of it.
            IconName::CloudUpload => {
                let cloud = painter
                    .begin_path()
                    .move_to(4.0, 14.899)
                    .arc(9.0, 10.0, 7.0, 2.3662, 5.9929)
                    .line_to(17.5, 8.0)
                    .arc(17.5, 12.5, 4.5, 4.7124, 7.266)
                    .stroke();
                line(
                    line(cloud, &[12.0, 13.0, 12.0, 21.0]),
                    &[8.0, 17.0, 12.0, 13.0, 16.0, 17.0],
                )
            }
            IconName::ExternalLink => {
                let frame = painter
                    .begin_path()
                    .move_to(18.0, 13.0)
                    .line_to(18.0, 19.0)
                    .arc(16.0, 19.0, 2.0, 0.0, HALF)
                    .line_to(5.0, 21.0)
                    .arc(5.0, 19.0, 2.0, HALF, PI)
                    .line_to(3.0, 8.0)
                    .arc(5.0, 8.0, 2.0, PI, THREE_HALVES)
                    .line_to(11.0, 6.0)
                    .stroke();
                lines(
                    frame,
                    &[
                        [15.0, 3.0, 21.0, 3.0],
                        [21.0, 3.0, 21.0, 9.0],
                        [10.0, 14.0, 21.0, 3.0],
                    ],
                )
            }
            // The triangle's three corners are round; the mark and the dot
            // stand in it.
            IconName::TriangleAlert => {
                let triangle = painter
                    .begin_path()
                    .move_to(21.73, 18.0)
                    .line_to(13.73, 4.0)
                    .arc_counterclockwise(11.99, 4.99, 2.0, 5.768, 3.6568)
                    .line_to(2.25, 18.0)
                    .arc_counterclockwise(3.98, 19.0, 2.0, 3.6658, 1.5612)
                    .line_to(20.0, 21.0)
                    .arc_counterclockwise(20.0, 19.0, 2.0, HALF, 5.7596)
                    .stroke();
                line(
                    line(triangle, &[12.0, 9.0, 12.0, 13.0]),
                    &[12.0, 17.0, 12.01, 17.0],
                )
            }
            // An arrow to the right along the top, one to the left along the
            // bottom.
            IconName::ArrowRightLeft => lines(
                painter,
                &[
                    [16.0, 3.0, 20.0, 7.0],
                    [20.0, 7.0, 16.0, 11.0],
                    [20.0, 7.0, 4.0, 7.0],
                    [8.0, 21.0, 4.0, 17.0],
                    [4.0, 17.0, 8.0, 13.0],
                    [4.0, 17.0, 20.0, 17.0],
                ],
            ),
            _ => painter,
        }
    }
}

/// The open book: two pages round at their upper corners, each rolled
/// toward the spine, and a notch at the bottom's middle; the spine runs
/// from their meeting down into the notch.
fn draw_book_open(painter: Painter) -> Painter {
    const HALF: f32 = PI / 2.0;
    const THREE_HALVES: f32 = 3.0 * PI / 2.0;
    let pages = painter
        .begin_path()
        .move_to(3.0, 18.0)
        .arc(3.0, 17.0, 1.0, HALF, PI)
        .line_to(2.0, 4.0)
        .arc(3.0, 4.0, 1.0, PI, THREE_HALVES)
        .line_to(8.0, 3.0)
        .arc(8.0, 7.0, 4.0, THREE_HALVES, TAU)
        .arc(16.0, 7.0, 4.0, PI, THREE_HALVES)
        .line_to(21.0, 3.0)
        .arc(21.0, 4.0, 1.0, THREE_HALVES, TAU)
        .line_to(22.0, 17.0)
        .arc(21.0, 17.0, 1.0, 0.0, HALF)
        .line_to(15.0, 18.0)
        .arc(12.0, 18.0, 3.0, 0.0, HALF)
        .arc(12.0, 18.0, 3.0, HALF, PI)
        .close_path()
        .stroke();
    line(pages, &[12.0, 7.0, 12.0, 21.0])
}

/// The rocket: its body's two long sides and its nose are arcs of so wide
/// a radius that they read as curves; the fin at its tail is a loop, and a
/// window sits on each side.
fn draw_rocket(painter: Painter) -> Painter {
    let fin = painter.begin_path().move_to(4.5, 16.5);
    let fin = curve(fin, [3.0, 17.76], [2.5, 21.5], [2.5, 21.5]);
    let fin = curve(fin, [2.5, 21.5], [6.24, 21.0], [7.5, 19.5]);
    let fin = curve(fin, [8.21, 18.66], [8.2, 17.37], [7.41, 16.59]);
    let body = fin
        .arc_counterclockwise(5.905, 18.167, 2.18, 5.474, 4.011)
        .close_path()
        .stroke()
        .begin_path()
        .move_to(12.0, 15.0)
        .line_to(9.0, 12.0)
        .arc(29.52, 19.91, 22.0, 3.5095, 3.7115)
        .arc(21.918, 14.879, 12.88, 3.7007, 4.7188);
    let body = curve(body, [22.0, 4.72], [21.22, 9.5], [16.0, 13.0]);
    let left = body
        .arc(4.054, -5.892, 22.35, 1.0074, 1.2074)
        .close_path()
        .stroke()
        .begin_path()
        .move_to(9.0, 12.0)
        .line_to(4.0, 12.0);
    let left = curve(left, [4.0, 12.0], [4.55, 8.97], [6.0, 8.0]);
    let right = curve(left, [7.62, 6.92], [11.0, 8.0], [11.0, 8.0])
        .stroke()
        .begin_path()
        .move_to(12.0, 15.0)
        .line_to(12.0, 20.0);
    let right = curve(right, [12.0, 20.0], [15.03, 19.45], [16.0, 18.0]);
    curve(right, [17.08, 16.38], [16.0, 13.0], [16.0, 13.0]).stroke()
}
