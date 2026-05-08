/// Точка входа: запуск в режиме сервера или клиента
///
/// Использование:
///   text_analyzer server [адрес]
///   text_analyzer client <путь_к_файлу> [адрес]

// Подключаем модули через lib.rs (убираем дублирование объявлений)
use text_analyzer::client;
use text_analyzer::server;

use std::env;

/// Адрес по умолчанию
const DEFAULT_ADDR: &str = "127.0.0.1:7878";

#[tokio::main]
async fn main() {
    // Инициализируем логирование
    env_logger::init();

    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage(&args[0]);
        std::process::exit(1);
    }

    let mode = &args[1];

    match mode.as_str() {
        "server" => {
            // Режим сервера: text_analyzer server [адрес]
            let address = args.get(2).map(String::as_str).unwrap_or(DEFAULT_ADDR);
            if let Err(e) = server::run_server(address).await {
                eprintln!("❌ Критическая ошибка сервера: {}", e);
                std::process::exit(1);
            }
        }

        "client" => {
            // Режим клиента: text_analyzer client <файл> [адрес]
            if args.len() < 3 {
                eprintln!("❌ Не указан путь к файлу");
                print_usage(&args[0]);
                std::process::exit(1);
            }

            let file_path = &args[2];
            let address = args.get(3).map(String::as_str).unwrap_or(DEFAULT_ADDR);

            if let Err(e) = client::send_file(address, file_path).await {
                eprintln!("❌ Ошибка клиента: {}", e);
                std::process::exit(1);
            }
        }

        _ => {
            eprintln!("❌ Неизвестный режим: {}", mode);
            print_usage(&args[0]);
            std::process::exit(1);
        }
    }
}

/// Выводит справку по использованию программы
fn print_usage(program: &str) {
    println!("Использование:");
    println!("  {} server [адрес]              — запустить сервер", program);
    println!("  {} client <файл> [адрес]       — отправить файл на сервер", program);
    println!();
    println!("Примеры:");
    println!("  {} server", program);
    println!("  {} server 0.0.0.0:9000", program);
    println!("  {} client ./file1.txt", program);
    println!("  {} client ./file1.txt 192.168.1.10:7878", program);
}
