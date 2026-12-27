//! Opt-in identity hints, never authorization or application content.
use super::hint::Hint;
use std::sync::{Arc, Mutex};
use zbus::{message::Header, Connection};

pub(super) struct Adapter {
    _connection: zbus::blocking::Connection,
    state: Arc<Mutex<Hint>>,
}

struct Relay(Arc<Mutex<Hint>>);

async fn from_kwin(conn: &Connection, header: &Header<'_>) -> bool {
    let Some(sender) = header.sender() else {
        return false;
    };
    let Ok(proxy) = zbus::fdo::DBusProxy::new(conn).await else {
        return false;
    };
    let Ok(name) = "org.kde.KWin".try_into() else {
        return false;
    };
    proxy
        .get_name_owner(name)
        .await
        .is_ok_and(|owner| owner.as_str() == sender.as_str())
}

#[zbus::interface(name = "org.gauss.Keyboard.Profile")]
impl Relay {
    async fn ticket(
        &self,
        #[zbus(connection)] conn: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> String {
        if !from_kwin(conn, &header).await {
            return String::new();
        }
        self.0.lock().map(|s| s.ticket()).unwrap_or_default()
    }
    async fn publish(
        &self,
        ticket: &str,
        app: &str,
        #[zbus(connection)] conn: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) {
        if !from_kwin(conn, &header).await {
            return;
        }
        if let Ok(mut state) = self.0.lock() {
            state.publish(ticket, app);
        }
    }
}
impl Adapter {
    pub(super) fn open() -> zbus::Result<Self> {
        let state = Arc::new(Mutex::new(Hint::default()));
        let connection = zbus::blocking::connection::Builder::session()?
            .serve_at("/Profile", Relay(state.clone()))?
            .name("org.gauss.Keyboard.Profile")?
            .build()?;
        Ok(Self {
            _connection: connection,
            state,
        })
    }
    pub(super) fn observe(&self, generation: Option<u64>) -> Option<String> {
        self.state.lock().ok()?.observe(generation)
    }
}
