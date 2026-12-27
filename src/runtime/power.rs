//! Read-only desktop power status. Never change the machine's power profile.
use super::Session;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Default)]
pub(super) struct Power(Arc<AtomicBool>);

impl Power {
    #[cfg(test)]
    pub(super) fn set(&self, saver: bool) {
        self.0.store(saver, Ordering::Relaxed);
    }
    #[cfg(feature = "gui")]
    pub(super) fn watch(&mut self) -> std::io::Result<()> {
        use std::{thread, time::Duration};
        self.0 = Arc::default();
        let state = Arc::downgrade(&self.0);
        thread::Builder::new()
            .name("gauss-power".into())
            .spawn(move || {
                let mut connection = None;
                while let Some(active) = state.upgrade() {
                    if connection.is_none() {
                        connection = zbus::blocking::connection::Builder::session()
                            .and_then(|builder| {
                                builder.method_timeout(Duration::from_secs(2)).build()
                            })
                            .ok();
                    }
                    let observed = connection.as_ref().and_then(|bus| {
                        zbus::blocking::fdo::PropertiesProxy::builder(bus)
                            .destination("org.freedesktop.portal.Desktop")
                            .ok()?
                            .path("/org/freedesktop/portal/desktop")
                            .ok()?
                            .build()
                            .ok()?
                            .get(
                                "org.freedesktop.portal.PowerProfileMonitor"
                                    .try_into()
                                    .ok()?,
                                "power-saver-enabled",
                            )
                            .ok()?
                            .try_into()
                            .ok()
                    });
                    match observed {
                        Some(saver) => active.store(saver, Ordering::Relaxed),
                        None => connection = None,
                    }
                    drop(active);
                    thread::sleep(Duration::from_secs(if observed.is_some() {
                        15
                    } else {
                        60
                    }));
                }
            })?;
        Ok(())
    }
}

impl Session {
    pub fn power_saver(&self) -> bool {
        self.power.0.load(Ordering::Relaxed)
    }

    pub(super) fn flush_deferred(&mut self) {
        if self.power_saver() {
            return;
        }
        for (word, reject) in std::mem::take(&mut self.deferred) {
            self.record(&word, reject);
        }
    }
}

impl Session {
    pub(super) fn correction_choice(&self) -> Option<&str> {
        if self.restricted()
            || self.power_saver()
            || self.profile.coding
            || !self.profile.autocorrect
        {
            None
        } else {
            self.profile.correction_model.as_deref()
        }
    }

    pub(super) fn refresh_correction(&mut self) {
        self.correction_failed = false;
        let requested = self.correction_choice();
        if requested == self.correction_key.as_ref().map(|k| k.0.as_str())
            && self
                .correction_key
                .as_ref()
                .is_none_or(|k| k.1 == self.language())
        {
            return;
        }
        let code = self.language().to_string();
        let id = requested.map(str::to_string);
        if let Err(error) = self.language.select_correction_model(id.as_deref(), &code) {
            eprintln!("Optional dictionary unavailable, using baseline: {error}");
            self.correction_failed = true;
            self.correction_key = None;
            return;
        }
        self.correction_key = id.map(|name| (name, code));
    }
}
