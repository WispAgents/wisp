//! The hub's web sockets (Slack's Socket Mode, Discord's gateway): wisp's one client, as a transport sees it.

use std::sync::Arc;

use async_trait::async_trait;
use wisp_channels_api::hub::{NetError, Ws, WsConn, WsFrame};
use wisp_kernel::Ctx;
use wisp_kernel::services::{NetRequest, Socket, SocketMsg};

pub struct KWs(pub Ctx);

#[async_trait]
impl Ws for KWs {
    async fn connect(&self, url: &str) -> std::result::Result<Box<dyn WsConn>, NetError> {
        let net = wisp_kernel::services::net(&self.0).map_err(|e| NetError::Broken(e.message))?;
        let req = NetRequest { url: url.to_owned(), ..NetRequest::default() };
        let s = net.socket(req).await.map_err(|e| NetError::Refused(e.message))?;
        Ok(Box::new(Conn(s)))
    }
}

struct Conn(Arc<dyn Socket>);

#[async_trait]
impl WsConn for Conn {
    async fn recv(&self) -> Option<WsFrame> {
        Some(match self.0.recv().await? {
            SocketMsg::Text(t) => WsFrame::Text(t),
            SocketMsg::Binary(b) => WsFrame::Binary(b),
            SocketMsg::Close(code, why) => WsFrame::Close(code, why),
        })
    }
    async fn send(&self, text: String) -> std::result::Result<(), NetError> {
        self.0.send(SocketMsg::Text(text)).await.map_err(|e| NetError::Broken(e.message))
    }
    async fn close(&self, code: u16) {
        let _ = self.0.send(SocketMsg::Close(code, String::new())).await;
    }
    async fn ping(&self) -> bool {
        self.0.ping().await
    }
}
