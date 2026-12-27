//! Helpers shared by the session tests.

use crate::AppSession;

pub(crate) fn wait_for_sync_until<F>(session: &mut AppSession, mut ready: F)
where
    F: FnMut() -> bool,
{
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        session.poll_live_sources(None, None);
        if !session.sync_in_flight && ready() {
            break;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

pub(crate) fn wait_for_sync_idle(session: &mut AppSession) {
    wait_for_sync_until(session, || true);
}
