//! Fjell Items in Google Cloud Storage with generation-guarded writes.
#![forbid(unsafe_code)]

use fjell_core::{Reader, Store};
use fjell_http_api::Route;
use fjell_types::{Error, Item, Key, Result, check, kind};
use fjell_validation::{same_identity, validate_result};
use http::{Method, Request, Response};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

/// A JSON API store. Supply a trusted transport for storage.googleapis.com.
/// The transport receives relative URIs and must return the original HTTP status.
pub struct Gcs<F> {
    bucket: String,
    path: String,
    route: Route,
    send: F,
}

impl<F: FnMut(Request<Vec<u8>>) -> Result<Response<Vec<u8>>>> Gcs<F> {
    /// Accept a restricted bucket name and dedicated top-level namespace.
    pub fn new(bucket: &str, namespace: &str, route: Route, send: F) -> Result<Self> {
        kind(namespace)?;
        check(
            (3..=63).contains(&bucket.len())
                && bucket
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && !bucket.starts_with('-')
                && !bucket.ends_with('-'),
            "invalid bucket",
        )?;
        Ok(Self {
            bucket: bucket.to_owned(),
            path: format!("fjell/{namespace}"),
            route,
            send,
        })
    }

    pub fn object(&self, key: &Key) -> Result<String> {
        let name = format!("{}{}.json", self.path, self.route.path(key)?);
        check(name.len() <= 1024, "object name too long")?;
        Ok(name)
    }
    fn uri(&self, name: &str) -> String {
        format!("/storage/v1/b/{}/o/{}", self.bucket, encoded(name))
    }
    fn upload(&mut self, item: &Item, generation: u64) -> Result<()> {
        let name = self.object(item.key())?;
        let path = format!(
            "/upload/storage/v1/b/{}/o?uploadType=media&name={}&ifGenerationMatch={generation}",
            self.bucket,
            encoded(&name)
        );
        let response = (self.send)(request(Method::POST, path, item.to_json().into_bytes())?)?;
        match response.status().as_u16() {
            200 | 201 => Ok(()),
            412 if generation == 0 => Err(Error::Duplicate),
            404 | 412 if generation != 0 => Err(Error::Conflict),
            status => Err(Error::Http(status)),
        }
    }
    fn read(&mut self, key: &Key) -> Result<Option<(Item, u64)>> {
        let name = self.object(key)?;
        let url = self.uri(&name);
        let metadata = (self.send)(request(Method::GET, url.clone(), vec![])?)?;
        match metadata.status().as_u16() {
            404 => return Ok(None),
            200 => (),
            status => return Err(Error::Http(status)),
        }
        let object: serde_json::Value = serde_json::from_slice(metadata.body())
            .map_err(|_| Error::Invalid("invalid object metadata"))?;
        check(
            object["bucket"] == self.bucket && object["name"] == name,
            "object metadata mismatch",
        )?;
        let generation = object["generation"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .ok_or(Error::Invalid("invalid generation"))?;
        let response = (self.send)(request(
            Method::GET,
            format!("{url}?alt=media&ifGenerationMatch={generation}"),
            vec![],
        )?)?;
        match response.status().as_u16() {
            200 => (),
            404 | 412 => return Err(Error::Conflict),
            status => return Err(Error::Http(status)),
        }
        let text = std::str::from_utf8(response.body())
            .map_err(|_| Error::Invalid("invalid object bytes"))?;
        let item = Item::from_json(text)?;
        validate_result(key, Some(&item))?;
        Ok(Some((item, generation)))
    }
    fn matched(&mut self, expected: &Item) -> Result<u64> {
        let (current, generation) = self.read(expected.key())?.ok_or(Error::Conflict)?;
        if &current != expected {
            return Err(Error::Conflict);
        }
        Ok(generation)
    }
}
fn encoded(name: &str) -> String {
    const ESCAPE: &percent_encoding::AsciiSet =
        &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_');
    utf8_percent_encode(name, ESCAPE).to_string()
}
fn request(method: Method, path: String, body: Vec<u8>) -> Result<Request<Vec<u8>>> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("Content-Type", "application/json")
        .body(body)
        .map_err(|_| Error::Invalid("invalid storage request"))
}
impl<F: FnMut(Request<Vec<u8>>) -> Result<Response<Vec<u8>>>> Reader for Gcs<F> {
    fn get(&mut self, key: &Key) -> Result<Option<Item>> {
        Ok(self.read(key)?.map(|(item, _)| item))
    }
}
impl<F: FnMut(Request<Vec<u8>>) -> Result<Response<Vec<u8>>>> Store for Gcs<F> {
    fn create(&mut self, item: &Item) -> Result<()> {
        self.upload(item, 0)
    }
    fn replace(&mut self, expected: &Item, next: &Item) -> Result<()> {
        same_identity(expected, next)?;
        let generation = self.matched(expected)?;
        self.upload(next, generation)
    }
    fn remove(&mut self, expected: &Item) -> Result<()> {
        let generation = self.matched(expected)?;
        let url = self.uri(&self.object(expected.key())?);
        let response = (self.send)(request(
            Method::DELETE,
            format!("{url}?ifGenerationMatch={generation}"),
            vec![],
        )?)?;
        match response.status().as_u16() {
            200 | 204 => Ok(()),
            404 | 412 => Err(Error::Conflict),
            status => Err(Error::Http(status)),
        }
    }
}
