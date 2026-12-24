//! One app at a time. The first launch holds a lock on a file in the settings folder and listens
//! on a 127.0.0.1 port it writes, with a per-launch secret, to a second file. A second launch
//! finds the lock taken and asks the first which build it is: the same build is asked to show its
//! dashboard and the second exits; another build is reported, so the person can close it and
//! start this one instead. A build before 0.3 does not answer the question (it reads only `show`).

use std::fs::{self, File, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOCK: &str = "hardpoint.lock";
const ADDRESS: &str = "hardpoint.instance";
const SHOW: &str = "show";
const QUIT: &str = "quit";
const BUILD: &str = "build";
/// The first launch writes its address just after taking the lock.
const WAIT_FOR_FIRST: Duration = Duration::from_secs(3);
/// How long a running app may take to quit (it stops a recording and closes the service).
const WAIT_FOR_QUIT: Duration = Duration::from_secs(15);
const MAX_LINE: u64 = 256;

pub enum Launch {
    /// This is the only app; keep the guard for as long as it runs.
    First(Guard),
    /// The same build was running and was asked to show itself.
    Second,
    /// Another build is running; ask the person, then [`Other::replace`] or [`Other::show`].
    Other(Other),
}

/// Holds the lock; the listener hands each valid request to the callbacks.
pub struct Guard {
    _lock: File,
    listener: TcpListener,
    secret: String,
    build: String,
}

/// What a running app was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Show,
    Quit,
}

impl Guard {
    /// Calls `on_ask` (on a thread of its own) each time another launch asks to show or quit,
    /// and answers a launch that asks which build this is.
    pub fn serve(self, on_ask: impl Fn(Ask) + Send + 'static) {
        std::thread::spawn(move || {
            // Bound by name so the closure owns the lock too, not only the fields it reads.
            let Guard {
                _lock: _held,
                listener,
                secret,
                build,
            } = self;
            for stream in listener.incoming().flatten() {
                let Some((mut stream, line)) = read_request(stream) else {
                    continue;
                };
                let Some((word, given)) = line.split_once(' ') else {
                    continue;
                };
                if given != secret {
                    continue;
                }
                match word {
                    SHOW => on_ask(Ask::Show),
                    QUIT => on_ask(Ask::Quit),
                    BUILD => {
                        let _ = stream.write_all(format!("{build}\n").as_bytes());
                    }
                    _ => {}
                }
            }
        });
    }
}

fn read_request(stream: TcpStream) -> Option<(TcpStream, String)> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_LINE))
        .read_line(&mut line)
        .ok()?;
    Some((stream, line.trim_end().to_owned()))
}

fn secret() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Another build that holds the lock.
pub struct Other {
    dir: PathBuf,
    port: u16,
    secret: String,
    /// Its build, or `None` for a build before 0.3, which does not say.
    pub build: Option<String>,
    own_build: String,
}

impl Other {
    /// Its instance port, to find the process of a build that cannot be asked to quit.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Asks it to show its dashboard; this launch then exits.
    pub fn show(&self) -> io::Result<()> {
        send(self.port, &format!("{SHOW} {}", self.secret))
    }

    /// Closes it and takes its place. A build from 0.3 on is asked to quit; an older one is ended
    /// with `force` (which gets the port). Waits for the lock to come free.
    pub fn replace(self, force: impl FnOnce(u16) -> io::Result<()>) -> io::Result<Guard> {
        if self.build.is_some() {
            send(self.port, &format!("{QUIT} {}", self.secret))?;
        } else {
            force(self.port)?;
        }
        let started = Instant::now();
        loop {
            match take_lock(&self.dir)? {
                Some(lock) => return first(&self.dir, lock, self.own_build),
                None if started.elapsed() > WAIT_FOR_QUIT => {
                    return Err(io::Error::other(
                        "the running Hardpoint did not close in 15 s; quit it from its tray icon and start this one again",
                    ));
                }
                None => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }
}

fn take_lock(dir: &Path) -> io::Result<Option<File>> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn first(dir: &Path, lock: File, build: String) -> io::Result<Guard> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let secret = secret()?;
    let port = listener.local_addr()?.port();
    fs::write(dir.join(ADDRESS), format!("{port} {secret}\n"))?;
    Ok(Guard {
        _lock: lock,
        listener,
        secret,
        build,
    })
}

/// `build` names this build (one line); a running app of the same build is asked to show.
pub fn launch(dir: &Path, build: &str) -> io::Result<Launch> {
    fs::create_dir_all(dir)?;
    if let Some(lock) = take_lock(dir)? {
        return Ok(Launch::First(first(dir, lock, build.to_owned())?));
    }
    let (port, secret) = address(&dir.join(ADDRESS))?;
    let running = ask_build(port, &secret);
    if running.as_deref() == Some(build) {
        send(port, &format!("{SHOW} {secret}"))?;
        return Ok(Launch::Second);
    }
    Ok(Launch::Other(Other {
        dir: dir.to_owned(),
        port,
        secret,
        build: running,
        own_build: build.to_owned(),
    }))
}

/// The running app's address, once it has written it.
fn address(file: &Path) -> io::Result<(u16, String)> {
    let started = Instant::now();
    loop {
        let read = fs::read_to_string(file).and_then(|text| {
            let (port, secret) = text
                .trim()
                .split_once(' ')
                .ok_or_else(|| io::Error::other("no address yet"))?;
            let port: u16 = port.parse().map_err(io::Error::other)?;
            TcpStream::connect_timeout(
                &(Ipv4Addr::LOCALHOST, port).into(),
                Duration::from_secs(2),
            )?;
            Ok((port, secret.to_owned()))
        });
        match read {
            Ok(found) => return Ok(found),
            Err(e) if started.elapsed() > WAIT_FOR_FIRST => {
                return Err(io::Error::other(format!(
                    "another Hardpoint is running but did not answer: {e}"
                )));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn connect(port: u16) -> io::Result<TcpStream> {
    TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2))
}

fn send(port: u16, line: &str) -> io::Result<()> {
    connect(port)?.write_all(format!("{line}\n").as_bytes())
}

/// The running app's build; `None` when it does not answer (a build before 0.3).
fn ask_build(port: u16, secret: &str) -> Option<String> {
    let mut s = connect(port).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(format!("{BUILD} {secret}\n").as_bytes()).ok()?;
    let mut line = String::new();
    BufReader::new(s.take(MAX_LINE)).read_line(&mut line).ok()?;
    Some(line.trim_end().to_owned()).filter(|l| !l.is_empty())
}

/// The process listening on 127.0.0.1:`port`, from `netstat -ano -p TCP` output.
pub fn listening_pid(netstat: &str, port: u16) -> Option<u32> {
    let wanted = format!("127.0.0.1:{port}");
    netstat.lines().find_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        match cols.as_slice() {
            ["TCP", local, _, "LISTENING", pid] if *local == wanted => pid.parse().ok(),
            _ => None,
        }
    })
}

/// The product name and image name from the takeover query's `ProductName|ModuleName` line.
pub fn product_of(output: &str) -> Option<(String, String)> {
    let line = output.lines().map(str::trim).find(|l| !l.is_empty())?;
    let (product, image) = line.split_once('|')?;
    Some((product.trim().to_owned(), image.trim().to_owned()))
}

/// Whether a version resource's product name is Hardpoint's, whatever the exe is called.
pub fn is_hardpoint_product(product: &str) -> bool {
    product.eq_ignore_ascii_case("Hardpoint")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn first_of(dir: &Path, build: &str) -> Guard {
        let Launch::First(guard) = launch(dir, build).unwrap() else {
            panic!("the first launch is first");
        };
        guard
    }

    #[test]
    fn a_second_launch_of_the_same_build_asks_the_first_to_show() {
        let dir = tempfile::tempdir().unwrap();
        let guard = first_of(dir.path(), "0.3.0 a");
        let port = guard.listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        guard.serve(move |ask| tx.send(ask).unwrap());

        let mut wrong = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        wrong.write_all(b"show 00\n").unwrap();
        drop(wrong);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());

        assert!(matches!(
            launch(dir.path(), "0.3.0 a").unwrap(),
            Launch::Second
        ));
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), Ask::Show);
    }

    #[test]
    fn another_build_is_reported_and_can_show_the_running_one() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        first_of(dir.path(), "0.3.0 old").serve(move |ask| tx.send(ask).unwrap());
        let Launch::Other(other) = launch(dir.path(), "0.3.0 new").unwrap() else {
            panic!("another build is reported");
        };
        assert_eq!(other.build.as_deref(), Some("0.3.0 old"));
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing asked yet"
        );
        other.show().unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), Ask::Show);
    }

    #[test]
    fn replacing_another_build_asks_it_to_quit_and_takes_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        // A running 0.3 app that answers which build it is and lets go of the lock on quit, as
        // its process ending does.
        let lock = take_lock(dir.path()).unwrap().unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        fs::write(dir.path().join(ADDRESS), format!("{port} abc\n")).unwrap();
        let old = std::thread::spawn(move || {
            let mut lock = Some(lock);
            for s in listener.incoming().flatten() {
                let Some((mut s, line)) = read_request(s) else {
                    continue;
                };
                match line.as_str() {
                    "build abc" => s.write_all(b"0.3.0 old\n").unwrap(),
                    "quit abc" => {
                        lock.take();
                        return;
                    }
                    _ => {}
                }
            }
        });
        let Launch::Other(other) = launch(dir.path(), "0.3.0 new").unwrap() else {
            panic!("another build is reported");
        };
        assert_eq!(other.build.as_deref(), Some("0.3.0 old"));
        let guard = other
            .replace(|_| panic!("a 0.3 build is asked, not forced"))
            .unwrap();
        old.join().unwrap();
        assert_eq!(guard.build, "0.3.0 new");
        let (port2, _) = address(&dir.path().join(ADDRESS)).unwrap();
        assert_eq!(port2, guard.listener.local_addr().unwrap().port());
    }

    #[test]
    fn a_build_before_0_3_does_not_say_and_is_forced() {
        let dir = tempfile::tempdir().unwrap();
        // A 0.2 app: the lock, the address file, and a listener that reads one line and answers
        // nothing.
        let lock = take_lock(dir.path()).unwrap().unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        fs::write(dir.path().join(ADDRESS), format!("{port} abc\n")).unwrap();
        let old = std::thread::spawn(move || {
            for s in listener.incoming().flatten().take(1) {
                let _ = read_request(s);
            }
            drop(lock);
        });
        let Launch::Other(other) = launch(dir.path(), "0.3.0 new").unwrap() else {
            panic!("an older build is reported");
        };
        assert_eq!(other.build, None);
        let forced = std::sync::Arc::new(std::sync::Mutex::new(None));
        let seen = std::sync::Arc::clone(&forced);
        let guard = other
            .replace(move |p| {
                *seen.lock().unwrap() = Some(p);
                Ok(())
            })
            .unwrap();
        old.join().unwrap();
        assert_eq!(*forced.lock().unwrap(), Some(port));
        assert_eq!(guard.build, "0.3.0 new");
    }

    #[test]
    fn finds_the_listening_process_in_netstat_output() {
        let text = "\nActive Connections\n\n  Proto  Local Address          Foreign Address        State           PID\n  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1052\n  TCP    127.0.0.1:51234        0.0.0.0:0              LISTENING       8840\n  TCP    127.0.0.1:51234        127.0.0.1:51300        ESTABLISHED     8840\n  TCP    127.0.0.1:5123         0.0.0.0:0              LISTENING       77\n";
        assert_eq!(listening_pid(text, 51234), Some(8840));
        assert_eq!(listening_pid(text, 5123), Some(77));
        assert_eq!(listening_pid(text, 9999), None);
    }

    #[test]
    fn knows_hardpoint_by_its_product_name_not_its_file_name() {
        assert_eq!(
            product_of("Hardpoint|HP.exe\r\n"),
            Some(("Hardpoint".to_owned(), "HP.exe".to_owned()))
        );
        assert!(is_hardpoint_product("Hardpoint"));
        assert!(!is_hardpoint_product("Google Chrome"));
        assert!(!is_hardpoint_product(""));
        assert_eq!(product_of(""), None);
    }
}
