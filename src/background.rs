//! Disk work kept off the thread that draws and reads keys.
//!
//! A stat, statvfs or readdir on a dead network mount does not fail, it waits -
//! for minutes, or forever on a hard NFS mount. On the UI thread, any of them
//! froze the whole program, Esc and F10 included. Here each runs on its own
//! thread and the UI waits only a moment: on a responsive disk the answer
//! arrives before the frame is drawn, so nothing looks different; on a dead one
//! the UI carries on and picks it up later.

use crate::fs_ops::Mount;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// One thread answering one question at a time, where only the latest matters:
/// what the cursor is on. Asking while it is busy replaces the waiting question
/// instead of queueing, so holding an arrow key over a dead mount costs one
/// stuck thread, not one per key.
pub struct Latest<Q, A> {
    slot: Arc<(Mutex<Slot<Q>>, Condvar)>,
    answers: Receiver<(Q, A)>,
}

struct Slot<Q> {
    question: Option<Q>,
    closed: bool,
}

impl<Q: Send + 'static, A: Send + 'static> Latest<Q, A> {
    pub fn new(work: impl Fn(&Q) -> A + Send + 'static) -> Self {
        let slot = Arc::new((Mutex::new(Slot { question: None, closed: false }), Condvar::new()));
        let (sender, answers) = mpsc::channel();
        let worker_slot = Arc::clone(&slot);
        std::thread::spawn(move || {
            loop {
                let question = {
                    let (lock, wake) = &*worker_slot;
                    let mut slot = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    loop {
                        if slot.closed {
                            return;
                        }
                        if let Some(question) = slot.question.take() {
                            break question;
                        }
                        slot = wake.wait(slot).unwrap_or_else(PoisonError::into_inner);
                    }
                };
                let answer = work(&question);
                if sender.send((question, answer)).is_err() {
                    return;
                }
            }
        });
        Latest { slot, answers }
    }

    /// Ask the thread, replacing any question it has not started.
    pub fn ask(&self, question: Q) {
        let (lock, wake) = &*self.slot;
        lock.lock().unwrap_or_else(PoisonError::into_inner).question = Some(question);
        wake.notify_one();
    }

    /// The newest answer, waiting up to `wait` if none has come. Older queued
    /// answers are skipped.
    pub fn answer(&self, wait: Duration) -> Option<(Q, A)> {
        let mut newest = match self.answers.recv_timeout(wait) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
        };
        while let Ok(answer) = self.answers.try_recv() {
            newest = answer;
        }
        Some(newest)
    }
}

impl<Q, A> Drop for Latest<Q, A> {
    fn drop(&mut self) {
        let (lock, wake) = &*self.slot;
        lock.lock().unwrap_or_else(PoisonError::into_inner).closed = true;
        wake.notify_one();
    }
}

/// What the watchers report. Only changes are sent, so an idle panel costs a
/// message only when something moves. Keyed by directory, not side: Ctrl+U
/// swaps panels, watchers and all.
pub enum WatchEvent {
    /// A panel's directory changed on disk since it was read.
    Changed { dir: PathBuf },
    /// Used and total bytes on that directory's filesystem.
    Disk { dir: PathBuf, usage: Option<(u64, u64)> },
    /// The mounts shown in the drive strips.
    Mounts(Vec<Mount>),
}

/// A watcher thread, stopped when dropped. One stuck in a stat on a dead mount
/// is simply abandoned; nobody waits on what it sends.
pub struct Watch {
    pub dir: PathBuf,
    stop: Arc<AtomicBool>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// When `probe` last changed: its modified time - or, for the trash folder,
/// which is not on disk, the trash's own.
pub fn modified(probe: &Path) -> Option<SystemTime> {
    if crate::archive::trash::is_trash_folder(probe) {
        return crate::archive::trash::changed();
    }
    std::fs::metadata(probe).and_then(|metadata| metadata.modified()).ok()
}

/// Watch a panel's directory: its modified time, which changes when entries are
/// added, removed or renamed, and its filesystem's free space, which changes
/// with any write there. `stamp` and `usage` are what the watched listing saw,
/// so a change during the read is still reported. `probe` is what is checked:
/// the directory, or for a directory inside an archive, the archive file, since
/// the inner one has no time of its own.
pub fn watch_dir(dir: PathBuf, probe: PathBuf, mut stamp: Option<SystemTime>, mut usage: Option<(u64, u64)>, interval: Duration, events: Sender<WatchEvent>) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let (watched, worker_stop) = (dir.clone(), Arc::clone(&stop));
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(interval);
            if worker_stop.load(Ordering::Relaxed) {
                return;
            }
            let now = modified(&probe);
            if now != stamp {
                stamp = now;
                if events.send(WatchEvent::Changed { dir: watched.clone() }).is_err() {
                    return;
                }
            }
            // The trash folder's space is its home directory's.
            let now = crate::fs_ops::disk_usage(probe.parent().filter(|_| crate::archive::trash::is_trash_folder(&probe)).unwrap_or(&probe));
            if now != usage {
                usage = now;
                if events.send(WatchEvent::Disk { dir: watched.clone(), usage }).is_err() {
                    return;
                }
            }
        }
    });
    Watch { dir, stop }
}

/// Watch the mounts, so a drive plugged in or pulled out shows in the strip.
/// The first list is sent at once.
pub fn watch_mounts(interval: Duration, events: Sender<WatchEvent>) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut known: Option<Vec<Mount>> = None;
        loop {
            let mounts = crate::fs_ops::list_mounts();
            if known.as_ref() != Some(&mounts) {
                known = Some(mounts.clone());
                if events.send(WatchEvent::Mounts(mounts)).is_err() {
                    return;
                }
            }
            std::thread::sleep(interval);
            if worker_stop.load(Ordering::Relaxed) {
                return;
            }
        }
    });
    Watch { dir: PathBuf::new(), stop }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_question_is_answered_when_it_falls_behind() {
        // A worker stuck on its first question, as in a stat on a dead mount,
        // while three more are asked.
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let worker_gate = Arc::clone(&gate);
        let latest = Latest::new(move |question: &u32| {
            drop(worker_gate.lock().unwrap());
            question * 10
        });
        latest.ask(1);
        std::thread::sleep(Duration::from_millis(20));
        latest.ask(2);
        latest.ask(3);
        assert_eq!(latest.answer(Duration::ZERO).map(|(question, _)| question), None, "nothing is in yet");
        drop(held);

        // The one it was on, then only the last of those waiting.
        let mut answered = Vec::new();
        while let Some(answer) = latest.answer(Duration::from_millis(200)) {
            answered.push(answer);
        }
        assert_eq!(answered.last(), Some(&(3, 30)));
        assert!(!answered.iter().any(|&(question, _)| question == 2), "{answered:?}");
    }
}
