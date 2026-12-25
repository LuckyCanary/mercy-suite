//! Talks to OBS over its WebSocket server (protocol 5), which has to be switched on there once.

use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const PATIENCE: Duration = Duration::from_secs(5);
/// OBS says this while it changes to other scenes.
const NOT_READY: i64 = 207;

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// OBS isn't open, or its server is off.
    Unreachable,
    WrongPassword,
    Refused {
        request: String,
        code: i64,
        why: String,
    },
    Lost(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable => f.write_str("Can't reach OBS"),
            Self::WrongPassword => f.write_str("OBS has another password now. Try again"),
            Self::Refused { request, why, .. } => write!(f, "OBS refused {request}: {why}"),
            Self::Lost(why) => write!(f, "Lost the connection to OBS: {why}"),
        }
    }
}

/// How to reach the OBS on this computer.
#[derive(Clone)]
pub struct Address {
    pub port: u16,
    pub password: String,
    pub is_enabled: bool,
}

impl Address {
    /// From OBS's own settings, so that nobody has to copy a password.
    pub fn of_this_computer() -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("APPDATA")?);
        let file = folder.join("obs-studio/plugin_config/obs-websocket/config.json");
        Self::read(&std::fs::read_to_string(file).ok()?)
    }

    fn read(text: &str) -> Option<Self> {
        let settings: Value = serde_json::from_str(text).ok()?;
        let needs_password = settings["auth_required"].as_bool().unwrap_or(true);
        let password = settings["server_password"].as_str().filter(|_| needs_password);
        Some(Self {
            port: settings["server_port"].as_u64()?.try_into().ok()?,
            password: password.unwrap_or_default().to_owned(),
            is_enabled: settings["server_enabled"].as_bool().unwrap_or(false),
        })
    }
}

fn answer(password: &str, salt: &str, challenge: &str) -> String {
    let hash = |text: String| BASE64_STANDARD.encode(Sha256::digest(text.as_bytes()));
    hash(hash(format!("{password}{salt}")) + challenge)
}

pub struct Obs {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    count: u64,
}

impl Obs {
    pub fn connect(address: &Address) -> Result<Self, Trouble> {
        let url = format!("ws://127.0.0.1:{}", address.port);
        let place = ([127, 0, 0, 1], address.port).into();
        let stream =
            TcpStream::connect_timeout(&place, PATIENCE).map_err(|_| Trouble::Unreachable)?;
        let _ = stream.set_read_timeout(Some(PATIENCE));
        let (socket, _) = tungstenite::client(url, MaybeTlsStream::Plain(stream))
            .map_err(|error| Trouble::Lost(error.to_string()))?;
        let mut obs = Self { socket, count: 0 };
        let hello = obs.read()?;
        let mut identity = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        let lock = &hello["d"]["authentication"];
        if let (Some(salt), Some(challenge)) = (lock["salt"].as_str(), lock["challenge"].as_str()) {
            identity["authentication"] = answer(&address.password, salt, challenge).into();
        }
        obs.write(json!({ "op": 1, "d": identity }))?;
        // It hangs up on a wrong password.
        match obs.read() {
            Ok(reply) if reply["op"] == 2 => Ok(obs),
            _ => Err(Trouble::WrongPassword),
        }
    }

    fn write(&mut self, message: Value) -> Result<(), Trouble> {
        let message = Message::text(message.to_string());
        self.socket.send(message).map_err(|error| Trouble::Lost(error.to_string()))
    }

    fn read(&mut self) -> Result<Value, Trouble> {
        loop {
            match self.socket.read() {
                Ok(Message::Text(text)) => {
                    return serde_json::from_str(&text)
                        .map_err(|error| Trouble::Lost(error.to_string()));
                }
                Ok(Message::Close(_)) => return Err(Trouble::Lost("OBS hung up".to_owned())),
                Ok(_) => {}
                Err(error) => return Err(Trouble::Lost(error.to_string())),
            }
        }
    }

    /// Asks for something and waits for the reply, also while OBS is changing scenes.
    pub fn ask(&mut self, request: &str, data: Value) -> Result<Value, Trouble> {
        for _ in 0..50 {
            match self.ask_once(request, &data) {
                Err(Trouble::Refused { code: NOT_READY, .. }) => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                reply => return reply,
            }
        }
        self.ask_once(request, &data)
    }

    fn ask_once(&mut self, request: &str, data: &Value) -> Result<Value, Trouble> {
        self.count += 1;
        let id = self.count.to_string();
        let body = json!({ "requestType": request, "requestId": id, "requestData": data });
        self.write(json!({ "op": 6, "d": body }))?;
        loop {
            let mut reply = self.read()?;
            if reply["op"] != 7 || reply["d"]["requestId"] != id.as_str() {
                continue;
            }
            let status = &reply["d"]["requestStatus"];
            if status["result"] == true {
                return Ok(reply["d"]["responseData"].take());
            }
            return Err(Trouble::Refused {
                request: request.to_owned(),
                code: status["code"].as_i64().unwrap_or(0),
                why: status["comment"].as_str().unwrap_or("no reason given").to_owned(),
            });
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    /// An OBS that answers with what a function makes of each request, and keeps a list of them.
    pub fn fake(
        password: &'static str,
        mut reply: impl FnMut(&str, &Value) -> Result<Value, i64> + Send + 'static,
    ) -> (Address, JoinHandle<Vec<(String, Value)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            let mut asked = Vec::new();
            let lock = json!({ "salt": "salt", "challenge": "challenge" });
            let hello = json!({ "op": 0, "d": { "rpcVersion": 1, "authentication": lock } });
            socket.send(Message::text(hello.to_string())).unwrap();
            while let Ok(Message::Text(text)) = socket.read() {
                let message: Value = serde_json::from_str(&text).unwrap();
                let body = &message["d"];
                let back = if message["op"] == 1 {
                    if body["authentication"] != answer(password, "salt", "challenge").as_str() {
                        let _ = socket.close(None);
                        break;
                    }
                    json!({ "op": 2, "d": {} })
                } else {
                    let request = body["requestType"].as_str().unwrap().to_owned();
                    let result = reply(&request, &body["requestData"]);
                    asked.push((request, body["requestData"].clone()));
                    let status = match &result {
                        Ok(_) => json!({ "result": true, "code": 100 }),
                        Err(code) => json!({ "result": false, "code": code, "comment": "no" }),
                    };
                    let data = result.unwrap_or_default();
                    let id = &body["requestId"];
                    // Events may come in between.
                    socket.send(Message::text(json!({ "op": 5, "d": {} }).to_string())).unwrap();
                    json!({ "op": 7, "d":
                        { "requestId": id, "requestStatus": status, "responseData": data } })
                };
                socket.send(Message::text(back.to_string())).unwrap();
            }
            asked
        });
        (Address { port, password: password.to_owned(), is_enabled: true }, thread)
    }

    #[test]
    fn the_answer_to_the_challenge_is_as_the_protocol_wants_it() {
        // Worked out with another program, from the protocol's description.
        let expected = "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=";
        let (salt, challenge) = (
            "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
            "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=",
        );
        assert_eq!(answer("supersecretpassword", salt, challenge), expected);
    }

    #[test]
    fn it_waits_until_obs_is_ready_and_tells_refusals() {
        let mut turns = 0;
        let (address, thread) = fake("secret", move |request, _| match request {
            "GetStats" => {
                turns += 1;
                if turns < 3 { Err(NOT_READY) } else { Ok(json!({ "cpuUsage": 1.5 })) }
            }
            _ => Err(600),
        });
        let mut obs = Obs::connect(&address).unwrap();
        assert_eq!(obs.ask("GetStats", json!({})).unwrap()["cpuUsage"], 1.5);
        let trouble = obs.ask("Nothing", json!({})).unwrap_err();
        assert!(matches!(trouble, Trouble::Refused { code: 600, .. }), "{trouble}");
        drop(obs);
        assert_eq!(thread.join().unwrap().len(), 4);
    }

    #[test]
    fn a_wrong_password_and_a_closed_obs_are_told_apart() {
        let (mut address, _thread) = fake("secret", |_, _| Ok(json!({})));
        address.password = "other".to_owned();
        assert_eq!(Obs::connect(&address).err(), Some(Trouble::WrongPassword));
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        address.port = port;
        assert_eq!(Obs::connect(&address).err(), Some(Trouble::Unreachable));
    }

    #[test]
    fn its_settings_are_read() {
        let text = r#"{"auth_required": true, "server_enabled": false,
            "server_password": "abc", "server_port": 4455}"#;
        let address = Address::read(text).unwrap();
        assert!(address.port == 4455 && address.password == "abc" && !address.is_enabled);
        assert!(Address::read("{}").is_none() && Address::read("no").is_none());
    }
}
