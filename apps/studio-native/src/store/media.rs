//! The long work the Media pages start: jobs the server runs (music, video)
//! followed through their event streams, and the tasks that
//! must outlive the page branch that started them.

use std::{cell::RefCell, future::Future, pin::Pin, rc::Rc};

use base64::Engine as _;
use nsh_core::{file_dialog::FileFilter, prelude::*};
use tokio::sync::mpsc;

use super::ask_where_to_save;
use crate::api::{self, dto::JobRecord, encode_path, sse::StreamRequest};

type Task = Pin<Box<dyn Future<Output = ()>>>;

/// Where [`root_spawn`] hands a task to the runner [`start`] started.
#[derive(Default)]
struct Tasks(Rc<RefCell<Option<mpsc::UnboundedSender<Task>>>>);

/// Runs `task` owned by the root: a page branch disposed meanwhile (a button
/// swapped for another, a page left) does not take it with it. A task started
/// without the runner is owned by the branch that started it.
pub fn root_spawn(task: impl Future<Output = ()> + 'static) {
    let mut task = Some(Box::pin(task) as Task);
    let handed_over = global::<Tasks>().with(|tasks| {
        let sender = tasks.0.borrow();
        let Some(tx) = sender.as_ref() else {
            return false;
        };
        let Some(pending) = task.take() else {
            return false;
        };
        match tx.send(pending) {
            Ok(()) => true,
            Err(error) => {
                task = Some(error.0);
                false
            }
        }
    });
    if handed_over {
        return;
    }
    if let Some(pending) = task {
        drop(spawn(pending));
    }
}

/// The runner for the tasks [`root_spawn`] hands over; lives as long as the
/// root.
#[must_use]
pub fn start() -> Spawned<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Task>();
    global::<Tasks>().with(|tasks| tasks.0.replace(Some(tx)));
    spawn(async move {
        while let Some(task) = rx.recv().await {
            drop(spawn(task));
        }
    })
}

/// What a page says when a job's stream broke and the job could not be read
/// back either, as the web Studio's does.
pub const STREAM_LOST: &str = "Lost connection to job event stream";

/// Follows `job_id` until it ends (completed, failed or cancelled): the
/// server's events while they come, a plain read when the stream stops early,
/// the stream opened again after a pause. `sink` hears each record reported.
pub fn follow(job_id: &str, sink: impl Fn(JobRecord) + 'static) {
    follow_reporting(job_id, sink, |error| log::debug!("job stream: {error}"));
}

/// [`follow`] that also tells `on_error` when the stream broke and the job
/// could not be read back either ([`STREAM_LOST`]); it goes on trying, and a
/// later success says nothing of it.
pub fn follow_reporting(
    job_id: &str,
    sink: impl Fn(JobRecord) + 'static,
    on_error: impl Fn(String) + 'static,
) {
    let job_id = job_id.to_owned();
    root_spawn(async move { watch(&job_id, sink, &on_error).await });
}

async fn watch(job_id: &str, sink: impl Fn(JobRecord), on_error: &dyn Fn(String)) {
    let mut pause = super::Pause::default();
    loop {
        let request = StreamRequest::get(
            super::url(&format!("/v1/jobs/{}/events", encode_path(job_id))),
            super::stream_headers(),
        );
        let mut events = api::event_source().open(request);
        while let Some(item) = events.recv().await {
            match item {
                Ok(event) if event.event.as_deref() == Some("job") => {
                    match serde_json::from_str::<JobRecord>(&event.data) {
                        Ok(job) => {
                            let terminal = job.state.is_terminal();
                            sink(job);
                            if terminal {
                                return;
                            }
                        }
                        Err(error) => log::debug!("job {job_id} event: {error}"),
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    log::debug!("job {job_id} stream: {error}");
                    break;
                }
            }
        }
        // The stream ended before the job did: read it once, then open the
        // stream again; when the server cannot be reached for it either, the
        // page hears of it (an error status is the server's answer, as on the
        // web, and says nothing).
        match api::client::job(job_id).await {
            Ok(job) => {
                let terminal = job.state.is_terminal();
                sink(job);
                if terminal {
                    return;
                }
            }
            Err(error @ api::client::ApiError::Network(_)) => {
                log::debug!("job {job_id} read-back: {error}");
                on_error(STREAM_LOST.to_owned());
            }
            Err(error) => log::debug!("job {job_id} read-back: {error}"),
        }
        timer(pause.next()).await;
    }
}

/// An image the client can write out: what the save dialog offers it as,
/// and its bytes.
struct ImageFile {
    /// Its kind, as the save dialog names it.
    kind: &'static str,
    /// The extension it is saved with.
    extension: &'static str,
    /// Its bytes.
    bytes: Vec<u8>,
}

/// The image in an attached image's `data:image/…;base64,…` URI; `None` for
/// what is not one of the kinds the chat APIs take, or not whole base64.
fn image_file(uri: &str) -> Option<ImageFile> {
    let part = api::image_part(uri)?;
    let (kind, extension) = match part.media_type.as_str() {
        "image/png" => ("PNG", "png"),
        "image/jpeg" => ("JPEG", "jpg"),
        "image/webp" => ("WebP", "webp"),
        _ => ("GIF", "gif"),
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(part.data)
        .ok()?;
    Some(ImageFile {
        kind,
        extension,
        bytes,
    })
}

/// Whether the image at `uri` is of a kind [`save_image`] writes out.
#[must_use]
pub fn image_savable(uri: &str) -> bool {
    api::image_part(uri).is_some()
}

/// Saves the image at `uri` under `name`, where the user chooses, as a
/// browser's Save image as does. Nothing when the user cancels, or when it
/// is no image the client can write.
pub fn save_image(uri: String, name: String) {
    root_spawn(async move {
        let Some(image) = image_file(&uri) else {
            log::warn!("save image: not an image this client can write");
            return;
        };
        let dialog = file_dialog()
            .file_name(format!("{name}.{}", image.extension))
            .filter(FileFilter::new(image.kind, [image.extension]))
            .title("Save the image");
        let Some(path) = ask_where_to_save("save image", dialog).await else {
            return;
        };
        if let Err(error) = tokio::fs::write(&path, image.bytes).await {
            log::warn!("save image: {error}");
        }
    });
}

/// A file name's worth of a title: letters and digits, everything else a
/// dash, runs of dashes one, none at the ends.
#[must_use]
pub fn sanitize(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars().take(40) {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_matches('-').to_owned()
}

/// Saves the artifact `artifact_id` where the user chooses, under `file_name`,
/// as the kind of file `kind` (`MP4`) with the extension `extension`; what
/// went wrong goes to `on_error`.
pub fn save_artifact(
    artifact_id: &str,
    file_name: &str,
    kind: &'static str,
    extension: &'static str,
    on_error: impl Fn(String) + 'static,
) {
    let artifact_id = artifact_id.to_owned();
    let file_name = file_name.to_owned();
    root_spawn(async move {
        let Some(path) = ask_where_to_save(
            "save",
            file_dialog()
                .file_name(file_name)
                .filter(FileFilter::new(kind, [extension]))
                .title("Save the file"),
        )
        .await
        else {
            return;
        };
        match api::speech::artifact(&artifact_id).await {
            Ok(bytes) => {
                if let Err(error) = tokio::fs::write(path, bytes).await {
                    on_error(error.to_string());
                }
            }
            Err(error) => on_error(error.to_string()),
        }
    });
}

/// Saves what `path` on the server serves where the user chooses, under
/// `file_name`, as the kind of file `kind` with the extension `extension`.
pub fn save_url(
    path: &str,
    file_name: &str,
    kind: &'static str,
    extension: &'static str,
    on_error: impl Fn(String) + 'static,
) {
    let path = path.to_owned();
    let file_name = file_name.to_owned();
    root_spawn(async move {
        let Some(path_out) = ask_where_to_save(
            "save",
            file_dialog()
                .file_name(file_name)
                .filter(FileFilter::new(kind, [extension]))
                .title("Save the file"),
        )
        .await
        else {
            return;
        };
        match api::client::bytes(&path).await {
            Ok(bytes) => {
                if let Err(error) = tokio::fs::write(path_out, bytes).await {
                    on_error(error.to_string());
                }
            }
            Err(error) => on_error(error.to_string()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_should_name_a_file_after_its_title() {
        assert_eq!(sanitize("Hello, world! (v2)"), "Hello-world-v2");
        assert_eq!(sanitize("   "), "");
        assert_eq!(sanitize("--already--dashed--"), "already-dashed");
    }

    #[test]
    fn test_should_say_an_image_can_be_saved_by_its_kind_alone() {
        for uri in [
            "data:image/png;base64,iVBORw0KGgo=",
            "data:image/jpeg;base64,/9j/",
            " data:image/webp;base64,UklG ",
            "data:image/gif;base64,R0lG",
        ] {
            assert!(image_savable(uri), "{uri}");
        }
        // A kind the chat APIs do not take, what is not an image, and a
        // file that is not on the page as data.
        for uri in [
            "data:image/bmp;base64,Qk0=",
            "data:text/plain;base64,aGk=",
            "https://server/image.png",
        ] {
            assert!(!image_savable(uri), "{uri}");
        }
    }

    #[test]
    fn test_should_read_an_image_file_by_its_kind_and_its_bytes() {
        let png = image_file("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!((png.kind, png.extension), ("PNG", "png"));
        assert_eq!(png.bytes, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(
            image_file("data:image/jpeg;base64,/9j/").map(|file| (file.kind, file.extension)),
            Some(("JPEG", "jpg"))
        );
        // Whole base64 or nothing.
        assert!(image_file("data:image/png;base64,***").is_none());
    }
}
