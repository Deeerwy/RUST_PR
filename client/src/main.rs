use std::io;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio::net::TcpStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use shared::*;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame, Terminal,
};
use tui_textarea::TextArea;
use chrono::{DateTime, Utc};
use base64::{Engine as _, engine::general_purpose};

struct ChatClient {
    stream: Arc<Mutex<TcpStream>>,
    username: Arc<RwLock<Option<String>>>,
    messages: Arc<Mutex<Vec<ChatMessage>>>,
    users: Arc<Mutex<Vec<String>>>,
    input_buffer: Arc<Mutex<String>>,
    status: Arc<RwLock<String>>,
    current_view: Arc<RwLock<View>>,
    private_to: Arc<RwLock<Option<String>>>,
}

#[derive(Clone, PartialEq)]
enum View {
    Login,
    Register,
    Chat,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Инициализация терминала
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    
    // Создание клиента
    let client = Arc::new(ChatClient::new().await?);
    
    // Запуск сетевого цикла
    let client_clone = client.clone();
    tokio::spawn(async move {
        if let Err(e) = client_clone.network_loop().await {
            eprintln!("Network error: {}", e);
        }
    });
    
    // Запуск UI цикла
    let res = run_ui(&mut terminal, client).await;
    
    // Восстановление терминала
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    
    if let Err(err) = res {
        println!("Error: {:?}", err);
    }
    
    Ok(())
}

impl ChatClient {
    async fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(ChatClient {
            stream: Arc::new(Mutex::new(TcpStream::connect("127.0.0.1:8080").await?)),
            username: Arc::new(RwLock::new(None)),
            messages: Arc::new(Mutex::new(Vec::new())),
            users: Arc::new(Mutex::new(Vec::new())),
            input_buffer: Arc::new(Mutex::new(String::new())),
            status: Arc::new(RwLock::new("Подключение...".to_string())),
            current_view: Arc::new(RwLock::new(View::Login)),
            private_to: Arc::new(RwLock::new(None)),
        })
    }
    
    async fn network_loop(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut buffer = [0; 4096];
        
        loop {
            let n = self.stream.lock().await.read(&mut buffer).await?;
            if n == 0 {
                break;
            }
            
            let message: ServerMessage = serde_json::from_slice(&buffer[..n])?;
            
            match message {
                ServerMessage::LoginSuccess { username, users, messages } => {
                    *self.username.write().await = Some(username.clone());
                    *self.users.lock().await = users;
                    *self.messages.lock().await = messages;
                    *self.current_view.write().await = View::Chat;
                    *self.status.write().await = format!("Вошли как {}", username);
                }
                
                ServerMessage::Message { from, content, timestamp } => {
                    let message = ChatMessage {
                        id: generate_message_id(),
                        from,
                        to: None,
                        content,
                        timestamp,
                        message_type: MessageType::Text,
                        encrypted: false,
                    };
                    
                    self.messages.lock().await.push(message);
                }
                
                ServerMessage::PrivateMessage { from, to, content, timestamp } => {
                    let message = ChatMessage {
                        id: generate_message_id(),
                        from: from.clone(),
                        to: Some(to.clone()),
                        content,
                        timestamp,
                        message_type: MessageType::Text,
                        encrypted: false,
                    };
                    
                    self.messages.lock().await.push(message);
                    
                    // Уведомление о приватном сообщении
                    if let Some(current_user) = &*self.username.read().await {
                        if to == *current_user {
                            *self.status.write().await = format!("Приватное сообщение от {}", from);
                        }
                    }
                }
                
                ServerMessage::UserJoined(username) => {
                    self.users.lock().await.push(username);
                }
                
                ServerMessage::UserLeft(username) => {
                    self.users.lock().await.retain(|u| u != &username);
                }
                
                ServerMessage::UsersList(users) => {
                    *self.users.lock().await = users;
                }
                
                ServerMessage::Error(msg) => {
                    *self.status.write().await = format!("Ошибка: {}", msg);
                }
                
                ServerMessage::RegisterSuccess => {
                    *self.status.write().await = "Регистрация успешна! Теперь можете войти.".to_string();
                    *self.current_view.write().await = View::Login;
                }
                
                ServerMessage::SystemMessage(msg) => {
                    *self.status.write().await = msg;
                }
            }
        }
        
        Ok(())
    }
    
    async fn send_message(&self, message: ClientMessage) -> Result<(), Box<dyn std::error::Error>> {
        let data = serde_json::to_vec(&message)?;
        self.stream.lock().await.write_all(&data).await?;
        Ok(())
    }
}

async fn run_ui(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    client: Arc<ChatClient>
) -> Result<(), Box<dyn std::error::Error>> {
    let mut textarea = TextArea::default();
    textarea.set_placeholder_text("Введите сообщение...");
    
    loop {
        terminal.draw(|f| ui(f, &client, &textarea))?;
        
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            
            match key.code {
                KeyCode::Esc => {
                    break;
                }
                KeyCode::Enter => {
                    let input = textarea.lines().join("\n");
                    if !input.trim().is_empty() {
                        handle_input(&client, &input).await?;
                        textarea = TextArea::default();
                        textarea.set_placeholder_text("Введите сообщение...");
                    }
                }
                _ => {
                    // Преобразуем crossterm::event::KeyEvent в tui_textarea::Input
                    let input = match key.code {
                        KeyCode::Char(c) => {
                            let ctrl = key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL);
                            let shift = key.modifiers.contains(crossterm::event::KeyModifiers::SHIFT);
                            let alt = key.modifiers.contains(crossterm::event::KeyModifiers::ALT);
                            tui_textarea::Input { key: tui_textarea::Key::Char(c), ctrl, shift, alt }
                        }
                        KeyCode::Backspace => tui_textarea::Input { key: tui_textarea::Key::Backspace, ctrl: false, shift: false, alt: false },
                        KeyCode::Delete => tui_textarea::Input { key: tui_textarea::Key::Delete, ctrl: false, shift: false, alt: false },
                        KeyCode::Left => tui_textarea::Input { key: tui_textarea::Key::Left, ctrl: false, shift: false, alt: false },
                        KeyCode::Right => tui_textarea::Input { key: tui_textarea::Key::Right, ctrl: false, shift: false, alt: false },
                        KeyCode::Up => tui_textarea::Input { key: tui_textarea::Key::Up, ctrl: false, shift: false, alt: false },
                        KeyCode::Down => tui_textarea::Input { key: tui_textarea::Key::Down, ctrl: false, shift: false, alt: false },
                        KeyCode::Home => tui_textarea::Input { key: tui_textarea::Key::Home, ctrl: false, shift: false, alt: false },
                        KeyCode::End => tui_textarea::Input { key: tui_textarea::Key::End, ctrl: false, shift: false, alt: false },
                        KeyCode::Tab => tui_textarea::Input { key: tui_textarea::Key::Tab, ctrl: false, shift: false, alt: false },
                        _ => continue,
                    };
                    
                    textarea.input(input);
                }
            }
        }
    }
    
    Ok(())
}

fn ui(f: &mut Frame, client: &Arc<ChatClient>, textarea: &TextArea) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(f.area());
    
    // Статус бар - используем try_read вместо blocking_read
    let status = {
        if let Ok(status_guard) = client.status.try_read() {
            format!("Статус: {}", *status_guard)
        } else {
            "Статус: загрузка...".to_string()
        }
    };
    
    let status_bar = Paragraph::new(status)
        .style(Style::default().fg(Color::Yellow))
        .block(Block::default().borders(Borders::ALL).title("Статус"));
    f.render_widget(status_bar, chunks[0]);
    
    // Проверяем текущий вид
    let current_view = {
        if let Ok(view_guard) = client.current_view.try_read() {
            view_guard.clone()
        } else {
            View::Login
        }
    };
    
    if current_view == View::Chat {
        render_chat_view(f, chunks[1], client, textarea);
    } else {
        render_auth_view(f, chunks[1], client, &current_view);
    }
    
    // Информационная панель
    let info = match current_view {
        View::Login => "Введите /login <username> <password> для входа | /register для регистрации",
        View::Register => "Введите /register <username> <password> <email> для регистрации",
        View::Chat => "ESC - выход | Enter - отправить | /help - помощь | /private <имя> - приватный чат",
        _ => "",
    };
    
    let info_bar = Paragraph::new(info)
        .style(Style::default().fg(Color::Gray))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(info_bar, chunks[3]);
}

fn render_chat_view(f: &mut Frame, area: ratatui::prelude::Rect, client: &Arc<ChatClient>, textarea: &TextArea) {
    let main_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(area);
    
    // Список сообщений - используем try_lock вместо blocking_lock
    let messages_text = {
        if let Ok(messages_guard) = client.messages.try_lock() {
            messages_guard.iter()
                .map(|msg| {
                    let datetime: DateTime<Utc> = DateTime::from_timestamp(msg.timestamp, 0).unwrap_or_else(Utc::now);
                    let time = datetime.format("%H:%M").to_string();
                    
                    let prefix = if msg.to.is_some() {
                        "[ПРИВАТНО] "
                    } else {
                        ""
                    };
                    
                    let content = match msg.message_type {
                        MessageType::File => format!("📎 {}", msg.content),
                        _ => msg.content.clone(),
                    };
                    
                    // Получаем текущего пользователя с try_read
                    let current_user_str = if let Ok(username_guard) = client.username.try_read() {
    username_guard.as_ref().map(|s| s.clone()).unwrap_or_default()
} else {
    String::new()};
                    
                    let from_style = if msg.from == current_user_str {
                        Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
                    };
                    
                    Line::from(vec![
                        Span::styled(
                            format!("{}[{}] ", prefix, msg.from),
                            from_style
                        ),
                        Span::styled(
                            content,
                            Style::default().fg(Color::White)
                        ),
                        Span::styled(
                            format!(" ({})", time),
                            Style::default().fg(Color::Gray)
                        ),
                    ])
                })
                .collect::<Vec<_>>()
        } else {
            vec![Line::from("Загрузка сообщений...")]
        }
    };
    
    let message_items: Vec<ListItem> = messages_text
        .into_iter()
        .map(ListItem::new)
        .collect();
    
    let messages_list = List::new(message_items)
        .block(Block::default().borders(Borders::ALL).title("Сообщения"))
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    f.render_widget(messages_list, main_chunks[0]);
    
    // Список пользователей - используем try_lock вместо blocking_lock
    let users_text = {
        if let Ok(users_guard) = client.users.try_lock() {
            users_guard.iter()
                .map(|user| {
                    // Получаем текущего пользователя с try_read
                    // Получаем текущего пользователя с try_read
let current_user_str = if let Ok(username_guard) = client.username.try_read() {
    username_guard.as_ref().map(|s| s.clone()).unwrap_or_default()
} else {
    String::new()};

                    
                    let style = if *user == current_user_str {
                        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Green)
                    };
                    
                    Line::from(Span::styled(user.clone(), style))
                })
                .collect::<Vec<_>>()
        } else {
            vec![Line::from("Загрузка пользователей...")]
        }
    };
    
    let user_items: Vec<ListItem> = users_text
        .into_iter()
        .map(ListItem::new)
        .collect();
    
    let users_list = List::new(user_items)
        .block(Block::default().borders(Borders::ALL).title("Пользователи онлайн"));
    f.render_widget(users_list, main_chunks[1]);
    
    // Область ввода (только для Chat вида)
    f.render_widget(textarea, area);
}

fn render_auth_view(f: &mut Frame, area: ratatui::prelude::Rect, client: &Arc<ChatClient>, current_view: &View) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(area);
    
    let title = match current_view {
        View::Login => "Вход в чат",
        View::Register => "Регистрация",
        View::Chat => "", // Не должно происходить
    };
    
    let title_para = Paragraph::new(title)
        .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(title_para, chunks[0]);
    
    let instruction = match current_view {
        View::Login => "Используйте команды:\n/login username password\n/register username password email",
        View::Register => "Используйте команду:\n/register username password email",
        View::Chat => "",
    };
    
    let instr_para = Paragraph::new(instruction)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(instr_para, chunks[1]);
    
    let input_text = match client.input_buffer.try_lock() {
        Ok(guard) => guard.clone(), // Копируем строку
        Err(_) => String::from("[ожидание...]"),
    };
    
    let input_para = Paragraph::new(input_text)
        .style(Style::default().fg(Color::Green))
        .block(Block::default().borders(Borders::ALL).title("Ввод"));
    f.render_widget(input_para, chunks[2]);
}

async fn handle_input(client: &Arc<ChatClient>, input: &str) -> Result<(), Box<dyn std::error::Error>> {
    if input.starts_with('/') {
        handle_command(client, input).await
    } else {
        send_text_message(client, input).await
    }
}

async fn send_text_message(client: &Arc<ChatClient>, content: &str) -> Result<(), Box<dyn std::error::Error>> {
    let private_to = client.private_to.read().await.clone();
    
    let message = ClientMessage::TextMessage {
        content: content.to_string(),
        recipient: private_to,
    };
    
    client.send_message(message).await
}

async fn handle_command(client: &Arc<ChatClient>, cmd: &str) -> Result<(), Box<dyn std::error::Error>> {
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    
    match parts[0] {
        "/login" if parts.len() >= 3 => {
            let username = parts[1].to_string();
            let password = parts[2].to_string();
            
            let message = ClientMessage::Login {
                username,
                password,
            };
            
            client.send_message(message).await?;
            *client.status.write().await = "Попытка входа...".to_string();
        }
        
        "/register" if parts.len() >= 3 => {
            let username = parts[1].to_string();
            let password = parts[2].to_string();
            let email = if parts.len() > 3 {
                Some(parts[3].to_string())
            } else {
                None
            };
            
            let message = ClientMessage::Register {
                username,
                password,
                email,
            };
            
            client.send_message(message).await?;
            *client.status.write().await = "Регистрация...".to_string();
        }
        
        "/private" if parts.len() > 1 => {
            let target = parts[1].to_string();
            *client.private_to.write().await = Some(target.clone());
            *client.status.write().await = format!("Приватный чат с {}", target);
        }
        
        "/public" => {
            *client.private_to.write().await = None;
            *client.status.write().await = "Общий чат".to_string();
        }
        
        "/users" => {
            let message = ClientMessage::Command("users".to_string());
            client.send_message(message).await?;
        }
        
        "/help" => {
            *client.status.write().await = "Команды: /login, /register, /private <имя>, /public, /users, /file <путь>, /help".to_string();
        }
        
        "/file" if parts.len() > 1 => {
            // Загрузка и отправка файла
            if let Ok(data) = tokio::fs::read(parts[1]).await {
                // Используем новое API base64
                let encoded = general_purpose::STANDARD.encode(data);
                let filename = parts[1].split('/').last().unwrap_or("file");
                
                let message = ClientMessage::File {
                    filename: filename.to_string(),
                    content: encoded,
                    recipient: client.private_to.read().await.clone(),
                };
                
                client.send_message(message).await?;
                *client.status.write().await = format!("Отправка файла: {}", filename);
            } else {
                *client.status.write().await = format!("Ошибка чтения файла: {}", parts[1]);
            }
        }
        
        _ => {
            *client.status.write().await = format!("Неизвестная команда: {}", cmd);
        }
    }
    
    Ok(())
}