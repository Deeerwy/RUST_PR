use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use aes_gcm::{
    aead::{Aead, KeyInit},  // ← УБРАТЬ OsRng
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use base64::{Engine as _, engine::general_purpose};  // ← ОБНОВЛЕННЫЙ импорт base64

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageType {
    Text,
    File,
    Command,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub from: String,
    pub to: Option<String>,
    pub content: String,
    pub timestamp: i64,
    pub message_type: MessageType,
    pub encrypted: bool,
}

impl ChatMessage {
    pub fn format_time(&self) -> String {
        let datetime: DateTime<Utc> = DateTime::from_timestamp(self.timestamp, 0)
            .unwrap_or_else(|| Utc::now());
        datetime.format("%Y-%m-%d %H:%M:%S").to_string()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ClientMessage {
    Login {
        username: String,
        password: String,
    },
    Register {
        username: String,
        password: String,
        email: Option<String>,
    },
    TextMessage {
        content: String,
        recipient: Option<String>,
    },
    File {
        filename: String,
        content: String, // base64 encoded
        recipient: Option<String>,
    },
    Command(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ServerMessage {
    LoginSuccess {
        username: String,
        users: Vec<String>,
        messages: Vec<ChatMessage>,
    },
    RegisterSuccess,
    Message {
        from: String,
        content: String,
        timestamp: i64,
    },
    PrivateMessage {
        from: String,
        to: String,
        content: String,
        timestamp: i64,
    },
    UserJoined(String),
    UserLeft(String),
    UsersList(Vec<String>),
    Error(String),
    SystemMessage(String),
}

pub struct Encryption {
    key: Aes256Gcm,
}

impl Encryption {
    pub fn new(key: &[u8]) -> Self {
        let key = aes_gcm::Key::<Aes256Gcm>::from_slice(key);
        let cipher = Aes256Gcm::new(key);
        Encryption { key: cipher }
    }
    
    pub fn encrypt(&self, plaintext: &str) -> Result<String, aes_gcm::Error> {
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        
        let ciphertext = self.key.encrypt(Nonce::from_slice(&nonce), plaintext.as_bytes())?;
        
        let mut result = Vec::with_capacity(nonce.len() + ciphertext.len());
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&ciphertext);
        
        // Используем новое API base64
        Ok(general_purpose::STANDARD.encode(result))
    }
    
    pub fn decrypt(&self, ciphertext: &str) -> Result<String, aes_gcm::Error> {
        // Используем новое API base64
        let data = general_purpose::STANDARD.decode(ciphertext).unwrap();
        let (nonce, ciphertext) = data.split_at(12);
        
        let plaintext = self.key.decrypt(Nonce::from_slice(nonce), ciphertext)?;
        
        Ok(String::from_utf8(plaintext).unwrap())
    }
}

pub fn generate_message_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    format!("msg_{:x}", rng.gen::<u64>())
}

impl std::fmt::Display for MessageType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MessageType::Text => write!(f, "text"),
            MessageType::File => write!(f, "file"),
            MessageType::Command => write!(f, "command"),
            MessageType::System => write!(f, "system"),
        }
    }
}