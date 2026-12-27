#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use sanat_update::{
    DESCRIPTION_NAME, Offer, Release, ReleaseFile, SIGNATURE_NAME, SigningKey, Source, UpdateError,
    sign,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

const PROGRAM: &[u8] = b"the new program";
const PROGRAM_NAME: &str = "sanat-linux";
const SYSTEM: &str = "linux-x86_64";
const LATEST: &str = "/repos/us/releases/releases/latest";
const ACCESS_KEY: &str = "a-key";

#[derive(Clone)]
enum Answer {
    Content(Vec<u8>),
    CutOff(Vec<u8>),
    Status(u16),
    Elsewhere(String),
}

#[derive(Clone, Default)]
struct Server {
    address: String,
    answers: Arc<Mutex<BTreeMap<String, Answer>>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            ..Self::default()
        };
        let answering = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                answering.answer(stream.unwrap());
            }
        });
        server
    }

    fn set(&self, path: &str, answer: Answer) {
        self.answers.lock().unwrap().insert(path.to_owned(), answer);
    }

    fn answer(&self, mut stream: TcpStream) {
        let lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let request: Vec<String> = lines
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .collect();
        let Some(path) = request.first().and_then(|line| line.split(' ').nth(1)) else {
            return;
        };
        let answer = self.answers.lock().unwrap().get(path).cloned();
        self.requests.lock().unwrap().push(request.join("\n"));
        let (status, more, length, content) = match answer.unwrap_or(Answer::Status(404)) {
            Answer::Content(content) => (200, String::new(), content.len(), content),
            Answer::CutOff(content) => (200, String::new(), content.len() + 5, content),
            Answer::Status(status) => (status, String::new(), 0, Vec::new()),
            Answer::Elsewhere(place) => (302, format!("Location: {place}\r\n"), 0, Vec::new()),
        };
        let head = format!(
            "HTTP/1.1 {status} Answer\r\n{more}Content-Length: {length}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).ok();
        stream.write_all(&content).ok();
    }

    fn seen(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    fn publish(&self, version: &str) {
        let file = ReleaseFile {
            name: PROGRAM_NAME.to_owned(),
            size: PROGRAM.len() as u64,
            hash: Sha256::digest(PROGRAM).into(),
        };
        let release = Release {
            version: version.parse().unwrap(),
            files: [(SYSTEM.to_owned(), file)].into(),
        };
        let description = release.write().into_bytes();
        let signature = sign(&description, &key()).to_bytes().to_vec();
        self.set("/file/1", Answer::Content(description));
        self.set("/file/2", Answer::Content(signature));
        self.set("/file/3", Answer::Content(PROGRAM.to_vec()));
        self.list(&self.address);
    }

    fn list(&self, address: &str) {
        let names = [DESCRIPTION_NAME, SIGNATURE_NAME, PROGRAM_NAME];
        let files: Vec<_> = (1..)
            .zip(names)
            .map(|(number, name)| json!({"name": name, "url": format!("{address}/file/{number}")}))
            .collect();
        let list = json!({"assets": files}).to_string().into_bytes();
        self.set(LATEST, Answer::Content(list));
    }

    fn source(&self, access_key: Option<&str>) -> Source {
        Source::at(&self.address, "us/releases", access_key)
    }

    fn offer(&self) -> Result<Option<Offer>, UpdateError> {
        look(&self.source(None))
    }
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&[1; 32])
}

fn look(source: &Source) -> Result<Option<Offer>, UpdateError> {
    let running = "0.1.0".parse().unwrap();
    source.newer_than(&running, SYSTEM, &key().verifying_key())
}

fn target(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("sanat-source-{}-{name}", std::process::id()))
}

fn go_on(_: u64) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

#[test]
fn a_newer_release_is_found_and_fetched() {
    let server = Server::start();
    server.publish("0.2.0");
    let source = server.source(None);
    let offer = look(&source).unwrap().unwrap();
    assert_eq!(offer.version.to_string(), "0.2.0");
    let target = target("fetched");
    source.fetch(&offer, &target, go_on).unwrap();
    assert_eq!(fs::read(&target).unwrap(), PROGRAM);
    fs::remove_file(&target).unwrap();
    let requests = server.seen().join("\n").to_lowercase();
    assert!(!requests.contains("authorization"));
}

#[test]
fn the_running_or_an_older_version_is_no_offer() {
    let server = Server::start();
    for version in ["0.1.0", "0.0.9"] {
        server.publish(version);
        assert_eq!(server.offer().unwrap(), None);
    }
}

#[test]
fn the_access_key_goes_to_the_source_and_nowhere_else() {
    let server = Server::start();
    let storage = Server::start();
    server.publish("0.2.0");
    storage.set("/stored", Answer::Content(PROGRAM.to_vec()));
    let stored = format!("{}/stored", storage.address);
    server.set("/file/3", Answer::Elsewhere(stored));
    let source = server.source(Some(" a-key\n"));
    let offer = look(&source).unwrap().unwrap();
    let target = target("stored");
    source.fetch(&offer, &target, go_on).unwrap();
    fs::remove_file(&target).unwrap();
    let sent = format!("authorization: bearer {ACCESS_KEY}");
    assert_eq!(server.seen().len(), 4);
    for request in server.seen() {
        assert!(request.to_lowercase().contains(&sent), "{request}");
    }
    assert_eq!(storage.seen().len(), 1);
    assert!(!storage.seen()[0].contains(ACCESS_KEY));
}

#[test]
fn files_listed_at_another_address_are_never_asked_for() {
    let server = Server::start();
    let other = Server::start();
    server.publish("0.2.0");
    server.list(&other.address);
    let offer = look(&server.source(Some(ACCESS_KEY)));
    assert!(matches!(offer, Err(UpdateError::Unreadable)));
    assert!(other.seen().is_empty());
}

#[test]
fn every_refusal_has_its_own_error() {
    let server = Server::start();
    assert!(matches!(server.offer(), Err(UpdateError::NothingToSee)));
    server.set(LATEST, Answer::Status(401));
    assert!(matches!(server.offer(), Err(UpdateError::WrongKey)));
    for status in [403, 429] {
        server.set(LATEST, Answer::Status(status));
        assert!(matches!(server.offer(), Err(UpdateError::Refused)));
    }
    server.set(LATEST, Answer::Status(500));
    assert!(matches!(server.offer(), Err(UpdateError::Network(_))));
    let impossible = look(&server.source(Some("two\nlines")));
    assert!(matches!(impossible, Err(UpdateError::WrongKey)));
}

#[test]
fn bad_answers_are_refused() {
    let server = Server::start();
    server.set(LATEST, Answer::Content(b"<html>".to_vec()));
    assert!(matches!(server.offer(), Err(UpdateError::Unreadable)));
    server.publish("0.2.0");
    server.set("/file/2", Answer::Content(vec![0; 64]));
    assert!(matches!(server.offer(), Err(UpdateError::NotSigned)));
    server.publish("0.2.0");
    server.set("/file/1", Answer::Content(vec![b' '; 1 << 20]));
    assert!(matches!(server.offer(), Err(UpdateError::Unreadable)));
}

#[test]
fn an_unfinished_download_leaves_nothing_behind() {
    let server = Server::start();
    server.publish("0.2.0");
    let source = server.source(None);
    let offer = look(&source).unwrap().unwrap();
    let target = target("unfinished");
    let stopped = source.fetch(&offer, &target, |_| ControlFlow::Break(()));
    assert!(matches!(stopped, Err(UpdateError::Stopped)));
    assert!(!target.exists());
    server.set("/file/3", Answer::CutOff(PROGRAM[..5].to_vec()));
    let cut_off = source.fetch(&offer, &target, go_on);
    assert!(
        matches!(cut_off, Err(UpdateError::Download(_))),
        "{cut_off:?}"
    );
    assert!(!target.exists());
}

#[test]
fn only_encrypted_connections_leave_this_computer() {
    let source = Source::at("http://example.invalid", "us/releases", None);
    let Err(UpdateError::Network(error)) = look(&source) else {
        panic!("an unencrypted connection was tried");
    };
    assert!(matches!(*error, ureq::Error::RequireHttpsOnly(_)));
}
