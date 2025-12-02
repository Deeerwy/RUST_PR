use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio::net::{TcpListener, TcpStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use shared::*;
use log::{info, error};
use rusqlite::{Connection, params};
use bcrypt::{hash, verify};
use std::time::{SystemTime, UNIX_EPOCH};
use rand::Rng;

type Clients = Arc<RwLock<HashMap<String, ClientConnection>>>;
type Messages = Arc<Mutex<Vec<ChatMessage>>>;

struct ClientConnection {
    username: String,
    stream: Arc<Mutex<TcpStream>>,
    addr: String,
}

struct ChatServer {
    listener: TcpListener,
    clients: Clients,
    messages: Messages,
    db: Arc<Mutex<Connection>>,
}

impl ChatServer {
    async fn new(addr: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let listener = TcpListener::bind(addr).await?;
        let db = init_database()?;
        
        Ok(ChatServer {
            listener,
            clients: Arc::new(RwLock::new(HashMap::new())),
            messages: Arc::new(Mutex::new(Vec::new())),
            db: Arc::new(Mutex::new(db)),
        })
    }
    
    async fn run(&self) -> Result<(), Box<dyn std::error::Error>> {
        info!("Сервер запущен на {}", self.listener.local_addr()?);
        
        loop {
            let (stream, addr) = self.listener.accept().await?;
            info!("Новое подключение: {}", addr);
            
            let clients = self.clients.clone();
            let messages = self.messages.clone();
            let db = self.db.clone();
        }
    }
}

async fn handle_client(
    stream: TcpStream,  // ← УБРАТЬ mut
    addr: std::net::SocketAddr,
    clients: Clients,
    messages: Messages,
    db: Arc<Mutex<Connection>>
) -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer = [0; 4096];
    
    // Создаем Arc<Mutex<TcpStream>> для общего использования
    let stream_arc = Arc::new(Mutex::new(stream));
    let mut username = String::new();  // ← ЭТО НУЖНО
    
    // Фаза аутентификации
    loop {
        // Для чтения берем блокировку
        let mut stream_lock = stream_arc.lock().await;
        let n = stream_lock.read(&mut buffer).await?;
        
        if n == 0 {
            return Ok(());
        }
        
        // Освобождаем блокировку перед обработкой сообщения
        let message_data = buffer[..n].to_vec();
        drop(stream_lock); // Явно освобождаем блокировку
        
        let message: ClientMessage = serde_json::from_slice(&message_data)?;
        
        match message {
            ClientMessage::Login { username: user, password } => {
                let conn = db.lock().await;
                let mut stmt = conn.prepare(
                    "SELECT password FROM users WHERE username = ?1"
                )?;
                
                let mut rows = stmt.query(params![&user])?;
                
                if let Some(row) = rows.next()? {
                    let stored_hash: String = row.get(0)?;
                    if verify(&password, &stored_hash)? {
                        username = user.clone();  // ← ЗДЕСЬ ИСПОЛЬЗУЕТСЯ
                        
                        // Получаем список пользователей
                        let online_users = get_online_users(&clients).await;
                        
                        // Получаем последние сообщения
                        let recent_messages = get_recent_messages(&messages).await;
                        
                        let response = ServerMessage::LoginSuccess {
                            username: user.clone(),
                            users: online_users,
                            messages: recent_messages,
                        };
                        
                        let response_data = serde_json::to_vec(&response)?;
                        let mut stream_for_writing = stream_arc.lock().await;
                        stream_for_writing.write_all(&response_data).await?;
                        
                        // Добавляем клиента в список
                        let client = ClientConnection {
                            username: user.clone(),
                            stream: stream_arc.clone(),
                            addr: addr.to_string(),
                        };
                        
                        clients.write().await.insert(user.clone(), client);
                        
                        // Уведомляем всех о новом пользователе
                        broadcast_user_joined(&clients, &user).await?;
                        break;
                    }
                }
                
                let response = ServerMessage::Error("Неверные учетные данные".to_string());
                let response_data = serde_json::to_vec(&response)?;
                let mut stream_for_writing = stream_arc.lock().await;
                stream_for_writing.write_all(&response_data).await?;
            }
            
            ClientMessage::Register { username: user, password, email } => {
                let hashed = hash(&password, bcrypt::DEFAULT_COST)?;
                let conn = db.lock().await;
                
                match conn.execute(
                    "INSERT INTO users (username, password, email, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        &user, 
                        &hashed, 
                        &email.unwrap_or_default(), 
                        SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs()
                    ]
                ) {
                    Ok(_) => {
                        let response = ServerMessage::RegisterSuccess;
                        let response_data = serde_json::to_vec(&response)?;
                        let mut stream_for_writing = stream_arc.lock().await;
                        stream_for_writing.write_all(&response_data).await?;
                    }
                    Err(e) => {
                        error!("Ошибка регистрации пользователя {}: {}", user, e);
                        let response = ServerMessage::Error("Пользователь уже существует".to_string());
                        let response_data = serde_json::to_vec(&response)?;
                        let mut stream_for_writing = stream_arc.lock().await;
                        stream_for_writing.write_all(&response_data).await?;
                    }
                }
            }
            _ => {}
        }
    }
    
    // Основной цикл обработки сообщений
    loop {
        let mut stream_lock = stream_arc.lock().await;
        let n = stream_lock.read(&mut buffer).await?;
        
        if n == 0 {
            break;
        }
        
        let message_data = buffer[..n].to_vec();
        drop(stream_lock);
        
        let message: ClientMessage = serde_json::from_slice(&message_data)?;
        
        match message {
            ClientMessage::TextMessage { content, recipient } => {
                let chat_message = ChatMessage {
                    id: generate_message_id(),
                    from: username.clone(),
                    to: recipient.clone(),
                    content: content.clone(),
                    timestamp: chrono::Utc::now().timestamp(),
                    message_type: MessageType::Text,
                    encrypted: false,
                };
                
                messages.lock().await.push(chat_message.clone());
                log_message(&db, &chat_message).await?;
                
                if let Some(recipient) = recipient {
                    send_private_message(&clients, &username, &recipient, &content).await?;
                } else {
                    broadcast_message(&clients, &username, &content).await?;
                }
            }
            
            ClientMessage::File { filename, content, recipient } => {
                let chat_message = ChatMessage {
                    id: generate_message_id(),
                    from: username.clone(),
                    to: recipient.clone(),
                    content: format!("Файл: {}", filename),
                    timestamp: chrono::Utc::now().timestamp(),
                    message_type: MessageType::File,
                    encrypted: false,
                };
                
                messages.lock().await.push(chat_message.clone());
                log_message(&db, &chat_message).await?;
                
                handle_file_transfer(&clients, &username, &filename, &content, recipient).await?;
            }
            
            ClientMessage::Command(cmd) => {
                handle_command(&clients, &username, &cmd, stream_arc.clone()).await?;
            }
            
            _ => {}
        }
    }
    
    clients.write().await.remove(&username);
    broadcast_user_left(&clients, &username).await?;
    
    Ok(())
}

// === Вспомогательные функции ===

async fn broadcast_message(
    clients: &Clients,
    from: &str,
    content: &str
) -> Result<(), Box<dyn std::error::Error>> {
    let message = ServerMessage::Message {
        from: from.to_string(),
        content: content.to_string(),
        timestamp: chrono::Utc::now().timestamp(),
    };
    
    let data = serde_json::to_vec(&message)?;
    
    for client in clients.read().await.values() {
        if client.username != from {
            let mut stream = client.stream.lock().await;
            stream.write_all(&data).await?;
        }
    }
    
    Ok(())
}

async fn broadcast_user_joined(
    clients: &Clients,
    username: &str
) -> Result<(), Box<dyn std::error::Error>> {
    let message = ServerMessage::UserJoined(username.to_string());
    let data = serde_json::to_vec(&message)?;
    
    for client in clients.read().await.values() {
        if client.username != username {
            let mut stream = client.stream.lock().await;
            stream.write_all(&data).await?;
        }
    }
    
    let users_list = get_online_users(clients).await;
    let list_message = ServerMessage::UsersList(users_list);
    let list_data = serde_json::to_vec(&list_message)?;
    
    for client in clients.read().await.values() {
        let mut stream = client.stream.lock().await;
        stream.write_all(&list_data).await?;
    }
    
    Ok(())
}

async fn broadcast_user_left(
    clients: &Clients,
    username: &str
) -> Result<(), Box<dyn std::error::Error>> {
    let message = ServerMessage::UserLeft(username.to_string());
    let data = serde_json::to_vec(&message)?;
    
    for client in clients.read().await.values() {
        let mut stream = client.stream.lock().await;
        stream.write_all(&data).await?;
    }
    
    let users_list = get_online_users(clients).await;
    let list_message = ServerMessage::UsersList(users_list);
    let list_data = serde_json::to_vec(&list_message)?;
    
    for client in clients.read().await.values() {
        let mut stream = client.stream.lock().await;
        stream.write_all(&list_data).await?;
    }
    
    Ok(())
}

async fn send_private_message(
    clients: &Clients,
    from: &str,
    to: &str,
    content: &str
) -> Result<(), Box<dyn std::error::Error>> {
    let message = ServerMessage::PrivateMessage {
        from: from.to_string(),
        to: to.to_string(),
        content: content.to_string(),
        timestamp: chrono::Utc::now().timestamp(),
    };
    
    let data = serde_json::to_vec(&message)?;
    
    if let Some(sender) = clients.read().await.get(from) {
        let mut stream = sender.stream.lock().await;
        stream.write_all(&data).await?;
    }
    
    if let Some(receiver) = clients.read().await.get(to) {
        let mut stream = receiver.stream.lock().await;
        stream.write_all(&data).await?;
    }
    
    Ok(())
}

async fn handle_file_transfer(
    clients: &Clients,
    from: &str,
    filename: &str,
    content: &str,
    recipient: Option<String>
) -> Result<(), Box<dyn std::error::Error>> {
    let file_message = format!("Пользователь {} отправил файл: {} ({} байт)", 
        from, filename, content.len());
    
    match recipient {
        Some(to) => {
            let message = ServerMessage::PrivateMessage {
                from: from.to_string(),
                to: to.clone(),
                content: file_message,
                timestamp: chrono::Utc::now().timestamp(),
            };
            
            let data = serde_json::to_vec(&message)?;
            
            if let Some(receiver) = clients.read().await.get(&to) {
                let mut stream = receiver.stream.lock().await;
                stream.write_all(&data).await?;
            }
            
            let file_data_message = ServerMessage::PrivateMessage {
                from: from.to_string(),
                to,
                content: format!("FILE_DATA:{}:{}", filename, content),
                timestamp: chrono::Utc::now().timestamp(),
            };
            
            let file_data = serde_json::to_vec(&file_data_message)?;
            
            if let Some(sender) = clients.read().await.get(from) {
                let mut stream = sender.stream.lock().await;
                stream.write_all(&file_data).await?;
            }
        }
        None => {
            let message = ServerMessage::Message {
                from: from.to_string(),
                content: file_message,
                timestamp: chrono::Utc::now().timestamp(),
            };
            
            let data = serde_json::to_vec(&message)?;
            
            for client in clients.read().await.values() {
                if client.username != from {
                    let mut stream = client.stream.lock().await;
                    stream.write_all(&data).await?;
                }
            }
        }
    }
    
    Ok(())
}

async fn handle_command(
    clients: &Clients,
    username: &str,  // ← ИСПРАВИТЬ: убрать или добавить _ перед именем
    cmd: &str,
    stream: Arc<Mutex<TcpStream>>
) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        "users" => {
            let users = get_online_users(clients).await;
            let response = ServerMessage::UsersList(users);
            let data = serde_json::to_vec(&response)?;
            let mut stream_lock = stream.lock().await;
            stream_lock.write_all(&data).await?;
        }
        "help" => {
            let help_text = "Доступные команды: /users - список пользователей, /private <имя> - приватный чат, /public - общий чат";
            let response = ServerMessage::SystemMessage(help_text.to_string());
            let data = serde_json::to_vec(&response)?;
            let mut stream_lock = stream.lock().await;
            stream_lock.write_all(&data).await?;
        }
        _ => {
            let response = ServerMessage::Error(format!("Неизвестная команда: {}", cmd));
            let data = serde_json::to_vec(&response)?;
            let mut stream_lock = stream.lock().await;
            stream_lock.write_all(&data).await?;
        }
    }
    
    Ok(())
}

async fn get_online_users(clients: &Clients) -> Vec<String> {
    clients.read().await.keys().cloned().collect()
}

async fn get_recent_messages(messages: &Messages) -> Vec<ChatMessage> {
    let msgs = messages.lock().await;
    let start = if msgs.len() > 50 { msgs.len() - 50 } else { 0 };
    msgs[start..].to_vec()
}

fn init_database() -> Result<Connection, rusqlite::Error> {
    let conn = Connection::open("chat_server.db")?;
    
    conn.execute(
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY,
            username TEXT UNIQUE NOT NULL,
            password TEXT NOT NULL,
            email TEXT,
            created_at INTEGER
        )", []
    )?;
    
    conn.execute(
        "CREATE TABLE IF NOT EXISTS messages (
            id INTEGER PRIMARY KEY,
            message_id TEXT UNIQUE NOT NULL,
            from_user TEXT NOT NULL,
            to_user TEXT,
            content TEXT NOT NULL,
            message_type TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            encrypted BOOLEAN DEFAULT 0
        )", []
    )?;
    
    conn.execute(
        "CREATE TABLE IF NOT EXISTS logs (
            id INTEGER PRIMARY KEY,
            event_type TEXT NOT NULL,
            username TEXT,
            details TEXT,
            timestamp INTEGER NOT NULL
        )", []
    )?;
    
    Ok(conn)
}

async fn log_message(db: &Arc<Mutex<Connection>>, message: &ChatMessage) -> Result<(), rusqlite::Error> {
    let conn = db.lock().await;
    conn.execute(
        "INSERT INTO messages (message_id, from_user, to_user, content, message_type, timestamp, encrypted) 
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            &message.id,
            &message.from,
            &message.to,
            &message.content,
            format!("{}", message.message_type),
            message.timestamp,
            message.encrypted as i32
        ]
    )?;
    Ok(())
}

fn generate_message_id() -> String {
    let mut rng = rand::thread_rng();
    format!("msg_{}", rng.gen::<u64>())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    
    let server = ChatServer::new("127.0.0.1:8080").await?;
    server.run().await?;
    
    Ok(())
}