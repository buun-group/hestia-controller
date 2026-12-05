//! Settings, Remote access, on the daemon's machine: the gateway link and paired computers, a pairing code, unpairing,
//! and setting the gateway up or turning it off from here.

use gpui::{AppContext, Context};
use hestia_proto::gateway::GatewaySetup;

use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

impl Workspace {
    /// Settings: asks the daemon for its gateway link and paired computers.
    pub fn load_gateway(&mut self, cx: &mut Context<Self>) {
        if self.gateway.code_field.is_none() {
            self.gateway.code_field = Some(cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)));
        }
        if self.gateway.setup.is_none() {
            let url = cx.new(|cx| TextInput::new(copy::GATEWAY_URL_PLACEHOLDER, false, cx));
            let token = cx.new(|cx| TextInput::new(copy::GATEWAY_DAEMON_TOKEN_PLACEHOLDER, true, cx));
            let client = cx.new(|cx| TextInput::new(copy::GATEWAY_TOKEN_PLACEHOLDER, true, cx));
            self.gateway.setup = Some((url, token, client));
        }
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let status = cx.background_executor().spawn(async move { api.gateway_status() }).await;
            let _ = this.update(cx, |this, cx| {
                match status {
                    Ok(status) => this.gateway.status = Some(status),
                    Err(error) => this.gateway.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: sets the gateway up with the typed address and tokens. The token fields are emptied either way; the
    /// daemon keeps them sealed and never answers them back.
    pub fn set_up_gateway(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some((url, token, client))) = (self.api.clone(), self.gateway.setup.clone()) else { return };
        let setup = GatewaySetup {
            url: url.read(cx).text().trim().to_owned(),
            token: token.read(cx).text().trim().to_owned(),
            client_token: client.read(cx).text().trim().to_owned(),
        };
        token.update(cx, TextInput::clear);
        client.update(cx, TextInput::clear);
        if setup.url.is_empty() || setup.token.is_empty() {
            self.gateway.error = Some(copy::FILL_ADDRESS_AND_TOKEN.to_owned());
            cx.notify();
            return;
        }
        self.gateway.busy = true;
        self.gateway.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.gateway_set_up(&setup) }).await;
            let _ = this.update(cx, |this, cx| {
                this.gateway.busy = false;
                match done {
                    Ok(()) => url.update(cx, TextInput::clear),
                    Err(error) => this.gateway.error = Some(error.to_string()),
                }
                this.load_gateway(cx);
            });
        })
        .detach();
    }

    /// Settings: turns off a gateway set up here.
    pub fn turn_off_gateway(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.gateway.made = None;
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.gateway_turn_off() }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = done {
                    this.gateway.error = Some(error.to_string());
                }
                this.load_gateway(cx);
            });
        })
        .detach();
    }

    /// Settings: makes a pairing code with the typed reveal code. The field is emptied either way.
    pub fn make_pair_code(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some(field)) = (self.api.clone(), self.gateway.code_field.clone()) else { return };
        let code = field.read(cx).text().to_owned();
        field.update(cx, TextInput::clear);
        if code.is_empty() {
            return;
        }
        self.gateway.busy = true;
        self.gateway.error = None;
        self.gateway.made = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.gateway_pair(&code) }).await;
            let _ = this.update(cx, |this, cx| {
                this.gateway.busy = false;
                match made {
                    Ok(made) => this.gateway.made = Some(made),
                    Err(error) => this.gateway.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Settings: unpairs the computer with key `key`, then reads the list again.
    pub fn unpair_device(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.gateway_unpair(&key) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = done {
                    this.gateway.error = Some(error.to_string());
                }
                this.load_gateway(cx);
            });
        })
        .detach();
    }
}
