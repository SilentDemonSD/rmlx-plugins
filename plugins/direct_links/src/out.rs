//! What a site gives back: one link, a link with headers (WZML-X's `(link, header)`), or a folder's files (its
//! `details` dict).

use rmlx_plugin_api::types::DirectFile;

pub type Files = Vec<DirectFile>;

pub fn link(url: impl Into<String>) -> Files {
    with_headers(url, &[])
}

pub fn with_headers(url: impl Into<String>, headers: &[(&str, &str)]) -> Files {
    vec![DirectFile { url: url.into(), headers: owned(headers), name: None, size: None, path: None }]
}

fn owned(headers: &[(&str, &str)]) -> Vec<(String, String)> {
    headers.iter().map(|(n, v)| ((*n).into(), (*v).into())).collect()
}

/// A folder's files, each downloaded into its `path` with the folder's headers.
#[derive(Debug, Default)]
pub struct Folder {
    files: Files,
    headers: Vec<(String, String)>,
}

impl Folder {
    pub fn new(headers: &[(&str, &str)]) -> Self {
        Self { files: Vec::new(), headers: owned(headers) }
    }

    pub fn add(&mut self, path: &str, name: &str, url: &str, size: Option<u64>) {
        self.files.push(DirectFile {
            url: url.into(),
            headers: self.headers.clone(),
            name: Some(name.into()),
            size,
            path: (!path.is_empty()).then(|| path.into()),
        });
    }

    /// One file goes straight to the downloader with its name, as WZML-X returns `(link, header)` then.
    pub fn finish(mut self) -> Files {
        if let [file] = self.files.as_mut_slice() {
            file.path = None;
        }
        self.files
    }
}
