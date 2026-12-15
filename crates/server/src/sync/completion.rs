use super::*;
pub(super) fn finish_refresh(
    worker: &AppState,
    jobs: &[Job],
    record_history: bool,
    panicked: bool,
) {
    let interrupted = panicked || worker.shutdown.is_cancelled();
    let mut runtime = worker.runtime.write();
    finish(&mut runtime, jobs, record_history, interrupted);
    drop(runtime);
    let _ = worker.events.send(Notification::Change);
}
