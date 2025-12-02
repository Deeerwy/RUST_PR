use sysinfo::{System, CpuRefreshKind, MemoryRefreshKind, Networks, Disks};
use std::fs::OpenOptions; 
use std::io::{self, Write}; 
use std::thread::sleep; 
use std::time::Duration; 
use serde::{Serialize, Deserialize}; 
use chrono::Local; 

const CONFIG_PATH: &str = "config.json";

// --- Структуры данных ---

#[derive(Debug, Serialize, Deserialize)]
struct Config {
    collection_interval_seconds: u64,
    log_file_path: String,
    thresholds: Thresholds,
}

#[derive(Debug, Serialize, Deserialize)]
struct Thresholds {
    cpu_percent: f32,
    memory_percent: f32,
}

#[derive(Debug)]
struct ResourceData {
    timestamp: String,
    cpu_usage: f32,
    memory_usage: f32,
    disk_usage_percent: f32,
    network_in_bytes: u64,
    network_out_bytes: u64,
}

// --- Функции ---

fn load_config() -> Result<Config, Box<dyn std::error::Error>> {
    println!("[СЛУЖЕБНОЕ]: Загрузка конфигурации из {}", CONFIG_PATH);
    
    // Если файл конфигурации не существует, создаем его с настройками по умолчанию
    if !std::path::Path::new(CONFIG_PATH).exists() {
        println!("[СЛУЖЕБНОЕ]: Файл конфигурации не найден, создаю новый...");
        
        let default_config = Config {
            collection_interval_seconds: 5,
            log_file_path: "monitor_log.txt".to_string(),
            thresholds: Thresholds {
                cpu_percent: 80.0,
                memory_percent: 90.0,
            },
        };
        
        let config_json = serde_json::to_string_pretty(&default_config)?;
        std::fs::write(CONFIG_PATH, config_json)?;
        println!("[СЛУЖЕБНОЕ]: Создан файл конфигурации с настройками по умолчанию");
        println!("[СЛУЖЕБНОЕ]: Интервал: {} сек, Лог: {}, Пороги: CPU > {}%, RAM > {}%", 
            default_config.collection_interval_seconds,
            default_config.log_file_path,
            default_config.thresholds.cpu_percent,
            default_config.thresholds.memory_percent);
        return Ok(default_config);
    }
    
    let config_content = std::fs::read_to_string(CONFIG_PATH)?;
    let config: Config = serde_json::from_str(&config_content)?;
    Ok(config)
}

fn write_to_log(path: &str, message: &str) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
        
    writeln!(file, "{}", message)?;
    Ok(())
}

fn collect_data(
    sys: &mut System, 
    disks: &mut Disks,
    networks: &mut Networks, 
    last_net_in: u64, 
    last_net_out: u64
) -> (ResourceData, u64, u64) {
    // Обновляем данные
    sys.refresh_cpu_specifics(CpuRefreshKind::everything());
    sys.refresh_memory_specifics(MemoryRefreshKind::everything());
    
    // Обновляем диски и сети (true = удалить несуществующие диски/интерфейсы)
    disks.refresh(true);
    networks.refresh(true);

    // 1. CPU
    let cpu_usage = sys.global_cpu_usage();

    // 2. Память
    let total_mem = sys.total_memory() as f32;
    let used_mem = sys.used_memory() as f32;
    let mem_usage = if total_mem > 0.0 { (used_mem / total_mem) * 100.0 } else { 0.0 };

    // 3. Диск (берем первый попавшийся)
    let disk_usage = disks.list().iter().next().map(|d| {
        let total = d.total_space() as f32;
        let available = d.available_space() as f32;
        if total > 0.0 { ((total - available) / total) * 100.0 } else { 0.0 }
    }).unwrap_or(0.0);

    // 4. Сеть
    let current_net_in: u64 = networks.iter().map(|(_, n)| n.received()).sum();
    let current_net_out: u64 = networks.iter().map(|(_, n)| n.transmitted()).sum();

    let net_in_diff = current_net_in.saturating_sub(last_net_in);
    let net_out_diff = current_net_out.saturating_sub(last_net_out);

    let data = ResourceData {
        timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        cpu_usage,
        memory_usage: mem_usage,
        disk_usage_percent: disk_usage,
        network_in_bytes: net_in_diff,
        network_out_bytes: net_out_diff,
    };

    (data, current_net_in, current_net_out)
}

fn check_alerts(data: &ResourceData, thresholds: &Thresholds) -> Option<String> {
    let mut alerts = Vec::new();
    if data.cpu_usage > thresholds.cpu_percent {
        alerts.push(format!("CPU > {:.1}%", thresholds.cpu_percent));
    }
    if data.memory_usage > thresholds.memory_percent {
        alerts.push(format!("RAM > {:.1}%", thresholds.memory_percent));
    }

    if !alerts.is_empty() {
        Some(format!("[АЛЕРТ] {} : {}", data.timestamp, alerts.join(", ")))
    } else {
        None
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = match load_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Критическая ошибка загрузки конфига: {}", e);
            return Err(e);
        }
    };

    println!("[ЗАПУСК] Интервал: {} сек. Лог: {}", config.collection_interval_seconds, config.log_file_path);
    println!("[ЗАПУСК] Пороги: CPU > {}%, RAM > {}%", config.thresholds.cpu_percent, config.thresholds.memory_percent);
    
    // Инициализация системы, дисков и сетей
    let mut sys = System::new();
    let mut disks = Disks::new_with_refreshed_list();
    let mut networks = Networks::new_with_refreshed_list();
    
    // Предварительное обновление
    sys.refresh_cpu_specifics(CpuRefreshKind::everything());
    sys.refresh_memory();
    disks.refresh(true);
    networks.refresh(true);
    
    let mut last_net_in = networks.iter().map(|(_, n)| n.received()).sum();
    let mut last_net_out = networks.iter().map(|(_, n)| n.transmitted()).sum();

    println!("[ЗАПУСК] Мониторинг запущен. Нажмите Ctrl+C для остановки.");
    println!("{}", "-".repeat(80));

    loop {
        let (data, new_in, new_out) = collect_data(&mut sys, &mut disks, &mut networks, last_net_in, last_net_out);
        last_net_in = new_in;
        last_net_out = new_out;

        // Вывод в консоль
        let msg = format!("{} | CPU: {:.1}% | RAM: {:.1}% | Disk: {:.1}% | Net: {}/{} B", 
            data.timestamp, data.cpu_usage, data.memory_usage, data.disk_usage_percent, 
            data.network_in_bytes, data.network_out_bytes);
        
        println!("{}", msg);

        // Запись в файл
        if let Err(e) = write_to_log(&config.log_file_path, &msg) {
            eprintln!("Ошибка записи лога: {}", e);
        }

        // Алерты
        if let Some(alert) = check_alerts(&data, &config.thresholds) {
            println!("{}", alert);
            let _ = write_to_log(&config.log_file_path, &alert);
        }

        sleep(Duration::from_secs(config.collection_interval_seconds));
    }
}