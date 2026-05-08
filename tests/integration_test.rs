/// Интеграционные тесты клиент-сервер

use std::time::Duration;
use tokio::time::sleep;
use text_analyzer::client;
use text_analyzer::server;

/// Тест полного цикла: сервер получает файл, клиент получает результат
#[tokio::test]
async fn test_full_client_server_flow() {
    let test_addr = "127.0.0.1:17878";

    // Запускаем сервер в фоне
    let server_handle = tokio::spawn(async move {
        server::run_server(test_addr).await.ok();
    });

    // Даём серверу время на старт
    sleep(Duration::from_millis(200)).await;

    // Создаём временный тестовый файл
    let test_content = "Hello World\nThis is a test file\nRust is awesome";
    let tmp_path = "/tmp/test_integration.txt";
    tokio::fs::write(tmp_path, test_content).await.unwrap();

    // Отправляем файл клиентом
    let result = client::send_file(test_addr, tmp_path).await;

    // Завершаем сервер
    server_handle.abort();

    assert!(result.is_ok(), "Клиент должен успешно обработать файл");
}

/// Тест: клиент корректно обрабатывает отсутствующий файл
#[tokio::test]
async fn test_client_missing_file() {
    let result = client::send_file("127.0.0.1:7878", "/tmp/nonexistent_xyz.txt").await;
    assert!(result.is_err(), "Должна быть ошибка для несуществующего файла");
    assert!(
        result.unwrap_err().to_string().contains("не найден"),
        "Сообщение ошибки должно содержать 'не найден'"
    );
}
