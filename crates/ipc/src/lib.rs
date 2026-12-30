//! Versioned request envelope shared by the desktop app and CLI.
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;
#[derive(Debug, Serialize, Deserialize)]
pub struct Request { pub version: u16, pub command: String, pub payload: serde_json::Value }
#[derive(Debug, Serialize, Deserialize)]
pub struct Response { pub version: u16, pub ok: bool, pub message: String }
