//! Checks in the background what Dota 2 needs to send its data, and installs the file.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use truesight_adapters::dota_setup::{self, DotaSetup, GsiFile};

type Inspect = dyn Fn(Option<PathBuf>, Option<u64>) -> DotaSetup + Send + Sync;
type Install = dyn Fn(&DotaSetup) -> bool + Send + Sync;

struct Outcome {
    setup: DotaSetup,
    installed: Option<bool>,
}

/// What is known about the connection. One job at a time.
#[derive(Default)]
pub struct DotaLink {
    setup: Option<DotaSetup>,
    /// Whether the last installation worked; missing if there was none.
    installed: Option<bool>,
    job: Option<Receiver<Outcome>>,
    /// Missing in tests, which must not look at this computer.
    work: Option<(Arc<Inspect>, Arc<Install>)>,
}

impl DotaLink {
    pub fn for_this_computer() -> Self {
        Self::with_work(
            Arc::new(|folder, steam32| dota_setup::inspect(folder.as_deref(), steam32)),
            Arc::new(|setup| dota_setup::install_gsi_file(setup).is_ok()),
        )
    }

    pub(crate) fn with_work(inspect: Arc<Inspect>, install: Arc<Install>) -> Self {
        Self {
            work: Some((inspect, install)),
            ..Self::default()
        }
    }

    pub fn setup(&self) -> Option<&DotaSetup> {
        self.setup.as_ref()
    }

    pub fn installed(&self) -> Option<bool> {
        self.installed
    }

    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn check(&mut self, folder: Option<PathBuf>, steam32: Option<u64>) {
        let Some((inspect, _)) = self.work.clone() else {
            return;
        };
        self.start(move || Outcome {
            setup: inspect(folder, steam32),
            installed: None,
        });
    }

    /// Installs the file where the last check found Dota 2, and checks again.
    pub fn install(&mut self, folder: Option<PathBuf>, steam32: Option<u64>) {
        let (Some((inspect, install)), Some(setup)) = (self.work.clone(), self.setup.clone())
        else {
            return;
        };
        self.start(move || {
            let copied = install(&setup);
            let setup = inspect(folder, steam32);
            Outcome {
                installed: Some(copied && setup.file == GsiFile::Current),
                setup,
            }
        });
    }

    fn start(&mut self, job: impl FnOnce() -> Outcome + Send + 'static) {
        if self.is_busy() {
            return;
        }
        let (sender, receiver) = channel();
        let thread = std::thread::Builder::new()
            .name("truesight-dota-link".into())
            .spawn(move || {
                let _ = sender.send(job());
            });
        if thread.is_ok() {
            self.job = Some(receiver);
        }
    }

    /// Takes the result of a finished job and returns whether there was one.
    pub fn poll(&mut self) -> bool {
        match self.job.as_ref().map(Receiver::try_recv) {
            Some(Ok(outcome)) => {
                self.setup = Some(outcome.setup);
                self.installed = outcome.installed.or(self.installed);
                self.job = None;
                true
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.job = None;
                false
            }
            Some(Err(TryRecvError::Empty)) | None => false,
        }
    }
}

impl super::AppSession {
    /// Remembers where the user says Dota 2 is; an empty text goes back to looking for it.
    pub fn set_dota_folder(&mut self, folder: &str) {
        self.dota_folder = clean_folder(folder);
        let _ = self.persist_ui_config();
    }
}

/// Written with `/`, which Windows accepts too and needs no escapes in the settings file.
pub(super) fn clean_folder(folder: &str) -> Option<String> {
    let folder = folder.trim().trim_matches('"').replace('\\', "/");
    let usable = !folder.is_empty() && !folder.contains(['"', '\n', '\r', '#']);
    usable.then_some(folder)
}
