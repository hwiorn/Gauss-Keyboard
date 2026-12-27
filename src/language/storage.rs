use super::{bad_pack, valid, LanguageEngine, PACK_LIMIT};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

pub(super) type Transitions = BTreeMap<String, BTreeMap<String, u32>>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Counts {
    pub words: BTreeMap<String, u32>,
    pub bigrams: Transitions,
    pub rejected: BTreeSet<String>,
}
impl Counts {
    pub fn record(&mut self, text: &str) {
        let mut previous = None;
        for token in text.split_whitespace() {
            let word = token.to_lowercase();
            if !valid(&word) || (self.words.len() >= 8192 && !self.words.contains_key(&word)) {
                previous = None;
                continue;
            }
            let freq = self.words.entry(word.clone()).or_default();
            *freq = freq.saturating_add(1);
            if let Some(prev) = previous {
                let next = self.bigrams.entry(prev).or_default();
                if next.len() < 16 || next.contains_key(&word) {
                    let weight = next.entry(word.clone()).or_default();
                    *weight = weight.saturating_add(1);
                }
            }
            previous = Some(word);
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersonalFile<T> {
    gauss_personal_v1: T,
}

fn safe_path(path: &Path) -> io::Result<PathBuf> {
    if path.file_name().is_none() || path.components().any(|x| matches!(x, Component::ParentDir)) {
        return Err(bad_pack());
    }
    let mut candidate = PathBuf::new();
    for component in path.components() {
        candidate.push(component);
        match candidate.symlink_metadata() {
            Ok(meta) if meta.file_type().is_symlink() => return Err(bad_pack()),
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    Ok(path.to_owned())
}

pub(super) fn open_file(path: &Path) -> io::Result<File> {
    let path = safe_path(path)?;
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > PACK_LIMIT {
        return Err(bad_pack());
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(bad_pack());
    }
    Ok(file)
}

fn read_counts(path: &Path) -> io::Result<Counts> {
    let mut bytes = Vec::new();
    open_file(path)?
        .take(PACK_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > PACK_LIMIT {
        return Err(bad_pack());
    }
    let data = serde_json::from_slice::<PersonalFile<Counts>>(&bytes)
        .map_err(|_| bad_pack())?
        .gauss_personal_v1;
    if data.words.len() > 8192
        || data.rejected.len() > 8192
        || data
            .words
            .iter()
            .any(|(w, n)| !valid(w) || *n == 0 || w.to_lowercase() != *w)
        || data.rejected.iter().any(|w| !valid(w))
        || data.bigrams.iter().any(|(w, next)| {
            !data.words.contains_key(w)
                || next.len() > 16
                || next
                    .iter()
                    .any(|(other, n)| !data.words.contains_key(other) || *n == 0)
        })
    {
        return Err(bad_pack());
    }
    Ok(data)
}

impl LanguageEngine {
    /// Restore counts atomically; private input never enters this file.
    pub fn load_personal(&mut self, path: &Path) -> io::Result<()> {
        let counts = read_counts(path)?;
        self.words.retain(|_, entry| entry.frequency > 0);
        for word in counts.words.keys() {
            if !self.words.contains_key(word) {
                self.add(word, 0, None);
            }
        }
        self.personal = counts;
        Ok(())
    }

    /// Destination must be a dedicated file inside a trusted user-owned directory.
    pub fn save_personal(&self, path: &Path) -> io::Result<()> {
        let path = safe_path(path)?;
        match read_counts(&path) {
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let data = serde_json::to_vec(&PersonalFile {
            gauss_personal_v1: &self.personal,
        })
        .map_err(io::Error::other)?;
        if data.len() as u64 > PACK_LIMIT {
            return Err(bad_pack());
        }
        let parent = path.parent().ok_or_else(bad_pack)?;
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        }
        let scratch = parent.join(format!(".gauss-language-{}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut out = options.open(&scratch)?;
        let result = out
            .write_all(&data)
            .and_then(|_| out.sync_all())
            .and_then(|_| fs::rename(&scratch, &path));
        if result.is_err() {
            fs::remove_file(&scratch)?;
        }
        result
    }
}
