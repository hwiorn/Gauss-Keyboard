use super::Desktop;
use crate::language::LanguageEngine;
use gpui::Context;
use std::{
    env, fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Stamp(u64, u64, u64, i64, i64);
fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(Some(Stamp(
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
        ))),
        Ok(_) => Err(io::ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn path(id: &str) -> Option<PathBuf> {
    crate::locale::lookup(id)?;
    let root = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/share"))
        })?;
    Some(root.join("gauss/dictionaries").join(format!("{id}.json")))
}
pub(super) fn watch(cx: &mut Context<Desktop>) {
    cx.spawn(async move |this, cx| {
        let mut seen = None;
        let mut wait = 1;
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let Ok((id, epoch, sleeping)) = this.update(cx, |s, _| {
                (
                    s.session.language().to_owned(),
                    s.session.dictionary_epoch(),
                    s.session.locked() || s.session.power_saver() && !s.session.active(),
                )
            }) else {
                break;
            };
            wait = if sleeping { 5000 } else { 1500 };
            if sleeping {
                continue;
            }
            let Some(file) = path(&id) else { continue };
            let language = id.clone();
            let previous = seen.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let start = stamp(&file)?;
                    if previous == Some((language.clone(), start)) {
                        return Ok(None);
                    }
                    let engine = LanguageEngine::for_locale(&language)?;
                    if stamp(&file)? != start {
                        return Ok(None);
                    }
                    Ok::<_, io::Error>(Some((start, engine)))
                })
                .await;
            match result {
                Ok(None) => (),
                Ok(Some((version, engine))) => {
                    let Ok(accepted) = this.update(cx, |s, cx| {
                        if s.session.locked()
                            || s.session.install_dictionary_at(&id, epoch, engine).is_err()
                        {
                            return false;
                        }
                        s.keyboard.suggestions = s.session.candidates();
                        cx.notify();
                        true
                    }) else {
                        break;
                    };
                    seen = accepted.then_some((id, version));
                }
                Err(_) => {
                    wait = 10000;
                    if this
                        .update(cx, |s, cx| {
                            if s.session.dictionary_epoch() == epoch
                                && s.session.language() == id
                                && !s.session.locked()
                            {
                                s.status = "Dictionary unavailable · Kept last version".into();
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    })
    .detach();
}
#[cfg(test)]
mod tests {
    #[test]
    fn same_size_replacement_and_removal() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("en.json");
        let q = dir.path().join("tmp");
        assert_eq!(super::stamp(&p).unwrap(), None);
        std::fs::write(&p, "abcd").unwrap();
        let a = super::stamp(&p).unwrap();
        std::fs::write(&q, "efgh").unwrap();
        std::fs::rename(q, &p).unwrap();
        let b = super::stamp(&p).unwrap();
        assert_ne!(a, b);
        assert_eq!(b, super::stamp(&p).unwrap());
        std::fs::remove_file(&p).unwrap();
        assert_eq!(super::stamp(&p).unwrap(), None);
    }
}
