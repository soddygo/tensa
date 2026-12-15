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
    /// Vertical bars of sound.
    AudioLines,
    /// A microphone.
    Mic,
    /// A note.
    Music,
    /// A film frame.
    Film,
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
    /// Circular arrows: retry.
    Refresh,
    /// A power symbol: a circle open at the top and a stroke through it.
    Power,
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

/// A closed polygon, stroked.
fn polygon(painter: Painter, points: &[f32]) -> Painter {
    let mut painter = painter.begin_path().move_to(points[0], points[1]);
    for xy in points[2..].as_chunks::<2>().0 {
        painter = painter.line_to(xy[0], xy[1]);
    }
    painter.close_path().stroke()
}

impl IconName {
    /// Draws the glyph in a 24 × 24 box.
    fn draw(self, painter: Painter) -> Painter {
        match self {
            IconName::Chat => line(
                rect(painter, 3.0, 3.0, 18.0, 14.0, 2.0),
                &[7.0, 17.0, 3.0, 21.0],
            ),
            IconName::Cpu => lines(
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
            ),
            IconName::Sun => lines(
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
            ),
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
            IconName::Plus => line(
                line(painter, &[5.0, 12.0, 19.0, 12.0]),
                &[12.0, 5.0, 12.0, 19.0],
            ),
            IconName::AudioLines
            | IconName::Mic
            | IconName::Music
            | IconName::Film
            | IconName::Shapes
            | IconName::Sparkles => self.draw_media(painter),
            IconName::Trash
            | IconName::Pencil
            | IconName::Sliders
            | IconName::Copy
            | IconName::Check
            | IconName::Fork
            | IconName::Play
            | IconName::Pause
            | IconName::Download
            | IconName::Upload
            | IconName::Refresh
            | IconName::Power => self.draw_tools(painter),
        }
    }
}
impl IconName {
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
            IconName::Power => {
                let painter = painter
                    .begin_path()
                    .arc(12.0, 12.0, 9.0, -0.7, 3.84)
                    .stroke();
                line(painter, &[12.0, 2.0, 12.0, 12.0])
            }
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
