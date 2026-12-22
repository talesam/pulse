//! Client of the online ranking, the same server the Android game uses.

use std::io::Read;

use gtk::glib;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use soup::prelude::*;

const SERVER: &str = "https://pulse.talesam.org/api";
/// Mirrored by the server. Stops casual requests, not a determined person.
const SIGNATURE_SALT: &str = "pulse-arc-2026";
const TIMEOUT_SECONDS: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Board {
    Weekly,
    AllTime,
}

#[derive(Deserialize)]
pub struct Entry {
    pub rank: u32,
    pub handle: String,
    pub score: u32,
    pub phase: u32,
    pub streak: u32,
}

#[derive(Deserialize)]
pub struct Standing {
    pub rank: u32,
    pub score: u32,
}

#[derive(Deserialize)]
struct Top {
    top: Vec<Entry>,
}

#[derive(Deserialize)]
struct Me {
    weekly: Option<Standing>,
    alltime: Option<Standing>,
}

pub enum Error {
    Taken,
    Unknown,
    Unreachable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Taken => formatter.write_str("the handle is taken"),
            Self::Unknown => formatter.write_str("the server does not know the handle"),
            Self::Unreachable(reason) => formatter.write_str(reason),
        }
    }
}

pub struct RankingApi {
    session: soup::Session,
    server: String,
}

impl RankingApi {
    pub fn new() -> Self {
        Self {
            session: soup::Session::builder()
                .timeout(TIMEOUT_SECONDS)
                .user_agent(concat!("pulse-game/", env!("CARGO_PKG_VERSION")))
                .build(),
            server: std::env::var("PULSE_RANKING_URL").unwrap_or_else(|_| SERVER.into()),
        }
    }

    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<glib::Bytes, Error> {
        let unreachable = |error: &dyn std::fmt::Display| Error::Unreachable(error.to_string());
        let message = soup::Message::new(method, &format!("{}{path}", self.server))
            .map_err(|error| unreachable(&error))?;
        if let Some(body) = body {
            let bytes = glib::Bytes::from_owned(body.to_string().into_bytes());
            message.set_request_body_from_bytes(Some("application/json"), Some(&bytes));
        }
        let reply = self
            .session
            .send_and_read_future(&message, glib::Priority::DEFAULT)
            .await
            .map_err(|error| unreachable(&error))?;
        match message.status_code() {
            200 => Ok(reply),
            404 => Err(Error::Unknown),
            409 => Err(Error::Taken),
            code => Err(Error::Unreachable(format!("HTTP {code}"))),
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let reply = self.request("GET", path, None).await?;
        serde_json::from_slice(&reply).map_err(|error| Error::Unreachable(error.to_string()))
    }

    pub async fn register(&self, handle: &str, token: &str) -> Result<(), Error> {
        let body = json!({"handle": handle, "token": token});
        self.request("POST", "/register", Some(body)).await?;
        Ok(())
    }

    /// A handle the server no longer knows counts as removed.
    pub async fn unregister(&self, handle: &str, token: &str) -> Result<(), Error> {
        let body = json!({"handle": handle, "token": token});
        match self.request("POST", "/unregister", Some(body)).await {
            Ok(_) | Err(Error::Unknown) => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub async fn submit(
        &self,
        handle: &str,
        token: &str,
        score: u32,
        phase: u32,
        streak: u32,
    ) -> Result<(), Error> {
        let body = json!({
            "handle": handle,
            "token": token,
            "score": score,
            "phase": phase,
            "streak": streak,
            "sig": signature(handle, score, phase),
        });
        self.request("POST", "/score", Some(body)).await?;
        Ok(())
    }

    pub async fn top(&self, board: Board) -> Result<Vec<Entry>, Error> {
        let name = match board {
            Board::Weekly => "weekly",
            Board::AllTime => "alltime",
        };
        let reply: Top = self.get(&format!("/top?board={name}&limit=22")).await?;
        Ok(reply.top)
    }

    pub async fn standing(&self, handle: &str, board: Board) -> Result<Option<Standing>, Error> {
        let reply: Me = self.get(&format!("/me?handle={handle}")).await?;
        Ok(match board {
            Board::Weekly => reply.weekly,
            Board::AllTime => reply.alltime,
        })
    }
}

fn signature(handle: &str, score: u32, phase: u32) -> String {
    let text = format!("{handle}:{score}:{phase}:{SIGNATURE_SALT}");
    glib::compute_checksum_for_string(glib::ChecksumType::Sha256, &text)
        .expect("SHA-256 is always available")
        .into()
}

pub fn new_token() -> std::io::Result<String> {
    let mut bytes = [0_u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_as_the_server_checks() {
        // sha256sum of "ana_01:42:2:pulse-arc-2026".
        assert_eq!(
            signature("ana_01", 42, 2),
            "f56f9b1f5c44cfd246874ae88ef0d8f57492c93fe3151135a9e2d12bc64ee148"
        );
    }
}
