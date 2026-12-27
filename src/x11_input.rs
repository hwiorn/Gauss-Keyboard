//! XIM for applications that explicitly select Gauss. No global key capture.
use x11rb::{
    connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection,
};
use xim::{
    x11rb::X11rbServer, InputContext, InputStyle, Server, ServerError, ServerHandler,
    UserInputContext, XimConnections,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus(u64);

struct Active {
    wire: InputContext,
    callbacks: bool,
    target: Option<u32>,
    pending: String,
}

impl Active {
    fn retargeted(&self, ic: &InputContext, target: Option<u32>) -> bool {
        self.matches(ic) && (target.is_none() || self.target != target)
    }
    fn matches(&self, ic: &InputContext) -> bool {
        self.wire.client_win() == ic.client_win()
            && self.wire.input_method_id() == ic.input_method_id()
            && self.wire.input_context_id() == ic.input_context_id()
    }
}

#[derive(Default)]
pub struct XimHandler {
    generation: u64,
    active: Option<Active>,
}

impl XimHandler {
    pub fn focus(&self) -> Option<Focus> {
        self.active.as_ref().map(|_| Focus(self.generation))
    }
    pub fn preedit<S: Server>(
        &mut self,
        server: &mut S,
        token: Focus,
        text: &str,
    ) -> Result<bool, ServerError> {
        if self.focus() != Some(token) || text.len() > 4096 || text.contains('\0') {
            return Ok(false);
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(false);
        };
        // PREEDIT_NOTHING leaves composition in the keyboard; returning false
        // would invalidate a live route before its eventual commit.
        if !active.callbacks {
            return Ok(true);
        }
        server.preedit_draw(&mut active.wire, text)?;
        active.pending = text.to_owned();
        Ok(true)
    }
    pub fn commit<S: Server>(
        &mut self,
        server: &mut S,
        token: Focus,
        text: &str,
    ) -> Result<bool, ServerError> {
        if self.focus() != Some(token)
            || text.len() > 4096
            || text.is_empty()
            || text.contains('\0')
        {
            return Ok(false);
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(false);
        };
        if !active.pending.is_empty() {
            server.preedit_draw(&mut active.wire, "")?;
            active.pending.clear();
        }
        server.commit(&active.wire, text)?;
        Ok(true)
    }
    pub fn deactivate<S: Server>(&mut self, server: &mut S) -> Result<(), ServerError> {
        if let Some(mut active) = self.active.take() {
            if !active.pending.is_empty() {
                server.preedit_draw(&mut active.wire, "")?;
            }
        }
        Ok(())
    }
    fn is_current(&self, ic: &InputContext) -> bool {
        self.active.as_ref().is_some_and(|a| a.matches(ic))
    }
}

type Context = UserInputContext<InputStyle>;
impl<S: Server> ServerHandler<S> for XimHandler {
    type InputContextData = InputStyle;
    type InputStyleArray = [InputStyle; 2];
    fn new_ic_data(&mut self, _: &mut S, style: InputStyle) -> Result<InputStyle, ServerError> {
        Ok(style)
    }
    fn input_styles(&self) -> Self::InputStyleArray {
        [
            InputStyle::PREEDIT_CALLBACKS | InputStyle::STATUS_NOTHING,
            InputStyle::PREEDIT_NOTHING | InputStyle::STATUS_NOTHING,
        ]
    }
    fn filter_events(&self) -> u32 {
        0
    }
    fn handle_connect(&mut self, _: &mut S) -> Result<(), ServerError> {
        Ok(())
    }
    fn handle_create_ic(&mut self, s: &mut S, c: &mut Context) -> Result<(), ServerError> {
        s.set_event_mask(&c.ic, 0, 0)
    }
    fn handle_destroy_ic(&mut self, _: &mut S, c: Context) -> Result<(), ServerError> {
        if self.is_current(&c.ic) {
            self.active = None;
        }
        Ok(())
    }
    fn handle_reset_ic(&mut self, s: &mut S, c: &mut Context) -> Result<String, ServerError> {
        if !self.is_current(&c.ic) {
            return Ok(String::new());
        }
        let pending = self
            .active
            .as_ref()
            .map(|a| a.pending.clone())
            .unwrap_or_default();
        self.handle_set_focus(s, c)?;
        Ok(pending)
    }
    fn handle_set_focus(&mut self, s: &mut S, c: &mut Context) -> Result<(), ServerError> {
        self.deactivate(s)?;
        self.generation = self.generation.wrapping_add(1);
        let ic = &c.ic;
        // Retain protocol identifiers, not a borrow into XimConnections.
        self.active = Some(Active {
            wire: InputContext::new(
                ic.client_win(),
                ic.input_method_id(),
                ic.input_context_id(),
                ic.locale().to_owned(),
            ),
            target: ic.app_focus_win().or_else(|| ic.app_win()).map(|w| w.get()),
            callbacks: c.user_data.contains(InputStyle::PREEDIT_CALLBACKS),
            pending: String::new(),
        });
        Ok(())
    }
    fn handle_unset_focus(&mut self, s: &mut S, c: &mut Context) -> Result<(), ServerError> {
        if self.is_current(&c.ic) {
            self.deactivate(s)?;
        }
        Ok(())
    }
    fn handle_set_ic_values(&mut self, s: &mut S, c: &mut Context) -> Result<(), ServerError> {
        let target =
            c.ic.app_focus_win()
                .or_else(|| c.ic.app_win())
                .map(|w| w.get());
        if self
            .active
            .as_ref()
            .is_some_and(|a| a.retargeted(&c.ic, target))
        {
            // SetICValues does not establish focus. Wait for a fresh SetICFocus.
            self.deactivate(s)?;
        }
        Ok(())
    }
    fn handle_forward_event(
        &mut self,
        _: &mut S,
        _: &mut Context,
        _: &S::XEvent,
    ) -> Result<bool, ServerError> {
        Ok(false)
    }
}

use xim::x11rb::HasConnection;
pub struct XimSession {
    server: X11rbServer<RustConnection>,
    clients: XimConnections<InputStyle>,
    handler: XimHandler,
}
fn error(e: impl std::fmt::Display) -> String {
    format!("XIM: {e}")
}
impl XimSession {
    pub fn connect() -> Result<Self, String> {
        let (conn, screen) = RustConnection::connect(None).map_err(error)?;
        let server = X11rbServer::init(conn, screen, "gauss", xim::ALL_LOCALES).map_err(error)?;
        server.conn().flush().map_err(error)?;
        Ok(Self {
            server,
            clients: XimConnections::new(),
            handler: XimHandler::default(),
        })
    }
    pub fn pump(&mut self) -> Result<Option<Focus>, String> {
        while let Some(ev) = self.server.conn().poll_for_event().map_err(error)? {
            self.server
                .filter_event(&ev, &mut self.clients, &mut self.handler)
                .map_err(error)?;
        }
        self.server.conn().flush().map_err(error)?;
        Ok(self.handler.focus())
    }
    fn current(&mut self, token: Focus) -> Result<bool, String> {
        let focus = self
            .server
            .conn()
            .get_input_focus()
            .map_err(error)?
            .reply()
            .map_err(error)?
            .focus;
        Ok(self.pump()? == Some(token)
            && focus > 1
            && self
                .handler
                .active
                .as_ref()
                .is_some_and(|a| a.target == Some(focus)))
    }
    pub fn commit(&mut self, t: Focus, text: &str) -> Result<bool, String> {
        if !self.current(t)? {
            return Ok(false);
        }
        let sent = self
            .handler
            .commit(&mut self.server, t, text)
            .map_err(error)?;
        self.server.conn().flush().map_err(error)?;
        Ok(sent)
    }
    pub fn preedit(&mut self, t: Focus, text: &str) -> Result<bool, String> {
        if !self.current(t)? {
            return Ok(false);
        }
        let sent = self
            .handler
            .preedit(&mut self.server, t, text)
            .map_err(error)?;
        self.server.conn().flush().map_err(error)?;
        Ok(sent)
    }
    pub fn deactivate(&mut self) -> Result<(), String> {
        self.handler.deactivate(&mut self.server).map_err(error)?;
        self.server.conn().flush().map_err(error)
    }
}

#[cfg(test)]
#[test]
fn same_ic_window_change_revokes_only_stale_targets() {
    let ic = InputContext::new(
        55,
        std::num::NonZeroU16::MIN,
        std::num::NonZeroU16::MIN,
        "ko_KR.UTF-8".into(),
    );
    let active = Active {
        wire: ic,
        callbacks: true,
        target: Some(101),
        pending: "한".into(),
    };
    assert!(!active.retargeted(&active.wire, Some(101)));
    assert!(active.retargeted(&active.wire, Some(202)));
    assert!(active.retargeted(&active.wire, None));
}
