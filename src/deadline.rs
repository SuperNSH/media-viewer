use std::{sync::mpsc, thread, time::Duration};

use crate::{
    backend::ShowDone,
    error::{ErrorKind, ViewerError},
    viewer::ViewerResult,
};

pub(crate) fn answer_within(
    limit: Duration,
    done: ShowDone,
    work: impl FnOnce() -> Result<ViewerResult, ViewerError> + Send + 'static,
) -> Result<(), ViewerError> {
    let failed = |_| ViewerError::new(ErrorKind::Failed);
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("nsh-media-viewer-open".to_owned())
        .spawn(move || {
            let _ = send.send(work());
        })
        .map_err(failed)?;
    thread::Builder::new()
        .name("nsh-media-viewer-wait".to_owned())
        .spawn(move || {
            done(
                receive
                    .recv_timeout(limit)
                    .unwrap_or_else(|_| Err(ViewerError::new(ErrorKind::Failed))),
            );
        })
        .map(|_| ())
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::answer_within;
    use crate::{ErrorKind, ViewerResult, ViewerStatus};

    #[test]
    fn work_that_does_not_come_back_is_answered_with_a_failure() {
        let (send, receive) = mpsc::channel();
        answer_within(
            Duration::from_millis(50),
            Box::new(move |answer| send.send(answer).unwrap()),
            || {
                std::thread::sleep(Duration::from_secs(30));
                Ok(ViewerResult {
                    status: ViewerStatus::Opened,
                })
            },
        )
        .unwrap();
        let answer = receive.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(answer.unwrap_err().kind(), ErrorKind::Failed);
    }
}
