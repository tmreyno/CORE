// Only live batches are controllable. A finished batch must not leave a
// paused flag behind for the next project or for another window.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

const RUNNING: u8 = 0;
const PAUSED: u8 = 1;
const STOPPED: u8 = 2;
pub(crate) struct Queue(AtomicU8);
impl Queue {
    pub(super) fn paused(&self) -> bool {
        self.0.load(Ordering::Acquire) == PAUSED
    }
    pub(super) fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire) == STOPPED
    }
}

static QUEUES: LazyLock<Mutex<HashMap<String, Weak<Queue>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn begin(label: &str) -> Result<Arc<Queue>, String> {
    let mut queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
    queues.retain(|_, queue| queue.strong_count() > 0);
    if queues.contains_key(label) {
        return Err("Verification already running in this window".into());
    }
    let flag = Arc::new(Queue(AtomicU8::new(RUNNING)));
    queues.insert(label.into(), Arc::downgrade(&flag));
    Ok(flag)
}

fn change(label: &str, state: u8) -> Result<(), String> {
    let queues = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
    let queue = queues
        .get(label)
        .and_then(Weak::upgrade)
        .ok_or("No active hash queue")?;
    if queue.stopped() {
        return Err("Hash queue is stopping".into());
    }
    queue.0.store(state, Ordering::Release);
    Ok(())
}

pub(super) fn set_paused(label: &str, paused: bool) -> Result<(), String> {
    change(label, if paused { PAUSED } else { RUNNING })
}

pub(crate) fn stop(label: &str) -> Result<(), String> {
    change(label, STOPPED)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_are_scoped_and_expire_with_the_batch() {
        let first = begin("queue-test-a").unwrap();
        let other = begin("queue-test-b").unwrap();
        assert!(begin("queue-test-a").is_err());
        set_paused("queue-test-a", true).unwrap();
        assert!(first.paused());
        assert!(!other.paused());
        set_paused("queue-test-a", false).unwrap();
        assert!(!first.paused());
        set_paused("queue-test-a", true).unwrap();
        stop("queue-test-a").unwrap();
        assert!(first.stopped() && !first.paused());
        assert!(set_paused("queue-test-a", false).is_err());
        assert!(!other.stopped());
        drop(first);
        assert!(set_paused("queue-test-a", false).is_err());
        assert!(!begin("queue-test-a").unwrap().stopped());
    }
}
