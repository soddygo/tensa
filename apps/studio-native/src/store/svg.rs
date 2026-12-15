//! SVG: an image traced to vector markup as the model writes it, the markup
//! shown and saved, or copied.

use nsh_core::{
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
    prelude::*,
};

use crate::{
    api::{
        self,
        media::{SvgResult, SvgTraceEvent, SvgTraceRequest, svg_trace_event, svg_trace_request},
    },
    store::media as runner,
};

/// The image to trace, as this device read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceImage {
    /// Its file name.
    pub name: String,
    /// `data:<type>;base64,…`, as the request takes it.
    pub data_url: String,
    /// How wide it is, when known.
    pub width: Option<u32>,
    /// How high it is, when known.
    pub height: Option<u32>,
}

/// What the vision pass took, once it is done.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VisionTimings {
    /// How long the image was prepared, in milliseconds.
    pub preprocess_ms: f64,
    /// How long the vision pass took, in milliseconds.
    pub vision_ms: f64,
    /// How long the prompt was read, in milliseconds.
    pub prefill_ms: f64,
}

/// The SVG page.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgState {
    /// The image to trace.
    pub source: Option<SourceImage>,
    /// How freely the model writes, as typed.
    pub temperature: String,
    /// The most tokens it may write, as typed.
    pub max_tokens: String,
    /// The nucleus sampling cut, as typed.
    pub top_p: String,
    /// A seed, as typed.
    pub seed: String,
    /// Whether to stop at the closing tag.
    pub stop_on_svg_close: bool,
    /// Whether a trace streams in.
    pub streaming: bool,
    /// What the trace is doing.
    pub phase: String,
    /// What the vision pass took.
    pub vision: Option<VisionTimings>,
    /// How many tokens are written.
    pub tokens: u64,
    /// How fast they came.
    pub tokens_per_sec: f64,
    /// The markup written so far.
    pub text: String,
    /// What the finished trace gave.
    pub result: Option<SvgResult>,
    /// Why the last trace failed.
    pub error: Option<String>,
    /// Counts the traces started: an older one that still hears events stops.
    pub generation: u64,
    /// Whether the markup was copied just now.
    pub copied: bool,
    /// How much the drawing is shown enlarged (1: fit).
    pub zoom: f32,
}

impl Default for SvgState {
    fn default() -> Self {
        Self {
            source: None,
            temperature: "0.0".to_owned(),
            max_tokens: "16384".to_owned(),
            top_p: "0.95".to_owned(),
            seed: String::new(),
            stop_on_svg_close: true,
            streaming: false,
            phase: "Ready".to_owned(),
            vision: None,
            tokens: 0,
            tokens_per_sec: 0.0,
            text: String::new(),
            result: None,
            error: None,
            generation: 0,
            copied: false,
            zoom: 1.0,
        }
    }
}

/// The SVG page's state.
#[must_use]
pub fn svg() -> Signal<SvgState> {
    global()
}

/// Changes the state with `change`.
pub fn update(change: impl FnOnce(&mut SvgState) + 'static) {
    svg().update(|state| change(state));
}

/// Picks the image to trace.
pub fn pick_image() {
    runner::root_spawn(async move {
        let filter = FileFilter::new("Images", ["png", "jpg", "jpeg", "webp", "gif", "bmp"]);
        let picked = pick_paths(OpenDialog::files().filter(filter)).await;
        let Some(path) = picked
            .unwrap_or_else(|error| {
                log::warn!("svg image: {error}");
                None
            })
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        take_image(path).await;
    });
}

/// Takes the image at `path` as the one to trace: picked in the file dialog,
/// or dropped on the page.
pub fn drop_image(path: std::path::PathBuf) {
    runner::root_spawn(async move { take_image(path).await });
}

async fn take_image(path: std::path::PathBuf) {
    let bytes = tokio::fs::read(&path).await.unwrap_or_default();
    let name = path.file_name().map_or_else(
        || "image".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let data_url = format!(
        "data:{};base64,{}",
        image_mime(&name),
        api::speech::base64(&bytes)
    );
    let (width, height) = image_size(&bytes);
    update(move |state| {
        state.source = Some(SourceImage {
            name,
            data_url,
            width,
            height,
        });
        state.result = None;
        state.text.clear();
        state.vision = None;
        state.tokens = 0;
        state.tokens_per_sec = 0.0;
        state.error = None;
        "Ready".clone_into(&mut state.phase);
    });
}

fn image_mime(name: &str) -> &'static str {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("png") {
        "image/png"
    } else if extension.eq_ignore_ascii_case("webp") {
        "image/webp"
    } else if extension.eq_ignore_ascii_case("gif") {
        "image/gif"
    } else if extension.eq_ignore_ascii_case("bmp") {
        "image/bmp"
    } else {
        "image/jpeg"
    }
}

/// An image's width and height, read from its header (PNG, JPEG, GIF, or a
/// WebP with a known chunk); `None` when the bytes are not one of those.
fn image_size(bytes: &[u8]) -> (Option<u32>, Option<u32>) {
    // PNG: the IHDR chunk holds both, big-endian, after the signature and its length and type.
    if let Some(png) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")
        && let Some(header) = png.get(8..16)
    {
        return (
            header
                .get(..4)
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map(u32::from_be_bytes),
            header
                .get(4..)
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map(u32::from_be_bytes),
        );
    }
    // GIF: "GIF87a"/"GIF89a", then width and height, little-endian, each two bytes.
    if (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"))
        && let Some(header) = bytes.get(6..10)
    {
        let width = u16::from_le_bytes([header[0], header[1]]);
        let height = u16::from_le_bytes([header[2], header[3]]);
        return (Some(u32::from(width)), Some(u32::from(height)));
    }
    // JPEG: the SOFn marker carries the height and width, big-endian, after its length.
    if let Some(size) = jpeg_size(bytes) {
        return size;
    }
    (None, None)
}

fn jpeg_size(bytes: &[u8]) -> Option<(Option<u32>, Option<u32>)> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    while at + 9 < bytes.len() {
        if bytes[at] != 0xFF {
            at += 1;
            continue;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        let frame = matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if frame {
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some((Some(u32::from(width)), Some(u32::from(height))));
        }
        at += 2 + length;
    }
    None
}

/// Starts tracing the image to SVG; `false` when no image is picked or a
/// trace streams in already.
#[must_use]
pub fn vectorize() -> bool {
    let prepared = svg().with(|state| {
        if state.streaming {
            return None;
        }
        let source = state.source.clone()?;
        let generation = state.generation + 1;
        let request = SvgTraceRequest {
            image_base64: source.data_url,
            filename: Some(source.name),
            temperature: state.temperature.trim().parse::<f32>().ok(),
            max_tokens: state.max_tokens.trim().parse::<usize>().ok(),
            top_p: state.top_p.trim().parse::<f32>().ok(),
            stop_on_svg_close: Some(state.stop_on_svg_close),
            seed: state.seed.trim().parse::<u64>().ok(),
        };
        Some((generation, request))
    });
    let Some((generation, request)) = prepared else {
        return false;
    };
    let stream_request = match svg_trace_request(&request) {
        Ok(stream_request) => stream_request,
        Err(error) => {
            update(move |state| state.error = Some(error.to_string()));
            return false;
        }
    };
    update(move |state| {
        state.streaming = true;
        "Starting…".clone_into(&mut state.phase);
        state.vision = None;
        state.tokens = 0;
        state.tokens_per_sec = 0.0;
        state.text.clear();
        state.result = None;
        state.error = None;
        state.copied = false;
        state.generation = generation;
    });
    runner::root_spawn(async move {
        let mut events = api::event_source().open(stream_request);
        while let Some(item) = events.recv().await {
            if svg().with(|state| state.generation != generation) {
                return;
            }
            match item {
                Ok(event) => {
                    let event = svg_trace_event(&event);
                    if apply(generation, event) {
                        return;
                    }
                }
                Err(error) => {
                    update(move |state| {
                        state.streaming = false;
                        state.error = Some(error.to_string());
                        "Failed".clone_into(&mut state.phase);
                    });
                    return;
                }
            }
        }
        // The stream ended: if it did not say how, the trace failed.
        update(move |state| {
            if state.generation == generation && state.streaming {
                state.streaming = false;
                "Ended without an answer".clone_into(&mut state.phase);
                state.error.get_or_insert_with(|| {
                    "the trace ended before the SVG was complete".to_owned()
                });
            }
        });
    });
    true
}

/// Applies one trace event to the page; `true` when the trace is over.
fn apply(generation: u64, event: SvgTraceEvent) -> bool {
    if svg().with(|state| state.generation != generation) {
        return true;
    }
    match event {
        SvgTraceEvent::Status { message } => {
            update(move |state| {
                state.phase = message;
                state.streaming = true;
            });
            false
        }
        SvgTraceEvent::Vision {
            preprocess_ms,
            vision_ms,
            prefill_ms,
        } => {
            update(move |state| {
                state.vision = Some(VisionTimings {
                    preprocess_ms,
                    vision_ms,
                    prefill_ms,
                });
                "Tracing the image…".clone_into(&mut state.phase);
            });
            false
        }
        SvgTraceEvent::Token {
            text,
            tokens_generated,
            tokens_per_sec,
        } => {
            update(move |state| {
                state.text.push_str(&text);
                state.tokens = tokens_generated;
                state.tokens_per_sec = tokens_per_sec;
            });
            false
        }
        SvgTraceEvent::Done(result) => {
            let svg_text = if result.svg.is_empty() {
                result.raw_text.clone()
            } else {
                result.svg.clone()
            };
            update(move |state| {
                state.text = svg_text;
                state.result = Some(result);
                state.streaming = false;
                "Done".clone_into(&mut state.phase);
            });
            true
        }
        SvgTraceEvent::Failed(message) => {
            update(move |state| {
                state.error = Some(message);
                state.streaming = false;
                "Failed".clone_into(&mut state.phase);
            });
            true
        }
        SvgTraceEvent::Other => false,
    }
}

/// Stops the trace streaming in.
pub fn cancel() {
    update(|state| {
        if !state.streaming {
            return;
        }
        state.generation += 1;
        state.streaming = false;
        "Stopped".clone_into(&mut state.phase);
    });
}

/// Saves the traced markup where the user chooses.
pub fn save() {
    let Some(result) = svg().with(|state| state.result.clone()) else {
        return;
    };
    let stem = svg().with(|state| {
        state.source.as_ref().map_or_else(
            || "trace".to_owned(),
            |source| {
                std::path::Path::new(&source.name).file_stem().map_or_else(
                    || "trace".to_owned(),
                    |stem| stem.to_string_lossy().into_owned(),
                )
            },
        )
    });
    let markup = if result.svg.is_empty() {
        result.raw_text
    } else {
        result.svg
    };
    runner::root_spawn(async move {
        let dialog = SaveDialog::new()
            .file_name(format!("{stem}.svg"))
            .filter(FileFilter::new("SVG", ["svg"]))
            .title("Save the SVG");
        let Some(path) = pick_save_path(dialog).await.unwrap_or_else(|error| {
            log::warn!("save svg: {error}");
            None
        }) else {
            return;
        };
        if let Err(error) = tokio::fs::write(path, markup).await {
            update(move |state| state.error = Some(error.to_string()));
        }
    });
}

/// Copies the markup to the clipboard.
pub fn copy() {
    let Some(markup) = svg().with(|state| {
        state.result.as_ref().map(|result| {
            if result.svg.is_empty() {
                result.raw_text.clone()
            } else {
                result.svg.clone()
            }
        })
    }) else {
        return;
    };
    runner::root_spawn(async move {
        let _ = set_clipboard_text(markup).await;
        update(|state| state.copied = true);
    });
}

/// The sample images the web Studio ships, as `(title, file)`: fetched from
/// the server's static folder.
pub const SAMPLES: [(&str, &str); 4] = [
    ("Alpine Sunset", "alpine-sunset.jpg"),
    ("Prism Icon", "prism-icon.jpg"),
    ("Neural Chip", "neural-chip.jpg"),
    ("Bauhaus Poster", "bauhaus-poster.png"),
];

/// Loads a sample image from the server (`/samples/<file>`) as the source.
pub fn load_sample(file: &str) {
    let file = file.to_owned();
    runner::root_spawn(async move {
        let path = format!("/samples/{}", api::encode_path(&file));
        let request = api::client::request("GET", &path);
        match api::client::send(request).await {
            Ok(response) => {
                let mime = image_mime(&file);
                let data_url = format!(
                    "data:{};base64,{}",
                    mime,
                    api::speech::base64(&response.body)
                );
                let (width, height) = image_size(&response.body);
                update(move |state| {
                    state.source = Some(SourceImage {
                        name: file,
                        data_url,
                        width,
                        height,
                    });
                    state.result = None;
                    state.text.clear();
                    state.vision = None;
                    state.tokens = 0;
                    state.tokens_per_sec = 0.0;
                    state.error = None;
                    "Ready".clone_into(&mut state.phase);
                });
            }
            Err(error) => update(move |state| state.error = Some(error.to_string())),
        }
    });
}

/// Enlarges the drawing a step, within 50% to 300%.
pub fn zoom_in() {
    update(|state| state.zoom = (state.zoom + 0.25).min(3.0));
}

/// Shrinks the drawing a step, within 50% to 300%.
pub fn zoom_out() {
    update(|state| state.zoom = (state.zoom - 0.25).max(0.5));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_should_read_the_size_of_a_png() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&640u32.to_be_bytes());
        png.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(image_size(&png), (Some(640), Some(480)));
    }

    #[test]
    fn test_should_read_the_size_of_a_gif() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&320u16.to_le_bytes());
        gif.extend_from_slice(&200u16.to_le_bytes());
        assert_eq!(image_size(&gif), (Some(320), Some(200)));
    }

    #[test]
    fn test_should_read_the_size_of_a_jpeg() {
        let jpeg = [
            0xFF, 0xD8, // SOI
            0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, // APP0, skipped
            0xFF, 0xC0, 0x00, 0x0B, 0x08, // SOF0: length, precision
            0x01, 0xE0, // height 480
            0x02, 0x80, // width 640
            0x03, 0x01, 0x11, 0x00,
        ];
        assert_eq!(image_size(&jpeg), (Some(640), Some(480)));
    }

    #[test]
    fn test_should_not_read_a_size_from_something_else() {
        assert_eq!(image_size(b"not an image"), (None, None));
    }
}
