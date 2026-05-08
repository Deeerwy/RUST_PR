/// Модуль серверной части приложения

use crate::analyzer::analyze_text;
use std::path::{Path, PathBuf};
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;
use log::{error, info, warn};

/// Адрес и порт сервера по умолчанию
pub const DEFAULT_ADDRESS: &str = "127.0.0.1:7878";

/// Директория для хранения полученных файлов
const FILES_DIR: &str = "received_files";

/// Файл с результатами анализа
const ANALYSIS_LOG: &str = "analysis_result.txt";

/// Максимальный размер принимаемого файла (10 МБ)
const MAX_FILE_SIZE: usize = 10 * 1024 * 1024;

/// Запускает сервер и ожидает подключений клиентов
pub async fn run_server(address: &str) -> anyhow::Result<()> {
    // Создаём директорию для хранения файлов (если не существует)
    fs::create_dir_all(FILES_DIR).await.map_err(|e| {
        anyhow::anyhow!("Не удалось создать директорию {}: {}", FILES_DIR, e)
    })?;

    let listener = TcpListener::bind(address).await.map_err(|e| {
        anyhow::anyhow!("Не удалось запустить сервер на {}: {}", address, e)
    })?;

    info!("Сервер запущен на {}", address);
    println!("✅ Сервер запущен на {}", address);

    loop {
        match listener.accept().await {
            Ok((stream, peer_addr)) => {
                info!("Новое подключение от {}", peer_addr);
                println!("🔗 Подключился клиент: {}", peer_addr);

                // Обрабатываем каждого клиента в отдельной асинхронной задаче
                tokio::spawn(async move {
                    if let Err(e) = handle_client(stream).await {
                        error!("Ошибка обработки клиента {}: {}", peer_addr, e);
                        eprintln!("❌ Ошибка клиента {}: {}", peer_addr, e);
                    }
                });
            }
            Err(e) => {
                error!("Ошибка принятия соединения: {}", e);
                eprintln!("❌ Ошибка соединения: {}", e);
            }
        }
    }
}

/// Обрабатывает одного подключённого клиента
///
/// Протокол обмена:
/// 1. Клиент отправляет имя файла (4 байта длины + строка)
/// 2. Клиент отправляет содержимое файла (4 байта длины + данные)
/// 3. Сервер отвечает результатом анализа (4 байта длины + строка)
async fn handle_client(mut stream: TcpStream) -> anyhow::Result<()> {
    // Читаем имя файла
    let file_name = read_string(&mut stream).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения имени файла: {}", e)
    })?;

    // Проверяем корректность имени файла
    let safe_name = sanitize_filename(&file_name);
    if safe_name.is_empty() {
        let err_msg = "Некорректное имя файла";
        send_string(&mut stream, err_msg).await?;
        return Err(anyhow::anyhow!("{}", err_msg));
    }

    info!("Получаем файл: {}", safe_name);

    // Читаем содержимое файла
    let content_bytes = read_bytes(&mut stream).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения содержимого файла: {}", e)
    })?;

    // Проверяем размер файла
    if content_bytes.len() > MAX_FILE_SIZE {
        let err_msg = format!("Файл слишком большой: максимум {} байт", MAX_FILE_SIZE);
        send_string(&mut stream, &err_msg).await?;
        return Err(anyhow::anyhow!("{}", err_msg));
    }

    // Сохраняем файл с уникальным именем (UUID-префикс)
    let unique_name = format!("{}_{}", Uuid::new_v4(), safe_name);
    let file_path = PathBuf::from(FILES_DIR).join(&unique_name);

    save_file(&file_path, &content_bytes).await?;
    info!("Файл сохранён: {}", file_path.display());

    // Декодируем содержимое как UTF-8
    let content = match std::str::from_utf8(&content_bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            warn!("Файл {} не является текстом UTF-8, анализируем как ASCII", safe_name);
            String::from_utf8_lossy(&content_bytes).to_string()
        }
    };

    // Анализируем содержимое
    let result = analyze_text(&content, &safe_name);
    info!(
        "Анализ {}: строк={}, слов={}, символов={}",
        safe_name, result.lines, result.words, result.chars
    );

    // Сохраняем результат анализа в лог-файл
    append_analysis_log(&result.to_log_string()).await?;

    // Отправляем результат клиенту
    let response = result.to_response_string();
    send_string(&mut stream, &response).await?;

    println!("✅ Обработан файл: {}", safe_name);
    Ok(())
}

/// Сохраняет байты в файл
async fn save_file(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    fs::write(path, data).await.map_err(|e| {
        anyhow::anyhow!("Не удалось сохранить файл {}: {}", path.display(), e)
    })
}

/// Дозаписывает строку в файл журнала анализов
async fn append_analysis_log(entry: &str) -> anyhow::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(ANALYSIS_LOG)
        .await
        .map_err(|e| anyhow::anyhow!("Ошибка открытия лог-файла: {}", e))?;

    file.write_all(entry.as_bytes()).await.map_err(|e| {
        anyhow::anyhow!("Ошибка записи в лог-файл: {}", e)
    })
}

/// Читает строку из потока (4 байта длины + UTF-8 данные)
async fn read_string(stream: &mut TcpStream) -> anyhow::Result<String> {
    let bytes = read_bytes(stream).await?;
    String::from_utf8(bytes).map_err(|e| anyhow::anyhow!("Некорректная UTF-8 строка: {}", e))
}

/// Читает блок байт из потока (4 байта длины + данные)
async fn read_bytes(stream: &mut TcpStream) -> anyhow::Result<Vec<u8>> {
    // Читаем 4 байта — длина данных
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения длины: {}", e)
    })?;

    let len = u32::from_be_bytes(len_buf) as usize;

    // Защита от аномально больших размеров
    if len > MAX_FILE_SIZE {
        return Err(anyhow::anyhow!("Заявленный размер {} превышает лимит", len));
    }

    // Читаем сами данные
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения данных: {}", e)
    })?;

    Ok(buf)
}

/// Отправляет строку в поток (4 байта длины + UTF-8 данные)
async fn send_string(stream: &mut TcpStream, text: &str) -> anyhow::Result<()> {
    let bytes = text.as_bytes();
    let len = bytes.len() as u32;

    stream.write_all(&len.to_be_bytes()).await.map_err(|e| {
        anyhow::anyhow!("Ошибка отправки длины: {}", e)
    })?;

    stream.write_all(bytes).await.map_err(|e| {
        anyhow::anyhow!("Ошибка отправки данных: {}", e)
    })?;

    Ok(())
}

/// Очищает имя файла от потенциально опасных символов
fn sanitize_filename(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect();

    // Не допускаем пустое имя или имена вида ".."
    if sanitized.is_empty() || sanitized == ".." || sanitized == "." {
        return String::new();
    }

    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename_normal() {
        assert_eq!(sanitize_filename("file.txt"), "file.txt");
        assert_eq!(sanitize_filename("my_file-01.txt"), "my_file-01.txt");
    }

    #[test]
    fn test_sanitize_filename_dangerous() {
        assert_eq!(sanitize_filename("../etc/passwd"), "..etcpasswd");
        assert_eq!(sanitize_filename("file name.txt"), "filename.txt");
    }

    #[test]
    fn test_sanitize_filename_empty() {
        assert_eq!(sanitize_filename(""), "");
        assert_eq!(sanitize_filename("!@#$%"), "");
    }
}
