use super::{bad_pack, valid, LanguageEngine, PACK_LIMIT};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

pub(super) type Transitions = BTreeMap<String, BTreeMap<String, u32>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Counts {
    pub words: BTreeMap<String, u32>,
    pub bigrams: Transitions,
    pub rejected: BTreeSet<String>,
}
impl Counts {
    pub fn record(&mut self, text: &str) -> Vec<String> {
        let mut removed = Vec::new();
        let mut previous = None;
        for token in text.split_whitespace() {
            let word = token.to_lowercase();
            if !valid(&word) {
                previous = None;
                continue;
            }
            if self.words.len() >= 8192 && !self.words.contains_key(&word) {
                let mut by_frequency: Vec<_> =
                    self.words.iter().map(|(w, n)| (*n, w.clone())).collect();
                by_frequency.sort_unstable();
                let evicted: BTreeSet<_> =
                    by_frequency.into_iter().take(256).map(|(_, w)| w).collect();
                self.words.retain(|w, _| !evicted.contains(w));
                self.bigrams.retain(|w, row| {
                    row.retain(|key, _| !evicted.contains(key));
                    !row.is_empty() && !evicted.contains(w)
                });
                removed.extend(evicted);
                previous = None;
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
        removed
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersonalFile<T> {
    #[serde(default)]
    revision: u64,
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

fn read_counts(path: &Path) -> io::Result<(Counts, u64)> {
    let mut bytes = Vec::new();
    open_file(path)?
        .take(PACK_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > PACK_LIMIT {
        return Err(bad_pack());
    }
    let file = serde_json::from_slice::<PersonalFile<Counts>>(&bytes).map_err(|_| bad_pack())?;
    let data = file.gauss_personal_v1;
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
    Ok((data, file.revision))
}

impl LanguageEngine {
    fn restore_counts(&mut self, counts: Counts) {
        self.words.retain(|_, entry| entry.frequency > 0);
        for word in counts.words.keys() {
            if !self.words.contains_key(word) {
                self.add(word, 0, None);
            }
        }
        self.personal = counts;
    }

    pub fn load_personal(&mut self, path: &Path) -> io::Result<()> {
        let (counts, revision) = read_counts(path)?;
        self.restore_counts(counts);
        self.snapshot = Some((path.to_owned(), revision));
        Ok(())
    }

    pub fn take_personal_from(&mut self, other: &mut Self) {
        self.restore_counts(std::mem::take(&mut other.personal));
        self.snapshot = other.snapshot.take();
        other.restore_counts(Counts::default());
    }

    pub fn clear_personal(&mut self, path: &Path) -> io::Result<()> {
        self.persist(path, true)?;
        self.restore_counts(Counts::default());
        Ok(())
    }

    pub fn save_personal(&mut self, path: &Path) -> io::Result<()> {
        self.persist(path, false)
    }

    fn persist(&mut self, path: &Path, clear: bool) -> io::Result<()> {
        let path = safe_path(path)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if !parent.exists() {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        }
        // The data inode changes on rename. Serialize writers on its stable
        // directory instead. Readers see only a complete old or new file.
        let directory = File::open(parent)?;
        directory.lock()?;
        let existing = match read_counts(&path) {
            Ok(data) => Some(data),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let version = existing.as_ref().map(|(_, v)| (path.clone(), *v));
        if self.snapshot != version {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "personal dictionary changed; reload required",
            ));
        }
        if !clear && existing.as_ref().is_some_and(|(c, _)| c == &self.personal) {
            return Ok(());
        }
        let revision = version
            .map_or(0, |(_, v)| v)
            .checked_add(1)
            .ok_or_else(bad_pack)?;
        let empty = Counts::default();
        let data = serde_json::to_vec(&PersonalFile {
            revision,
            gauss_personal_v1: if clear { &empty } else { &self.personal },
        })
        .map_err(io::Error::other)?;
        if data.len() as u64 > PACK_LIMIT {
            return Err(bad_pack());
        }
        let mut out = tempfile::NamedTempFile::new_in(parent)?;
        out.write_all(&data)?;
        out.as_file().sync_all()?;
        out.persist(&path).map_err(|e| e.error)?;
        self.snapshot = Some((path, revision));
        directory.sync_all()
    }
}
