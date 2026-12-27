use crate::download::receive;
use crate::error::UpdateError;
use crate::release::{MAX_DESCRIPTION_BYTES, Release, ReleaseFile};
use ed25519_dalek::VerifyingKey;
use semver::Version;
use serde_json::Value;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body, http::Response};

pub const DESCRIPTION_NAME: &str = "release.json";
pub const SIGNATURE_NAME: &str = "release.sig";

const GITHUB: &str = "https://api.github.com";
const THIS_COMPUTER: &str = "http://127.0.0.1:";
const USER_AGENT: &str = "sanat";
const LIST_TYPE: &str = "application/vnd.github+json";
const FILE_TYPE: &str = "application/octet-stream";
const MAX_LIST_BYTES: usize = 4 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(30);

pub struct Source {
    agent: Agent,
    address: String,
    repository: String,
    access_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub file: ReleaseFile,
    address: String,
}

impl Source {
    pub fn on_github(repository: &str, access_key: Option<&str>) -> Self {
        Self::at(GITHUB, repository, access_key)
    }

    pub fn at(address: &str, repository: &str, access_key: Option<&str>) -> Self {
        let access_key = access_key.map(str::trim).filter(|key| !key.is_empty());
        Self {
            agent: agent(!address.starts_with(THIS_COMPUTER)),
            address: address.to_owned(),
            repository: repository.to_owned(),
            access_key: access_key.map(str::to_owned),
        }
    }

    pub fn newer_than(
        &self,
        running: &Version,
        system: &str,
        trusted: &VerifyingKey,
    ) -> Result<Option<Offer>, UpdateError> {
        let newest = format!("{}/repos/{}/releases/latest", self.address, self.repository);
        let list = read(self.get(&newest, LIST_TYPE)?, MAX_LIST_BYTES)?;
        let list: Value = serde_json::from_slice(&list).map_err(|_| UpdateError::Unreadable)?;
        let load = |name| {
            let file = self.get(&self.address_of(&list, name)?, FILE_TYPE)?;
            read(file, MAX_DESCRIPTION_BYTES)
        };
        let release = Release::read(&load(DESCRIPTION_NAME)?, &load(SIGNATURE_NAME)?, trusted)?;
        if !release.is_newer_than(running) {
            return Ok(None);
        }
        let file = release.file_for(system)?.clone();
        Ok(Some(Offer {
            address: self.address_of(&list, &file.name)?,
            version: release.version,
            file,
        }))
    }

    pub fn fetch(
        &self,
        offer: &Offer,
        to: &Path,
        progress: impl FnMut(u64) -> ControlFlow<()>,
    ) -> Result<(), UpdateError> {
        let body = self.get(&offer.address, FILE_TYPE)?.into_body();
        let everything = body.into_with_config().limit(u64::MAX).reader();
        receive(everything, &offer.file, to, progress)
    }

    fn address_of(&self, list: &Value, name: &str) -> Result<String, UpdateError> {
        let files = list.get("assets").and_then(Value::as_array);
        let file = files
            .into_iter()
            .flatten()
            .find(|file| file.get("name").and_then(Value::as_str) == Some(name));
        let address = file.and_then(|file| file.get("url")?.as_str());
        let own = format!("{}/", self.address);
        address
            .filter(|address| address.starts_with(&own))
            .map(str::to_owned)
            .ok_or(UpdateError::Unreadable)
    }

    fn get(&self, address: &str, wanted: &str) -> Result<Response<Body>, UpdateError> {
        let mut request = self.agent.get(address).header("Accept", wanted);
        if let Some(key) = &self.access_key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        request.call().map_err(|error| match error {
            ureq::Error::StatusCode(401) | ureq::Error::Http(_) => UpdateError::WrongKey,
            ureq::Error::StatusCode(404) => UpdateError::NothingToSee,
            ureq::Error::StatusCode(403 | 429) => UpdateError::Refused,
            error => UpdateError::Network(Box::new(error)),
        })
    }
}

fn agent(is_encrypted: bool) -> Agent {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let encryption = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    Agent::config_builder()
        .https_only(is_encrypted)
        .tls_config(encryption)
        .user_agent(USER_AGENT)
        .timeout_resolve(Some(PATIENCE))
        .timeout_connect(Some(PATIENCE))
        .timeout_recv_response(Some(PATIENCE))
        .timeout_per_read(Some(PATIENCE))
        .build()
        .new_agent()
}

fn read(response: Response<Body>, longest: usize) -> Result<Vec<u8>, UpdateError> {
    let body = response.into_body().into_with_config();
    body.limit(longest as u64)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => UpdateError::Unreadable,
            error => UpdateError::Network(Box::new(error)),
        })
}
