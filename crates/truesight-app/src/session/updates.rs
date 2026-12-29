//! Checks for new versions and installs them in the background.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use truesight_adapters::update::{self, UpdateChannel, UpdateError, Version};

/// Time between two automatic checks.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Version),
    Installing(Version),
    /// In place; used from the next start on.
    Installed(Version),
    Failed(UpdateError),
}

type Check = dyn Fn(UpdateChannel) -> Result<Option<Version>, UpdateError> + Send + Sync;
type Install = dyn Fn(Version) -> Result<(), UpdateError> + Send + Sync;

/// One job at a time: either a check or an installation.
#[derive(Default)]
pub struct Updates {
    status: UpdateStatus,
    job: Option<Receiver<UpdateStatus>>,
    next_check: Option<Instant>,
    /// Version that did not install; only a click tries it again.
    failed: Option<Version>,
    /// Missing in tests, where nothing may reach the network or this program.
    work: Option<(Arc<Check>, Arc<Install>)>,
    program: PathBuf,
    restart: Arc<AtomicBool>,
}

/// Starts the program again after this copy has closed.
pub struct RestartCommand(PathBuf, Arc<AtomicBool>);

impl RestartCommand {
    pub fn run_if_requested(self) {
        if self.1.load(Ordering::Acquire) {
            let _ = Command::new(self.0)
                .args(std::env::args_os().skip(1))
                .spawn();
        }
    }
}

impl Updates {
    /// Updates for the file this process was started from.
    pub fn for_running_program() -> Self {
        // Asked once: after an update the system reports the replaced file.
        static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
        let Some(program) = PROGRAM.get_or_init(|| std::env::current_exe().ok()) else {
            return Self::default();
        };
        update::discard_replaced_files(program);
        let target = program.clone();
        let install = move |version| update::install(version, &target);
        Self {
            program: program.clone(),
            ..Self::with_work(Arc::new(update::newest), Arc::new(install))
        }
    }

    pub(crate) fn with_work(check: Arc<Check>, install: Arc<Install>) -> Self {
        Self {
            work: Some((check, install)),
            ..Self::default()
        }
    }

    pub fn status(&self) -> UpdateStatus {
        self.status
    }

    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn restart_command(&self) -> RestartCommand {
        RestartCommand(self.program.clone(), Arc::clone(&self.restart))
    }

    /// The caller closes the app; the program starts again once it has.
    pub fn request_restart(&self) {
        self.restart.store(true, Ordering::Release);
    }

    pub fn check(&mut self, channel: UpdateChannel) {
        let Some((check, _)) = self.work.clone() else {
            return;
        };
        self.start(UpdateStatus::Checking, move || match check(channel) {
            Ok(Some(newest)) if Version::current().is_some_and(|current| newest > current) => {
                UpdateStatus::Available(newest)
            }
            Ok(_) => UpdateStatus::UpToDate,
            Err(error) => UpdateStatus::Failed(error),
        });
    }

    pub fn install(&mut self, version: Version) {
        let Some((_, install)) = self.work.clone() else {
            return;
        };
        self.start(UpdateStatus::Installing(version), move || {
            install(version)
                .map_or_else(UpdateStatus::Failed, |()| UpdateStatus::Installed(version))
        });
    }

    fn start(&mut self, status: UpdateStatus, job: impl FnOnce() -> UpdateStatus + Send + 'static) {
        let done = matches!(self.status, UpdateStatus::Installed(_));
        if done || self.is_busy() {
            return;
        }
        let (sender, receiver) = channel();
        let thread = std::thread::Builder::new()
            .name("truesight-update".into())
            .spawn(move || {
                let _ = sender.send(job());
            });
        if thread.is_ok() {
            self.status = status;
            self.job = Some(receiver);
        }
    }

    /// Forgets what the other channel offered. An installation goes on.
    pub fn channel_changed(&mut self) {
        let keeps = matches!(
            self.status,
            UpdateStatus::Installing(_) | UpdateStatus::Installed(_)
        );
        if !keeps {
            self.status = UpdateStatus::Idle;
            self.job = None;
            self.next_check = None;
        }
    }

    /// Takes the result of a finished job and returns whether the status changed.
    pub fn poll(&mut self) -> bool {
        let result = match self.job.as_ref().map(Receiver::try_recv) {
            Some(Ok(status)) => status,
            Some(Err(TryRecvError::Disconnected)) => UpdateStatus::Failed(UpdateError::Network),
            Some(Err(TryRecvError::Empty)) | None => return false,
        };
        if let (UpdateStatus::Installing(version), UpdateStatus::Failed(_)) = (self.status, result)
        {
            self.failed = Some(version);
        }
        self.status = result;
        self.job = None;
        true
    }

    /// Does the next automatic step: a check, or an installation if `may_install`. Callers must not
    /// allow installations while a match may be running; a check is one small request.
    pub fn advance(&mut self, channel: UpdateChannel, now: Instant, may_install: bool) {
        if may_install
            && let UpdateStatus::Available(version) = self.status
            && self.failed != Some(version)
        {
            self.install(version);
        } else if !self.is_busy() && self.next_check.is_none_or(|at| now >= at) {
            self.next_check = Some(now + CHECK_EVERY);
            self.check(channel);
        }
    }
}

impl super::AppSession {
    pub fn active_update_channel(&self) -> UpdateChannel {
        self.update_channel
            .unwrap_or_else(UpdateChannel::of_running_version)
    }

    pub fn set_update_channel(&mut self, channel: UpdateChannel) {
        self.update_channel = Some(channel);
        let _ = self.persist_ui_config();
    }

    pub fn set_auto_update(&mut self, on: bool) {
        self.auto_update = on;
        let _ = self.persist_ui_config();
    }

    pub fn set_announce_updates(&mut self, on: bool) {
        self.announce_updates = on;
        let _ = self.persist_ui_config();
    }
}
