//! Real transfers on 127.0.0.1. Nothing here touches the network of the machine.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

use super::super::storage::test_folder;
use super::*;

const LONG: Duration = Duration::from_secs(20);

fn settings(folder: &Path) -> Settings {
    Settings { listen: Ipv4Addr::LOCALHOST, port: Some(0), folder: folder.to_path_buf(), ..Settings::default() }
}

fn start(folder: &Path) -> PhoneServer {
    PhoneServer::start(settings(folder), || {}).unwrap()
}

fn connect(server: &PhoneServer) -> TcpStream {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
    stream.set_read_timeout(Some(LONG)).unwrap();
    stream
}

/// Path of the page, taken from its public address.
fn path(server: &PhoneServer) -> String {
    let url = server.url(Ipv4Addr::LOCALHOST);
    url.strip_prefix(&format!("http://127.0.0.1:{}", server.port())).unwrap().to_string()
}

fn answer(mut stream: TcpStream) -> (u16, String) {
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let status = text.split(' ').nth(1).unwrap().parse().unwrap();
    (status, text)
}

fn exchange(server: &PhoneServer, request: &str) -> (u16, String) {
    let mut stream = connect(server);
    stream.write_all(request.as_bytes()).unwrap();
    answer(stream)
}

fn get(server: &PhoneServer, path: &str) -> u16 {
    exchange(server, &format!("GET {path} HTTP/1.1\r\nHost: a\r\n\r\n")).0
}

fn post(server: &PhoneServer, body: &str) -> (u16, String) {
    exchange(server, &format!("POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: {}\r\n\r\n{body}", path(server), body.len()))
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LONG, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn count(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

/// Bytes on the disk in the folder of the videos.
fn on_disk(folder: &Path) -> u64 {
    fs::read_dir(folder).unwrap().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

#[test]
fn a_large_video_goes_to_the_disk_as_it_comes() {
    const BLOCK: usize = 1 << 20;
    const BLOCKS: usize = 160;
    let folder = test_folder("large");
    let notices = Arc::new(AtomicUsize::new(0));
    let counter = notices.clone();
    let server = PhoneServer::start(settings(&folder), move || {
        counter.fetch_add(1, Ordering::Relaxed);
    })
    .unwrap();
    assert_eq!(server.status(), Status::Waiting);
    assert_eq!(get(&server, &path(&server)), 200);
    assert_eq!(server.status(), Status::PageOpened);

    let total = (BLOCK * BLOCKS) as u64;
    let block = |n: usize| (0..BLOCK).map(|i| (i * 31 + n * 7 + (i >> 8)) as u8).collect::<Vec<u8>>();
    let mut stream = connect(&server);
    write!(stream, "POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: {total}\r\n\r\n", path(&server)).unwrap();
    for n in 0..BLOCKS {
        stream.write_all(&block(n)).unwrap();
        if n + 1 == BLOCKS / 2 {
            // The whole first half is on the disk while the phone is still sending.
            wait("first half written", || on_disk(&folder) == total / 2);
            wait("progress", || server.status() == Status::Receiving { received: total / 2, total });
            assert!(server.take_video().is_none());
        }
    }
    let (status, text) = answer(stream);
    assert_eq!(status, 200, "{text}");
    assert_eq!(server.status(), Status::Received { bytes: total });
    assert!(notices.load(Ordering::Relaxed) >= 3);

    let video = server.take_video().unwrap();
    assert!(server.take_video().is_none());
    let mut file = fs::File::open(video.path()).unwrap();
    assert_eq!(file.metadata().unwrap().len(), total);
    let mut read = vec![0; BLOCK];
    for n in 0..BLOCKS {
        file.read_exact(&mut read).unwrap();
        assert!(read == block(n), "block {n}");
    }
    drop(file);
    // The address served once: the page and another video are refused.
    assert_eq!(get(&server, &path(&server)), 410);
    assert_eq!(post(&server, "abc").0, 410);
    // The video outlives the server, then disappears.
    drop(server);
    assert!(video.path().exists());
    drop(video);
    assert_eq!(count(&folder), 0);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_wrong_token_and_any_other_path_are_refused() {
    let folder = test_folder("token");
    fs::write(folder.join("secret.txt"), "secret").unwrap();
    let server = start(&folder);
    let good = path(&server);
    let mut wrong = good.clone();
    let last = if wrong.pop() == Some('A') { 'B' } else { 'A' };
    wrong.push(last);
    let others = ["/", "/favicon.ico", "/secret.txt", "/../secret.txt", "/%2e%2e/secret.txt", "/etc/passwd"].map(String::from);
    for path in others.into_iter().chain([wrong.clone(), format!("{good}/secret.txt"), format!("{good}/../secret.txt"), good[..good.len() - 1].into()]) {
        let (status, text) = exchange(&server, &format!("GET {path} HTTP/1.1\r\nHost: a\r\n\r\n"));
        assert_eq!(status, 404, "{path}");
        assert!(!text.contains("secret") && !text.contains(&good[1..]), "{path}");
    }
    // Refused on its head alone, whatever size it announces: nothing is reserved nor written.
    for size in ["5000000", "900000000000000", "18446744073709551615"] {
        let (status, _) = exchange_and_close(&server, &format!("POST {wrong} HTTP/1.1\r\nHost: a\r\nContent-Length: {size}\r\n\r\nabc"));
        assert_eq!(status, 404);
    }
    assert_eq!(server.status(), Status::Waiting);
    assert_eq!(count(&folder), 1);
    assert_eq!(exchange(&server, &format!("DELETE {good} HTTP/1.1\r\nHost: a\r\n\r\n")).0, 405);
    drop(server);
    fs::remove_dir_all(folder).unwrap();
}

/// Same as [`exchange`], for a client that stops sending in the middle of its body.
fn exchange_and_close(server: &PhoneServer, request: &str) -> (u16, String) {
    let mut stream = connect(server);
    stream.write_all(request.as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    answer(stream)
}

#[test]
fn a_cut_transfer_leaves_nothing_and_can_be_retried() {
    let folder = test_folder("cut");
    let server = start(&folder);
    let mut stream = connect(&server);
    write!(stream, "POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: 5000000\r\n\r\n", path(&server)).unwrap();
    stream.write_all(&vec![1; 300_000]).unwrap();
    wait("started", || on_disk(&folder) == 300_000);
    // Another phone does not steal a transfer that is going on.
    assert_eq!(post(&server, "abc").0, 409);
    drop(stream);
    wait("failure seen", || server.status() == Status::Failed(Failure::Interrupted));
    assert_eq!(count(&folder), 0);
    assert!(!Failure::Interrupted.message().is_empty());

    assert_eq!(post(&server, "abc").0, 200);
    let video = server.take_video().unwrap();
    assert_eq!(fs::read(video.path()).unwrap(), b"abc");
    drop((video, server));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_silent_phone_is_given_up() {
    let folder = test_folder("silent");
    let server = PhoneServer::start(Settings { silence: Duration::from_millis(150), ..settings(&folder) }, || {}).unwrap();
    let mut stream = connect(&server);
    write!(stream, "POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: 5000\r\n\r\nabc", path(&server)).unwrap();
    wait("given up", || server.status() == Status::Failed(Failure::Interrupted));
    assert_eq!(count(&folder), 0);
    drop((stream, server));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_video_too_large_is_refused_before_anything_is_written() {
    let folder = test_folder("size");
    let server = PhoneServer::start(Settings { max_bytes: 1000, ..settings(&folder) }, || {}).unwrap();
    let request = |size: &str| format!("POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: {size}\r\n\r\nabc", path(&server));
    for size in ["1001", "900000000000000", "18446744073709551615"] {
        assert_eq!(exchange_and_close(&server, &request(size)).0, 413);
        assert_eq!(server.status(), Status::Failed(Failure::TooLarge { limit: 1000 }));
    }
    assert_eq!(count(&folder), 0);
    // A size that is not announced cannot be checked.
    let chunked = format!("POST {} HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n", path(&server));
    assert_eq!(exchange(&server, &chunked).0, 411);
    assert_eq!(post(&server, "").0, 400);
    // Exactly the limit is accepted, and what follows the announced size is ignored.
    let body = "x".repeat(1000);
    let (status, _) = exchange(&server, &format!("POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: 1000\r\n\r\n{body}more", path(&server)));
    assert_eq!(status, 200);
    assert_eq!(fs::metadata(server.take_video().unwrap().path()).unwrap().len(), 1000);
    drop(server);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn stopping_the_server_closes_the_port_and_cuts_a_transfer() {
    // An address of its own: the port must not be reused by another test once it is free.
    let ip = Ipv4Addr::new(127, 0, 0, 77);
    let folder = test_folder("stop");
    let server = PhoneServer::start(Settings { listen: ip, ..settings(&folder) }, || {}).unwrap();
    let port = server.port();
    let mut stream = TcpStream::connect((ip, port)).unwrap();
    write!(stream, "POST {} HTTP/1.1\r\nHost: a\r\nContent-Length: 5000000\r\n\r\nabc", path(&server)).unwrap();
    wait("started", || matches!(server.status(), Status::Receiving { .. }));
    let _idle = TcpStream::connect((ip, port)).unwrap();
    let begin = Instant::now();
    drop(server);
    assert!(begin.elapsed() < Duration::from_secs(2), "{:?}", begin.elapsed());
    assert_eq!(count(&folder), 0);
    // A child process being started by another test holds a copy of the socket for an instant.
    wait("port closed", || TcpStream::connect((ip, port)).is_err());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_video_nobody_took_is_deleted_with_the_server() {
    let folder = test_folder("untaken");
    let server = start(&folder);
    assert_eq!(post(&server, "abc").0, 200);
    assert_eq!(count(&folder), 2);
    drop(server);
    assert_eq!(count(&folder), 0);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_address_expires() {
    let folder = test_folder("expired");
    let server = PhoneServer::start(Settings { lifetime: Duration::ZERO, ..settings(&folder) }, || {}).unwrap();
    assert_eq!(server.status(), Status::Expired);
    assert_eq!(get(&server, &path(&server)), 410);
    assert_eq!(post(&server, "abc").0, 410);
    drop(server);

    let server = PhoneServer::start(Settings { max_bytes: 1, ..settings(&folder) }, || {}).unwrap();
    for _ in 0..MAX_ATTEMPTS {
        assert_eq!(post(&server, "abc").0, 413);
    }
    assert_eq!(post(&server, "a").0, 410);
    assert_eq!(server.status(), Status::Expired);
    drop(server);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_folder_that_cannot_be_written_is_an_error_for_both_sides() {
    let folder = test_folder("blocked");
    let file = folder.join("file");
    fs::write(&file, "").unwrap();
    let server = start(&file.join("videos"));
    assert_eq!(post(&server, "abc").0, 500);
    assert!(matches!(server.status(), Status::Failed(Failure::Storage(_))));
    assert_eq!(get(&server, &path(&server)), 200);
    drop(server);
    fs::remove_dir_all(folder).unwrap();
}

/// A disk with room for a few bytes only.
struct FullDisk(usize);

impl Write for FullDisk {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = data.len().min(self.0);
        self.0 -= n;
        if n == 0 { Err(io::ErrorKind::StorageFull.into()) } else { Ok(n) }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_is_reported() {
    let sent = vec![1; 300_000];
    assert_eq!(copy(&mut sent.as_slice(), &mut FullDisk(100_000), 300_000, |_| true), Err(Failure::DiskFull));
    assert_eq!(Failure::DiskFull.reply(Language::accepted(None)).0, 507);
    // The real thing, given by the system.
    #[cfg(target_os = "linux")]
    {
        let mut full = fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        assert_eq!(copy(&mut sent.as_slice(), &mut full, 300_000, |_| true), Err(Failure::DiskFull));
    }
}

#[test]
fn forbidden_ports_are_refused() {
    for port in FORBIDDEN_PORTS {
        assert!(bind(Ipv4Addr::LOCALHOST, Some(port)).is_err());
        assert!(!USUAL_PORTS.contains(&port));
    }
}

#[test]
fn unreadable_requests_do_not_stop_the_server() {
    let folder = test_folder("garbage");
    let server = start(&folder);
    assert_eq!(exchange(&server, "\r\n\r\n").0, 400);
    assert_eq!(exchange(&server, &format!("GET / HTTP/1.1\r\nHost: {}", "a".repeat(20_000))).0, 400);
    drop(connect(&server));
    assert_eq!(get(&server, &path(&server)), 200);
    drop(server);
    fs::remove_dir_all(folder).unwrap();
}
