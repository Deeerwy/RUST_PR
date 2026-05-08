/// Модуль клиентской части приложения

use std::path::Path;
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use log::{error, info};

/// Подключается к серверу и отправляет указанный файл
///
/// # Аргументы
/// * `address` - адрес сервера (например, "127.0.0.1:7878")
/// * `file_path` - путь к файлу для отправки
pub async fn send_file(address: &str, file_path: &str) -> anyhow::Result<()> {
    let path = Path::new(file_path);

    // Проверяем существование файла
    if !path.exists() {
        return Err(anyhow::anyhow!("Файл не найден: {}", file_path));
    }

    // Проверяем, что это файл, а не директория
    if !path.is_file() {
        return Err(anyhow::anyhow!("Указанный путь не является файлом: {}", file_path));
    }

    // Получаем имя файла
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow::anyhow!("Не удалось получить имя файла"))?;

    // Читаем содержимое файла
    let content = fs::read(file_path).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения файла {}: {}", file_path, e)
    })?;

    info!("Подключаемся к серверу {}", address);
    println!("🔌 Подключение к серверу {}...", address);

    // Устанавливаем TCP-соединение
    let mut stream = TcpStream::connect(address).await.map_err(|e| {
        anyhow::anyhow!("Не удалось подключиться к {}: {}", address, e)
    })?;

    println!("✅ Подключение установлено");
    info!("Отправляем файл: {}", file_name);
    println!("📤 Отправляем файл: {}", file_name);

    // Отправляем имя файла
    send_string(&mut stream, file_name).await?;

    // Отправляем содержимое файла
    send_bytes(&mut stream, &content).await?;

    println!("⏳ Ожидаем ответ сервера...");

    // Получаем ответ сервера
    let response = read_string(&mut stream).await.map_err(|e| {
        anyhow::anyhow!("Ошибка получения ответа: {}", e)
    })?;

    println!("\n📊 Результаты анализа:\n{}", response);
    info!("Получен ответ для файла {}", file_name);

    Ok(())
}

/// Отправляет строку в поток (4 байта длины + UTF-8 данные)
async fn send_string(stream: &mut TcpStream, text: &str) -> anyhow::Result<()> {
    send_bytes(stream, text.as_bytes()).await
}

/// Отправляет байты в поток (4 байта длины + данные)
async fn send_bytes(stream: &mut TcpStream, data: &[u8]) -> anyhow::Result<()> {
    let len = data.len() as u32;

    stream.write_all(&len.to_be_bytes()).await.map_err(|e| {
        anyhow::anyhow!("Ошибка отправки длины: {}", e)
    })?;

    stream.write_all(data).await.map_err(|e| {
        anyhow::anyhow!("Ошибка отправки данных: {}", e)
    })?;

    Ok(())
}

/// Читает строку из потока (4 байта длины + UTF-8 данные)
async fn read_string(stream: &mut TcpStream) -> anyhow::Result<String> {
    // Читаем длину
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения длины ответа: {}", e)
    })?;

    let len = u32::from_be_bytes(len_buf) as usize;

    // Читаем данные
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await.map_err(|e| {
        anyhow::anyhow!("Ошибка чтения данных ответа: {}", e)
    })?;

    String::from_utf8(buf).map_err(|e| {
        anyhow::anyhow!("Некорректный UTF-8 в ответе: {}", e)
    })
}
