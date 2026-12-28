use std::{
    future::ready,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::ViewerError,
    options::{ShowDataParams, ShowParams},
    viewer::ViewerResult,
};

#[derive(Clone)]
pub struct FakeBackend {
    state: Arc<Mutex<FakeState>>,
}

struct FakeState {
    available: Result<bool, ViewerError>,
    next_start_error: Option<ViewerError>,
    waiting: Option<ShowDone>,
    shows: usize,
    last_params: Option<ShowParams>,
    last_data_params: Option<ShowDataParams>,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeBackend {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                available: Ok(true),
                next_start_error: None,
                waiting: None,
                shows: 0,
                last_params: None,
                last_data_params: None,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_available(&self, answer: Result<bool, ViewerError>) {
        self.lock().available = answer;
    }

    pub fn fail_next_show(&self, error: ViewerError) {
        self.lock().next_start_error = Some(error);
    }

    pub fn pending_show(&self) -> bool {
        self.lock().waiting.is_some()
    }

    pub fn deliver_show(&self, answer: Result<ViewerResult, ViewerError>) -> bool {
        let waiting = self.lock().waiting.take();
        match waiting {
            Some(done) => {
                done(answer);
                true
            }
            None => false,
        }
    }

    pub fn shows_started(&self) -> usize {
        self.lock().shows
    }

    pub fn last_params(&self) -> Option<ShowParams> {
        self.lock().last_params.clone()
    }

    pub fn last_data_params(&self) -> Option<ShowDataParams> {
        self.lock().last_data_params.clone()
    }
}

impl FakeState {
    fn start(&mut self, done: ShowDone) -> Result<(), ViewerError> {
        if let Some(error) = self.next_start_error.take() {
            return Err(error);
        }
        self.shows += 1;
        self.waiting = Some(done);
        Ok(())
    }
}

impl Backend for FakeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(self.lock().available.clone()))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let mut state = self.lock();
        state.last_params = Some(params.clone());
        state.start(done)
    }

    fn staging_root(&self) -> Result<Option<PathBuf>, ViewerError> {
        Ok(None)
    }

    fn start_show_data(&self, params: &ShowDataParams, done: ShowDone) -> Result<(), ViewerError> {
        let mut state = self.lock();
        state.last_data_params = Some(params.clone());
        state.start(done)
    }
}
