use super::{bad, known_locale, parse, Dictionary, Words, MAX};
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
use rustix::fs::RenameFlags;
use rustix::fs::{self as sys, AtFlags, Mode, OFlags};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub locale: String,
    pub count: usize,
    pub sha256: String,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    metadata: Metadata,
    words: Words,
}
impl Record {
    fn make(id: &str, words: Words) -> io::Result<Self> {
        if words.is_empty() || words.len() > 500000 {
            return Err(bad("invalid dictionary size"));
        }
        let mut digest = Sha256::new();
        digest.update(id.as_bytes());
        digest.update([0]);
        for (word, n) in &words {
            if !super::valid_word(word, *n) || super::normalize(id, word) != *word {
                return Err(bad("invalid stored dictionary word"));
            }
            digest.update(word.as_bytes());
            digest.update([0]);
            digest.update(n.to_le_bytes());
        }
        Ok(Self {
            metadata: Metadata {
                locale: id.into(),
                count: words.len(),
                sha256: digest
                    .finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            },
            words,
        })
    }
}

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC)
    .union(OFlags::NOFOLLOW);
fn directory(path: &Path, create: bool) -> io::Result<File> {
    let mut root = File::open(if path.is_absolute() { "/" } else { "." })?;
    for segment in path.components() {
        match segment {
            Component::Normal(name) => {
                if create {
                    match sys::mkdirat(&root, name, Mode::RWXU) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => (),
                        Err(e) => return Err(e.into()),
                    }
                }
                root = sys::openat(&root, name, DIR, Mode::empty())?.into();
            }
            Component::RootDir | Component::CurDir => (),
            _ => return Err(bad("invalid dictionary directory")),
        }
    }
    Ok(root)
}
fn read_file(parent: &File, name: &Path, limit: usize, owned: bool) -> io::Result<Vec<u8>> {
    let file: File = sys::openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?
    .into();
    let attr = file.metadata()?;
    if !attr.is_file()
        || attr.len() > limit as u64
        || (owned && (attr.nlink() != 1 || attr.mode() & 0o077 != 0))
    {
        return Err(bad("invalid dictionary file or permissions"));
    }
    let mut data = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(bad("dictionary too large"));
    }
    Ok(data)
}

pub(super) struct Store {
    dir: File,
    #[cfg(test)]
    root: PathBuf,
}
impl Store {
    pub(super) fn open(path: &Path, create: bool) -> io::Result<Self> {
        let dir = directory(path, create)?;
        if dir.metadata()?.mode() & 0o022 != 0 {
            return Err(bad("unsafe writable dictionary directory"));
        }
        Ok(Self {
            dir,
            #[cfg(test)]
            root: path.to_owned(),
        })
    }
    fn current(create: bool) -> io::Result<Self> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".local/share"))
            })
            .ok_or_else(|| {
                if create {
                    bad("dictionary data directory missing")
                } else {
                    io::Error::new(io::ErrorKind::NotFound, "dictionary data directory missing")
                }
            })?;
        match Self::open(&base.join("gauss/dictionaries"), create) {
            Err(e) if !create && e.kind() == io::ErrorKind::PermissionDenied => {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "dictionary data directory inaccessible",
                ))
            }
            other => other,
        }
    }
    #[cfg(test)]
    pub(super) fn path(&self, id: &str) -> io::Result<PathBuf> {
        known_locale(id)?;
        Ok(self.root.join(format!("{id}.json")))
    }
    pub(super) fn read(&self, id: &str) -> io::Result<(Metadata, Words)> {
        known_locale(id)?;
        let bytes = read_file(&self.dir, Path::new(&format!("{id}.json")), 2 * MAX, true)?;
        let r: Record =
            serde_json::from_slice(&bytes).map_err(|_| bad("invalid stored dictionary"))?;
        let check = Record::make(id, r.words)?;
        if check.metadata != r.metadata {
            return Err(bad("dictionary checksum mismatch"));
        }
        Ok((r.metadata, check.words))
    }
    fn locked(&self) -> io::Result<File> {
        let lock: File = sys::openat(&self.dir, ".", DIR, Mode::empty())?.into();
        lock.lock()?;
        Ok(lock)
    }
    pub(super) fn install(&self, id: &str, path: &Path, merge: bool) -> io::Result<Metadata> {
        self.write(id, path, merge, None)
    }
    fn write(
        &self,
        id: &str,
        path: &Path,
        merge: bool,
        expected: Option<Option<&str>>,
    ) -> io::Result<Metadata> {
        known_locale(id)?;
        let source = directory(path.parent().ok_or_else(|| bad("missing path"))?, false)?;
        let name = path.file_name().ok_or_else(|| bad("missing file name"))?;
        let raw = read_file(&source, Path::new(name), MAX, false)?;
        let mut words = parse(
            id,
            &raw,
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("dic")),
            false,
        )?;
        let _lock = self.locked()?;
        let current = match self.read(id) {
            Ok(r) => Some(r),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if let Some(expected) = expected {
            if expected != current.as_ref().map(|(m, _)| m.sha256.as_str()) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "dictionary changed; refresh before editing",
                ));
            }
        }
        let new = current.is_none();
        if let Some((_, prior)) = current.filter(|_| merge) {
            for (word, count) in prior {
                let n = words.entry(word).or_default();
                *n = (*n).max(count);
            }
        }
        let record = Record::make(id, words)?;
        let bytes = serde_json::to_vec(&record).map_err(io::Error::other)?;
        if bytes.len() > 2 * MAX {
            return Err(bad("dictionary exceeds storage limit"));
        }
        let tmp = format!(".{id}-{}.tmp", std::process::id());
        let mut file: File = sys::openat(
            &self.dir,
            &tmp,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::RUSR | Mode::WUSR,
        )?
        .into();
        let result = (|| -> io::Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
            sys::renameat_with(
                &self.dir,
                &tmp,
                &self.dir,
                format!("{id}.json"),
                if new {
                    RenameFlags::NOREPLACE
                } else {
                    RenameFlags::empty()
                },
            )?;
            #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
            {
                let _ = new;
                sys::renameat(&self.dir, &tmp, &self.dir, format!("{id}.json"))?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            sys::unlinkat(&self.dir, &tmp, AtFlags::empty())?;
            return Err(e);
        }
        self.dir.sync_all()?;
        Ok(record.metadata)
    }
    pub(super) fn remove(&self, id: &str) -> io::Result<()> {
        self.delete(id, None)
    }
    fn delete(&self, id: &str, expected: Option<&str>) -> io::Result<()> {
        known_locale(id)?;
        let _lock = self.locked()?;
        if let Some(hash) = expected {
            if self.read(id)?.0.sha256 != hash {
                return Err(bad("dictionary changed; refresh before deleting"));
            }
        }
        let name = format!("{id}.json");
        let attr = sys::statat(&self.dir, &name, AtFlags::SYMLINK_NOFOLLOW)?;
        if sys::FileType::from_raw_mode(attr.st_mode) != sys::FileType::RegularFile
            || attr.st_nlink != 1
        {
            return Err(bad("unsafe dictionary target"));
        }
        sys::unlinkat(&self.dir, &name, AtFlags::empty())?;
        self.dir.sync_all()
    }
}

pub fn load(id: &str) -> io::Result<Dictionary> {
    known_locale(id)?;
    Ok(Dictionary::build(id, Store::current(false)?.read(id)?.1))
}
pub fn list() -> io::Result<Vec<Metadata>> {
    let s = match Store::current(false) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut results = vec![];
    for l in crate::locale::catalogue() {
        match s.read(l.id) {
            Ok((m, _)) => results.push(m),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(results)
}
pub fn install(locale: &str, source: &Path, merge: bool) -> io::Result<Metadata> {
    Store::current(true)?.install(locale, source, merge)
}
pub fn install_checked(
    locale: &str,
    source: &Path,
    merge: bool,
    expected: Option<&str>,
) -> io::Result<Metadata> {
    Store::current(true)?.write(locale, source, merge, Some(expected))
}
pub fn import_new(locale: &str, source: &Path) -> io::Result<Metadata> {
    install_checked(locale, source, false, None)
}
pub fn remove(locale: &str) -> io::Result<()> {
    Store::current(false)?.remove(locale)
}
pub fn remove_checked(locale: &str, expected: &str) -> io::Result<()> {
    Store::current(false)?.delete(locale, Some(expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, thread};

    #[test]
    fn records_require_canonical_valid_words() {
        for (word, n) in [("ab\ncd", 1), ("foo", 0), ("HELLO", 1), ("a\u{301}", 9)] {
            assert!(Record::make("en", Words::from([(word.to_owned(), n)])).is_err());
        }
    }

    #[test]
    fn racing_creation_and_changed_consent() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("dictionaries"), true).unwrap();
        let path = dir.path().join("source.txt");
        fs::write(&path, "cat\t5").unwrap();
        thread::scope(|sc| {
            let tasks: Vec<_> = (0..6)
                .map(|_| sc.spawn(|| s.write("en", &path, false, Some(None))))
                .collect();
            let mut wins = 0;
            for task in tasks {
                match task.join().unwrap() {
                    Ok(_) => wins += 1,
                    Err(e) => assert_eq!(e.kind(), io::ErrorKind::AlreadyExists),
                }
            }
            assert_eq!(wins, 1);
        });
        let old = s.read("en").unwrap().0;
        fs::write(&path, "cat\t2\ncar").unwrap();
        let new = s.write("en", &path, true, Some(Some(&old.sha256))).unwrap();
        assert!(s.delete("en", Some(&old.sha256)).is_err());
        assert!(s
            .write("en", &path, false, Some(Some(&old.sha256)))
            .is_err());
        let (actual, words) = s.read("en").unwrap();
        assert_eq!(actual, new);
        assert_eq!(words["cat"], 5);
        assert_eq!(words["car"], 1);
        s.delete("en", Some(&new.sha256)).unwrap();
    }

    #[test]
    fn refuses_links_and_unsafe_modes() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("dictionaries"), true).unwrap();
        let source = dir.path().join("source.txt");
        fs::write(&source, "cat").unwrap();
        let target = s.path("en").unwrap();
        symlink(&source, &target).unwrap();
        assert!(s.install("en", &source, false).is_err());
        assert!(s.remove("en").is_err());
        assert!(s.install("ko", &target, false).is_err());
        fs::remove_file(&target).unwrap();
        s.install("en", &source, false).unwrap();
        assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o600);
        fs::hard_link(&target, dir.path().join("link")).unwrap();
        assert!(s.read("en").is_err());
        assert!(s.remove("en").is_err());
    }
}
