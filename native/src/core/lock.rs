//! A lock shared by threads and processes: a folder that holds an `owner` file with a token
//! only its holder knows (`process-and-io.md` P7). The reviews lock (`.dfw/reviews/.lock`), the
//! edit lock (`.dfw/edits/.lock`), the Penpot locks (`.dfw/penpot/`) and the layout cache's
//! (`.dfw/layout-cache.lock`) are this lock.
//!
//! The protocol, the same in every dfw process:
//! - **take**: make `<lock>.<token>.new.tmp` with the owner file (`<token>` and, on the next
//!   line, this process's id, and when it started), then rename it to `<lock>`. The
//!   rename fails while `<lock>` exists, so the lock never exists without its owner.
//! - **wait**: retry every `retry`. A lock older than `stale`, or held by the same owner for
//!   `wait`, is taken over only when the owner file's process id names a process that is gone: a
//!   live holder that is merely slow (a slow disk, a long search) keeps its lock however old it
//!   is, so two writers never work at once; [`acquire`] gives up in the end and names it. A
//!   process that started at another time than the owner file says only has the same id: after a
//!   restart, or in a container, where dfw itself can get the id of the one before it. An owner
//!   file without a process id (dfw 0.6.3 and earlier) is judged by time alone, as before. The one waiter that
//!   makes the claim folder `<lock>/takeover` (atomic, one winner) renames the lock to
//!   `<lock>.<token>.stale.tmp` and removes it; every waiter starts its wait again for the next
//!   holder.
//! - **release**: claim the lock the same way, then remove it only when its owner file still
//!   holds your token, so a holder that was taken over never removes the lock of the next one.
//! - **claim before rename**: the folder at `<lock>` is renamed only by whoever holds the claim
//!   inside it, so while you hold it the folder you checked is the folder you rename (checking
//!   the owner and then renaming `<lock>` is otherwise two steps another process can come
//!   between: a release and a new holder, whose live lock would be renamed away). The claim holds
//!   its maker's process id; a claim older than `stale` whose maker is gone is removed.
//!
//! A lock folder without an owner file (left by dfw 0.6.0 or earlier) is taken over the same way.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use super::error::DfwError;
use super::process::{is_alive, started_at, Pid};
use super::util::{unique_suffix, write_atomic};

/// The timings of a lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockTimes {
    /// A holder seen this long by one waiter is taken over when its process is gone.
    pub wait: Duration,
    /// A lock older than this is taken over at once when the process of its holder is gone.
    pub stale: Duration,
    /// Pause between two tries.
    pub retry: Duration,
}

/// How long [`acquire`] waits for holders that live, at least.
const PATIENCE: Duration = Duration::from_secs(120);

/// The timings of every lock but the Penpot export's: retry every 15 ms, take over from a holder
/// that is gone after 5 s of waiting for it or when the lock is older than 10 s.
pub const STANDARD: LockTimes = LockTimes {
    wait: Duration::from_millis(5000),
    stale: Duration::from_millis(10_000),
    retry: Duration::from_millis(15),
};

const OWNER: &str = super::paths::file::LOCK_OWNER;
const TAKEOVER: &str = "takeover";

/// A held lock; dropping it releases the lock when it is still this holder's.
#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
    token: String,
    times: LockTimes,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let mine = || owner(&self.path).as_deref() == Some(self.token.as_str());
        let start = Instant::now();
        loop {
            if !mine() {
                return; // taken over: the lock there now is someone else's
            }
            if try_claim(&self.path, &self.token) {
                break;
            }
            // A waiter's claim: it checks the owner and lets go, or takes the lock over. A
            // claim that stays longer than `stale` is a dead waiter's; waiters remove it.
            if start.elapsed() > self.times.stale {
                return;
            }
            thread::sleep(self.times.retry);
        }
        if !mine() {
            // Cleanup: our claim in a lock that is no longer ours.
            let _ = fs::remove_dir_all(self.path.join(TAKEOVER));
            return;
        }
        let aside = sibling(&self.path, &self.token, "old");
        if rename_claimed(&self.path, &aside, &self.times) {
            // Cleanup: the lock is released either way.
            let _ = fs::remove_dir_all(&aside);
        }
    }
}

/// Take the lock at `path`, waiting for a live holder (and taking over a dead one's lock).
///
/// # Errors
/// When live processes held it for [`PATIENCE`] or `stale`, whichever is longer.
pub fn acquire(path: &Path, times: &LockTimes) -> Result<Lock, DfwError> {
    acquire_patiently(path, times, PATIENCE.max(times.stale))
}

fn acquire_patiently(path: &Path, times: &LockTimes, patience: Duration) -> Result<Lock, DfwError> {
    acquire_within(path, times, patience)?.ok_or_else(|| {
        let holder = holder_id(path).map_or("another process".into(), |id| format!("process {id}"));
        DfwError::new(format!(
            "{} is held by {holder} for a long time, so nothing was changed. When that is a dfw, let it finish or end it; when no dfw runs, remove that folder. Then run the command again.",
            path.display()
        ))
    })
}

/// Take the lock at `path`, or give up after `give_up` and return `None` (a hook on a hot path,
/// `process-and-io.md` P8).
pub fn acquire_within(
    path: &Path,
    times: &LockTimes,
    give_up: Duration,
) -> Result<Option<Lock>, DfwError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|err| DfwError::at(dir, &err))?;
    }
    // Made before any token of this process, also when two threads take their first lock at once.
    FIRST.get_or_init(unique_suffix);
    let token = unique_suffix();
    let start = Instant::now();
    // The holder this waiter is waiting for and since when; a new holder starts a new wait.
    let mut waiting: Option<(Option<String>, Instant)> = None;
    // When that holder was last found alive: the check runs a process, so not at every try.
    let mut alive: Option<Instant> = None;
    loop {
        if try_take(path, &token)? {
            return Ok(Some(Lock {
                path: path.to_path_buf(),
                token,
                times: *times,
            }));
        }
        let Ok(modified) = fs::metadata(path).and_then(|m| m.modified()) else {
            // Released meanwhile, or a link that leads nowhere, which nobody will release.
            if fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink()) {
                return Err(DfwError::new(format!("{} is a symbolic link that leads nowhere, and dfw needs a lock folder there. Remove the link and run the command again.", path.display())));
            }
            if start.elapsed() >= give_up {
                return Ok(None);
            }
            continue;
        };
        if path.is_file() {
            return Err(DfwError::new(format!("{} is a file, and dfw needs a lock folder there. Remove the file and run the command again.", path.display())));
        }
        let holder = owner(path);
        match &waiting {
            Some((seen, _)) if *seen == holder => {}
            _ => {
                waiting = Some((holder.clone(), Instant::now()));
                alive = None;
            }
        }
        let waited = waiting
            .as_ref()
            .map_or(Duration::ZERO, |(_, at)| at.elapsed());
        let age = SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default();
        let ask = match alive {
            Some(at) => at.elapsed() > times.wait,
            None => age > times.stale || waited > times.wait,
        };
        if ask {
            if owner_gone(path) {
                take_over(path, &holder, &token, times);
                (waiting, alive) = (None, None);
                continue;
            }
            alive = Some(Instant::now());
        }
        if start.elapsed() >= give_up {
            return Ok(None);
        }
        thread::sleep(times.retry);
    }
}

/// One try: true when this caller now holds the lock.
fn try_take(path: &Path, token: &str) -> Result<bool, DfwError> {
    if fs::symlink_metadata(path).is_ok() {
        return Ok(false);
    }
    let new = sibling(path, token, "new");
    fs::create_dir(&new).map_err(|err| DfwError::at(path, &err))?;
    // The owner file goes into a fresh private folder that is then renamed onto the lock: the
    // lock's own atomic step, which write_atomic (a rename onto a file) would break.
    #[allow(
        clippy::disallowed_methods,
        reason = "the lock is taken by renaming a fresh folder; its owner file is written before"
    )]
    let made = fs::write(new.join(OWNER), owner_file(token)).and_then(|()| {
        // Fails while the lock exists (Unix: not empty; Windows: access denied); on Unix a
        // rename onto an empty folder succeeds, which only an owner-less lock of an older dfw is.
        match fs::rename(&new, path) {
            Err(err)
                if path.exists()
                    || matches!(
                        err.kind(),
                        io::ErrorKind::AlreadyExists
                            | io::ErrorKind::DirectoryNotEmpty
                            | io::ErrorKind::PermissionDenied
                    ) =>
            {
                Err(io::Error::new(io::ErrorKind::AlreadyExists, err))
            }
            other => other,
        }
    });
    match made {
        Ok(()) => Ok(true),
        Err(err) => {
            // Cleanup: our own temporary folder.
            let _ = fs::remove_dir_all(&new);
            if err.kind() == io::ErrorKind::AlreadyExists {
                Ok(false)
            } else {
                Err(DfwError::at(path, &err))
            }
        }
    }
}

/// Move a dead holder's lock aside and remove it. Of many waiters that judged the same lock,
/// only the one that makes the claim inside it goes on; holding the claim, it checks that the
/// owner is still the judged one and renames the lock away: nobody else renames a claimed
/// folder, so the folder checked is the folder renamed.
fn take_over(path: &Path, judged: &Option<String>, token: &str, times: &LockTimes) {
    let claim = path.join(TAKEOVER);
    if !try_claim(path, token) {
        // Another waiter or the holder's release holds the claim, or the lock is gone. A claim
        // whose maker died half way is removed once it is stale; a live maker keeps it.
        let old = fs::metadata(&claim)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok());
        if old.is_some_and(|age| age > times.stale) && owner_gone(&claim) {
            // Cleanup: a dead claimant's claim.
            let _ = fs::remove_dir_all(&claim);
        }
        return;
    }
    if owner(path) != *judged {
        // Cleanup: our claim in a lock that is not the one we judged.
        let _ = fs::remove_dir_all(&claim);
        return;
    }
    let aside = sibling(path, token, "stale");
    if rename_claimed(path, &aside, times) {
        // Cleanup: the dead holder's folder.
        let _ = fs::remove_dir_all(&aside);
    }
}

/// Rename the claimed lock at `path` to `aside`. On Windows a folder cannot be renamed while
/// another process has a file in it open (a waiter reading the owner file, a virus scan), so a
/// failure is tried again for up to `wait`. When it still fails, the claim is removed so the
/// lock is not left claimed by a live process that has stopped trying (every waiter would wait
/// for it forever); the lock then stays, and is taken over as any other.
fn rename_claimed(path: &Path, aside: &Path, times: &LockTimes) -> bool {
    let start = Instant::now();
    loop {
        if fs::rename(path, aside).is_ok() {
            return true;
        }
        if !path.exists() || start.elapsed() > times.wait {
            // Cleanup: our claim, when the lock is still there.
            let _ = fs::remove_dir_all(path.join(TAKEOVER));
            return false;
        }
        thread::sleep(times.retry);
    }
}

/// Make the claim `<lock>/takeover` (atomic, one winner) with an owner file naming this
/// process, as a lock's own owner file does, so a claim left by a process that died can be told
/// from a live one. True when this caller made it.
fn try_claim(path: &Path, token: &str) -> bool {
    let claim = path.join(TAKEOVER);
    if fs::create_dir(&claim).is_err() {
        return false;
    }
    // Cleanup on failure: without its owner file the claim is judged by age alone.
    let _ = write_atomic(&claim.join(OWNER), owner_file(token));
    true
}

/// A token older than each one this process uses, to tell its own locks from those of one that had
/// its id.
static FIRST: OnceLock<String> = OnceLock::new();

/// This process's id.
fn own_id() -> u64 {
    u64::from(std::process::id())
}

fn start_of(pid: u64) -> Option<String> {
    /// It does not change, and the question can run a program.
    static OWN: OnceLock<Option<String>> = OnceLock::new();
    let ask = || started_at(Pid::from_value(&serde_json::json!(pid))?);
    match pid == own_id() {
        true => OWN.get_or_init(ask).clone(),
        false => ask(),
    }
}

/// The text of an owner file of this process: the token, the process id, and when the process
/// started, where the system says it.
fn owner_file(token: &str) -> String {
    let started = start_of(own_id()).map_or(String::new(), |at| format!("{at}\n"));
    format!("{token}\n{}\n{started}", own_id())
}

/// The time in a token ([`unique_suffix`]).
fn time_of(token: &str) -> Option<u128> {
    token.split('.').nth(1)?.parse().ok()
}

/// The token in an owner file's text (its first line).
fn token_of(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

/// Tests: make a held lock look like the lock of a process that died (its owner file names a
/// process id that is gone), so a waiter takes it over after `wait`.
#[cfg(test)]
pub fn mark_dead(lock: &Lock) {
    write_owner_of_gone(&lock.path, &lock.token);
}

/// Tests: an owner file in `dir` naming `token` and a process id that is gone.
#[cfg(test)]
fn write_owner_of_gone(dir: &Path, token: &str) {
    let gone = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/c", "exit"])
            .spawn()
    } else {
        std::process::Command::new("true").spawn()
    };
    let pid = gone
        .and_then(|mut c| c.wait().map(|_| c.id()))
        .unwrap_or(u32::MAX - 1);
    let _ = fs::write(dir.join(OWNER), format!("{token}\n{pid}\n"));
}

/// The token of the lock's owner (the first line of its owner file).
fn owner(path: &Path) -> Option<String> {
    fs::read_to_string(path.join(OWNER))
        .ok()
        .map(|text| token_of(&text).to_string())
}

/// The process id in the owner file.
fn holder_id(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path.join(OWNER)).ok()?;
    text.lines().nth(1)?.trim().parse().ok()
}

/// Whether the owner file names a process that is gone. `false` when it names a live process, also
/// one of another user, and `true` for an owner file without a process id (dfw 0.6.3 and earlier:
/// judged by time). A process that started at another time than the file says is another one.
fn owner_gone(path: &Path) -> bool {
    let text = fs::read_to_string(path.join(OWNER)).unwrap_or_default();
    let mut lines = text.lines();
    let token = lines.next().unwrap_or_default();
    let Some(pid) = lines.next().and_then(|l| l.trim().parse::<u64>().ok()) else {
        return true;
    };
    match (lines.next(), start_of(pid)) {
        (Some(then), Some(now)) => then != now,
        // This process has the id; it made no lock before its first one.
        _ if pid == own_id() => match (time_of(token), FIRST.get().and_then(|f| time_of(f))) {
            (Some(made), Some(first)) => made < first,
            _ => true,
        },
        (_, Some(_)) => false,
        (_, None) => !Pid::from_value(&serde_json::json!(pid)).is_some_and(is_alive),
    }
}

/// `<lock>.<token>.<what>.tmp`, next to the lock (the Studio's watcher skips `.tmp` names).
fn sibling(path: &Path, token: &str, what: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{token}.{what}.tmp"));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const FAST: LockTimes = LockTimes {
        wait: Duration::from_millis(300),
        stale: Duration::from_millis(10_000),
        retry: Duration::from_millis(2),
    };

    /// Many threads under one lock: the counter they increment by read-sleep-write loses nothing.
    #[test]
    fn one_holder_at_a_time() {
        let dir = test_dir("lock-threads");
        let lock = dir.join(".lock");
        let file = dir.join("n");
        fs::write(&file, "0").unwrap();
        thread::scope(|s| {
            for _ in 0..12 {
                s.spawn(|| {
                    for _ in 0..10 {
                        let _held = acquire(&lock, &FAST).unwrap();
                        let n: u32 = fs::read_to_string(&file).unwrap().parse().unwrap();
                        thread::sleep(Duration::from_micros(200));
                        fs::write(&file, (n + 1).to_string()).unwrap();
                    }
                });
            }
        });
        assert_eq!(fs::read_to_string(&file).unwrap(), "120");
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "no lock folder is left"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// It cannot be taken, and it has no age that would let anybody take it over.
    #[cfg(unix)]
    #[test]
    fn a_link_that_leads_nowhere_is_refused_and_not_waited_for() {
        let dir = test_dir("lock-link");
        let lock = dir.join(".lock");
        std::os::unix::fs::symlink(dir.join("gone"), &lock).unwrap();
        let err = acquire(&lock, &FAST).unwrap_err();
        assert!(err.message().contains("leads nowhere"), "{}", err.message());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A holder that never releases (a crashed process) is taken over by one waiter, and the
    /// late release of the old holder does not remove the new holder's lock.
    #[test]
    fn a_dead_holder_is_taken_over_once_and_never_releases_the_next() {
        let dir = test_dir("lock-takeover");
        let lock = dir.join(".lock");
        let dead = acquire(&lock, &FAST).unwrap();
        mark_dead(&dead);
        let inside = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        thread::scope(|s| {
            for _ in 0..20 {
                s.spawn(|| {
                    let held = acquire(&lock, &FAST).unwrap();
                    assert_eq!(owner(&lock).as_deref(), Some(held.token.as_str()));
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(5));
                    inside.fetch_sub(1, Ordering::SeqCst);
                });
            }
            // The old holder wakes up while the others work: its release is a no-op.
            thread::sleep(Duration::from_millis(400));
            drop(dead);
        });
        assert_eq!(most.load(Ordering::SeqCst), 1, "never two holders at once");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing is left");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A holder that is alive but slower than `wait` (a slow disk, an antivirus scan on Windows)
    /// keeps its lock: a waiter never takes over a live process, so two writers never work at
    /// once (CI on windows-latest lost 1 of 31 comments this way).
    #[test]
    fn a_live_slow_holder_is_never_taken_over() {
        let dir = test_dir("lock-live-slow");
        let lock = dir.join(".lock");
        let inside = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        thread::scope(|s| {
            for i in 0..4 {
                let (lock, inside, most) = (&lock, &inside, &most);
                s.spawn(move || {
                    if i > 0 {
                        thread::sleep(Duration::from_millis(20));
                    }
                    let held = acquire(lock, &FAST).unwrap();
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    // T12: the slow holder itself, longer than FAST.wait (300 ms) for the first.
                    thread::sleep(Duration::from_millis(if i == 0 { 500 } else { 5 }));
                    assert_eq!(
                        owner(lock).as_deref(),
                        Some(held.token.as_str()),
                        "still the owner"
                    );
                    inside.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        assert_eq!(most.load(Ordering::SeqCst), 1, "never two holders at once");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// However old its lock is: it searches a long history. The waiter says who it is in the end.
    #[test]
    fn a_live_holder_keeps_a_lock_older_than_stale() {
        let dir = test_dir("lock-live-old");
        let lock = dir.join(".lock");
        let held = acquire(&lock, &STALE_AT_ONCE).unwrap();
        // T12: older than `stale`.
        thread::sleep(Duration::from_millis(20));
        let err = acquire_patiently(&lock, &STALE_AT_ONCE, Duration::from_millis(100)).unwrap_err();
        let holder = format!("process {}", std::process::id());
        assert!(err.message().contains(&holder), "{}", err.message());
        assert_eq!(owner(&lock).as_deref(), Some(held.token.as_str()));
        mark_dead(&held);
        drop(acquire(&lock, &STALE_AT_ONCE).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The holder is gone, and its process id is in use again: by this process (a container gives
    /// the same small ids at each start), or by another program.
    #[test]
    fn a_process_that_only_has_the_id_of_the_holder_is_no_holder() {
        let dir = test_dir("lock-same-id");
        let lock = dir.join(".lock");
        let own = std::process::id();
        let mut owners = vec![format!("{own}.1000.0\n{own}\n")];
        if start_of(own_id()).is_some() {
            let before = "Thu Jan  1 00:00:00 1970";
            owners.push(format!("{own}.1000.0\n{own}\n{before}\n"));
            // Process 1 is always there, and another user's.
            owners.push(format!("1.1000.0\n1\n{before}\n"));
        }
        for text in owners {
            fs::create_dir_all(&lock).unwrap();
            write_atomic(&lock.join(OWNER), &text).unwrap();
            thread::sleep(Duration::from_millis(20));
            let taken = acquire_within(&lock, &STALE_AT_ONCE, Duration::from_millis(500)).unwrap();
            assert!(taken.is_some(), "{text}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// `kill -0` is refused for it, and it is alive.
    #[cfg(unix)]
    #[test]
    fn a_live_holder_of_another_user_keeps_the_lock() {
        let dir = test_dir("lock-other-user");
        let lock = dir.join(".lock");
        let started = start_of(1).unwrap();
        for text in [
            "1.1000.0\n1\n".to_string(),
            format!("1.1000.0\n1\n{started}\n"),
        ] {
            fs::create_dir_all(&lock).unwrap();
            write_atomic(&lock.join(OWNER), &text).unwrap();
            // T12: older than `stale`.
            thread::sleep(Duration::from_millis(20));
            let taken = acquire_within(&lock, &STALE_AT_ONCE, Duration::from_millis(200)).unwrap();
            assert!(taken.is_none(), "{text}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_in_the_place_of_the_lock_is_refused_and_not_waited_for() {
        let dir = test_dir("lock-file");
        let lock = dir.join(".lock");
        fs::write(&lock, "").unwrap();
        let err = acquire(&lock, &FAST).unwrap_err();
        assert!(err.message().contains("is a file"), "{}", err.message());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// An owner-less lock folder (dfw 0.6.0) older than `stale` is taken over; a fresh one is
    /// waited for, and `acquire_within` gives up in time.
    #[test]
    fn an_old_lock_folder_is_taken_over_and_a_busy_lock_can_be_given_up() {
        let dir = test_dir("lock-legacy");
        let lock = dir.join(".lock");
        fs::create_dir(&lock).unwrap();
        let quick = LockTimes {
            wait: Duration::from_secs(60),
            stale: Duration::from_secs(60),
            retry: Duration::from_millis(2),
        };
        let started = Instant::now();
        assert!(acquire_within(&lock, &quick, Duration::from_millis(30))
            .unwrap()
            .is_none());
        assert!(started.elapsed() < Duration::from_secs(1));
        let old = LockTimes {
            stale: Duration::ZERO,
            ..quick
        };
        let held = acquire_within(&lock, &old, Duration::from_millis(30))
            .unwrap()
            .expect("an old lock is taken over");
        assert_eq!(owner(&lock).as_deref(), Some(held.token.as_str()));
        drop(held);
        assert!(!lock.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Timings under which every claim is already stale: only its maker's life decides.
    const STALE_AT_ONCE: LockTimes = LockTimes {
        wait: Duration::from_millis(300),
        stale: Duration::ZERO,
        retry: Duration::from_millis(2),
    };

    /// A waiter never removes the claim of a maker that is alive, however old the claim: it
    /// used to remove any claim older than `stale`, so two waiters went on at once and one
    /// renamed away the live lock of the next holder (a ".stale.tmp" folder was left behind).
    #[test]
    fn a_live_claim_is_never_removed_and_a_dead_ones_is() {
        let dir = test_dir("lock-claim");
        let lock = dir.join(".lock");
        let held = acquire(&lock, &FAST).unwrap();
        // Tokens as a waiter has them: where the system does not say when a process started, the time
        // in the token tells this process from one that had its id before.
        let (claimant, later) = (unique_suffix(), unique_suffix());
        let claim = lock.join(TAKEOVER);
        assert!(try_claim(&lock, &claimant));
        take_over(&lock, &Some(held.token.clone()), &later, &STALE_AT_ONCE);
        assert!(claim.exists(), "a live waiter's claim stays");
        assert!(lock.exists(), "and so does the lock it claimed");
        write_owner_of_gone(&claim, &claimant);
        take_over(&lock, &Some(held.token.clone()), &later, &STALE_AT_ONCE);
        assert!(!claim.exists(), "a dead waiter's stale claim is removed");
        assert!(lock.exists(), "removing it takes nothing over yet");
        drop(held);
        assert!(!lock.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A release claims the lock like a takeover does: it waits while a waiter holds the claim
    /// (that waiter checks the owner and lets go), so the folder it renames is its own lock.
    #[test]
    fn a_release_waits_for_a_waiters_claim() {
        let dir = test_dir("lock-release-claim");
        let lock = dir.join(".lock");
        let held = acquire(&lock, &FAST).unwrap();
        assert!(try_claim(&lock, "waiter"));
        thread::scope(|s| {
            let release = s.spawn(move || drop(held));
            // T12: proves nothing happens: the release holds back while the claim is there.
            thread::sleep(Duration::from_millis(50));
            assert!(lock.exists() && !release.is_finished(), "the release waits");
            fs::remove_dir_all(lock.join(TAKEOVER)).unwrap();
            release.join().unwrap();
        });
        assert!(
            !lock.exists(),
            "the release went on once the claim was gone"
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing is left");
        fs::remove_dir_all(&dir).unwrap();
    }
}
