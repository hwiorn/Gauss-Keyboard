use super::{LanguageEngine, Session};
use std::{env, io, path::PathBuf, sync::mpsc, thread};

pub(super) struct Writer {
    queue: Option<mpsc::SyncSender<(String, bool)>>,
    join: Option<thread::JoinHandle<()>>,
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.queue.take();
        if self
            .join
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            eprintln!("Gauss personal dictionary writer stopped unexpectedly");
        }
    }
}

impl Session {
    pub fn enable_personal(&mut self) -> Result<(), String> {
        let home = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".local/share"))
            })
            .ok_or("No absolute user data directory")?;
        self.enable_personal_at(home.join("gauss/personal.json"))
    }

    pub(super) fn enable_personal_at(&mut self, path: PathBuf) -> Result<(), String> {
        if self.writer.is_some() {
            return Err("Personal storage already open".into());
        }
        let base = path;
        let path = if self.language() == "en" {
            base.clone()
        } else {
            base.with_file_name(format!("personal-{}.json", self.language()))
        };
        match self.language.load_personal(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("Cannot load personal dictionary: {e}")),
        }
        let mut model = LanguageEngine::empty();
        match model.load_personal(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("Cannot open personal dictionary: {e}")),
        }
        let (tx, rx) = mpsc::sync_channel::<(String, bool)>(64);
        let handle = thread::Builder::new()
            .name("gauss-personal".into())
            .spawn(move || {
                while let Ok((word, reject)) = rx.recv() {
                    if reject {
                        model.reject(&word);
                    } else {
                        model.learn(&word, false);
                    }
                    if let Err(e) = model.save_personal(&path) {
                        eprintln!("Could not save personal dictionary: {e}");
                        if e.kind() == io::ErrorKind::WouldBlock {
                            while rx.try_recv().is_ok() {}
                            if let Err(error) = model.load_personal(&path) {
                                eprintln!("Cannot resync personal dictionary: {error}");
                                break;
                            }
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        self.personal_path = Some(base);
        self.writer = Some(Writer {
            queue: Some(tx),
            join: Some(handle),
        });
        Ok(())
    }

    pub(super) fn record(&mut self, word: &str, reject: bool) {
        if self.restricted()
            || self.profile.coding
            || word.is_empty()
            || word.len() > 256
            || word.chars().any(char::is_whitespace)
        {
            return;
        }
        if self.power_saver() {
            if self.deferred.len() == 32 {
                self.deferred.pop_front();
            }
            self.deferred.push_back((word.to_owned(), reject));
            return;
        }
        if reject {
            self.language.reject(word);
        } else {
            self.language.learn(word, false);
        }
        if let Some(queue) = self.writer.as_ref().and_then(|w| w.queue.as_ref()) {
            if queue.try_send((word.to_owned(), reject)).is_err() {
                eprintln!("Personal dictionary unavailable; update kept in memory only");
            }
        }
    }
}
