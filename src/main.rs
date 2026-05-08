mod analyzer;
mod thread_pool;

use analyzer::{analyze_text, FileAnalysis};
use anyhow::Result;
use std::sync::{Arc, Mutex};
use thread_pool::ThreadPool;
use tokio::fs;

/// Асинхронно читает файл и возвращает его содержимое
///
/// # Аргументы
/// * `path` - путь к файлу
///
/// # Возвращает
/// `Result<String>` — содержимое файла или ошибка
async fn read_file_async(path: &str) -> Result<String> {
    let content = fs::read_to_string(path).await?;
    Ok(content)
}

/// Асинхронно анализирует один файл
///
/// # Аргументы
/// * `file_path` - путь к файлу
///
/// # Возвращает
/// `FileAnalysis` — результат анализа (успех или ошибка)
async fn analyze_file_async(file_path: &str) -> FileAnalysis {
    match read_file_async(file_path).await {
        Ok(content) => {
            let (word_count, char_count) = analyze_text(&content);
            FileAnalysis::new(file_path.to_string(), word_count, char_count)
        }
        Err(e) => {
            // Обрабатываем ошибку чтения файла
            FileAnalysis::with_error(file_path.to_string(), e.to_string())
        }
    }
}

/// Обрабатывает список файлов с использованием пула потоков и async/await.
///
/// Каждый файл читается асинхронно внутри отдельного потока из пула.
/// Результаты собираются через Arc<Mutex<Vec<FileAnalysis>>>.
///
/// # Аргументы
/// * `file_paths` - список путей к файлам
/// * `pool_size`  - количество потоков в пуле
///
/// # Возвращает
/// Вектор результатов анализа
fn process_files_with_thread_pool(
    file_paths: Vec<String>,
    pool_size: usize,
) -> Vec<FileAnalysis> {
    // Разделяемое хранилище результатов, защищённое мьютексом
    let results: Arc<Mutex<Vec<FileAnalysis>>> = Arc::new(Mutex::new(Vec::new()));
    // Создаём пул потоков
    let pool = ThreadPool::new(pool_size);

    for file_path in file_paths {
        let results_clone = Arc::clone(&results);
        let path = file_path.clone();

        pool.execute(move || {
            // Создаём локальный Tokio runtime внутри потока
            // (каждый поток имеет свой runtime для async/await)
            let rt = tokio::runtime::Runtime::new()
                .expect("Не удалось создать Tokio runtime");

            let analysis = rt.block_on(analyze_file_async(&path));

            // Записываем результат в общий вектор через мьютекс
            let mut results_guard = results_clone
                .lock()
                .expect("Мьютекс результатов отравлен");
            results_guard.push(analysis);
        });
    }

    // Дожидаемся завершения всех задач (Drop пула блокирует до конца)
    drop(pool);

    // Извлекаем результаты из Arc<Mutex<>>
    Arc::try_unwrap(results)
        .expect("Остались живые ссылки на Arc результатов")
        .into_inner()
        .expect("Мьютекс результатов отравлен при извлечении")
}

/// Выводит результаты анализа в консоль
fn print_results(results: &[FileAnalysis]) {
    println!("\nРезультаты анализа:");

    let mut total_words = 0usize;
    let mut total_chars = 0usize;

    for (index, analysis) in results.iter().enumerate() {
        println!("{}. {}", index + 1, analysis);
        if analysis.success {
            total_words += analysis.word_count;
            total_chars += analysis.char_count;
        }
    }

    println!("\nИтог: {} слов, {} символов.", total_words, total_chars);
}

#[tokio::main]
async fn main() {
    println!("=== Многопоточный анализатор текстовых файлов ===\n");

    // Список файлов для анализа
    let files = vec![
        "test_files/file1.txt".to_string(),
        "test_files/file2.txt".to_string(),
        "test_files/file3.txt".to_string(),
        "test_files/missing.txt".to_string(), // Намеренно несуществующий файл
    ];

    println!("Файлы для обработки: {:?}", files);
    println!("Запуск пула потоков (4 воркера)...\n");

    // Запускаем обработку в пуле из 4 потоков
    let mut results = process_files_with_thread_pool(files, 4);

    // Сортируем результаты по имени файла для стабильного вывода
    results.sort_by(|a, b| a.file_name.cmp(&b.file_name));

    // Выводим итоговые результаты
    print_results(&results);
}

// ===================== ИНТЕГРАЦИОННЫЕ ТЕСТЫ =====================

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as std_fs;
    use tempfile::tempdir;

    /// Вспомогательная функция: создаёт временный файл с заданным содержимым
    fn create_temp_file(dir: &std::path::Path, name: &str, content: &str) -> String {
        let path = dir.join(name);
        std_fs::write(&path, content).expect("Не удалось создать временный файл");
        path.to_string_lossy().to_string()
    }

    #[test]
    fn test_process_files_success() {
        let dir = tempdir().expect("Не удалось создать временную директорию");

        let f1 = create_temp_file(dir.path(), "a.txt", "hello world rust");
        let f2 = create_temp_file(dir.path(), "b.txt", "one two three four five");

        let results = process_files_with_thread_pool(vec![f1.clone(), f2.clone()], 2);

        // Проверяем, что оба файла обработаны успешно
        assert_eq!(results.len(), 2);
        for r in &results {
            assert!(r.success, "Файл {} должен быть успешно обработан", r.file_name);
        }

        // Находим конкретные результаты
        let a = results.iter().find(|r| r.file_name == f1).unwrap();
        assert_eq!(a.word_count, 3);

        let b = results.iter().find(|r| r.file_name == f2).unwrap();
        assert_eq!(b.word_count, 5);
    }

    #[test]
    fn test_process_files_missing_file() {
        let results = process_files_with_thread_pool(
            vec!["non_existent_file_xyz.txt".to_string()],
            1,
        );

        assert_eq!(results.len(), 1);
        assert!(!results[0].success);
        assert!(results[0].error_message.is_some());
    }

    #[test]
    fn test_process_mixed_files() {
        let dir = tempdir().expect("Не удалось создать временную директорию");
        let good = create_temp_file(dir.path(), "good.txt", "test content here");

        let results = process_files_with_thread_pool(
            vec![good.clone(), "no_such_file.txt".to_string()],
            2,
        );

        assert_eq!(results.len(), 2);

        let good_result = results.iter().find(|r| r.file_name == good).unwrap();
        assert!(good_result.success);
        assert_eq!(good_result.word_count, 3);

        let bad_result = results
            .iter()
            .find(|r| r.file_name == "no_such_file.txt")
            .unwrap();
        assert!(!bad_result.success);
    }

    #[tokio::test]
    async fn test_analyze_file_async_success() {
        let dir = tempdir().expect("Не удалось создать временную директорию");
        let path = dir.path().join("async_test.txt");
        std_fs::write(&path, "async rust is great").unwrap();

        let result = analyze_file_async(path.to_str().unwrap()).await;
        assert!(result.success);
        assert_eq!(result.word_count, 4);
    }

    #[tokio::test]
    async fn test_analyze_file_async_missing() {
        let result = analyze_file_async("totally_missing_file_abc.txt").await;
        assert!(!result.success);
        assert!(result.error_message.is_some());
    }

    #[test]
    fn test_print_results_does_not_panic() {
        // Проверяем, что функция вывода не паникует на разных входных данных
        let results = vec![
            FileAnalysis::new("a.txt".to_string(), 10, 100),
            FileAnalysis::with_error("b.txt".to_string(), "не найден".to_string()),
        ];
        print_results(&results); // Не должно паниковать
    }
}
