pub use shinki_emu_core_host::{BrowserSession, Entry, Format};
use std::path::PathBuf;

/// Only the library selection and verified package inventory cross to the worker.
/// Native plugin objects are created, used and dropped on that worker.
pub struct BrowserSource {
    pub location: PathBuf,
    open: Box<dyn FnOnce() -> Result<BrowserSession, String> + Send>,
}

impl BrowserSource {
    pub fn new(
        location: PathBuf,
        open: impl FnOnce() -> Result<BrowserSession, String> + Send + 'static,
    ) -> Self {
        Self {
            location,
            open: Box::new(open),
        }
    }
    pub fn open(self) -> Result<BrowserSession, String> {
        (self.open)()
    }
}
