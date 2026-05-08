use std::env;
use std::fs;
use std::io;
use std::process;

// ─────────────────────────────────────────────
// Структура, хранящая результаты анализа файла
// ─────────────────────────────────────────────
#[derive(Debug)]
struct AnalysisResult {
    /// Общее количество слов в файле
    total_words: usize,
    /// Количество вхождений искомого слова
    word_count: usize,
}

// ─────────────────────────────────────────────
// Чтение содержимого файла по указанному пути.
// Возвращает Result<String, io::Error>, чтобы
// корректно обработать ошибку "файл не найден".
// ─────────────────────────────────────────────
fn read_file(path: &str) -> Result<String, io::Error> {
    fs::read_to_string(path)
}

// ─────────────────────────────────────────────
// Подсчёт общего количества слов в тексте.
// Принимает неизменяемую ссылку — владение
// строкой не передаётся и не перемещается.
// ─────────────────────────────────────────────
fn count_total_words(content: &str) -> usize {
    content.split_whitespace().count()
}

// ─────────────────────────────────────────────
// Подсчёт вхождений конкретного слова в текст.
// Сравнение регистронезависимое.
// Принимает неизменяемые ссылки на оба аргумента.
// ─────────────────────────────────────────────
fn count_word_occurrences(content: &str, target_word: &str) -> usize {
    let target_lower = target_word.to_lowercase();

    content
        .split_whitespace()
        // Убираем знаки препинания по краям каждого токена
        .map(|token| token.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|token| token.to_lowercase() == target_lower)
        .count()
}

// ─────────────────────────────────────────────
// Анализ текста: собирает оба показателя
// в одну структуру AnalysisResult.
// ─────────────────────────────────────────────
fn analyze_text(content: &str, target_word: &str) -> AnalysisResult {
    AnalysisResult {
        total_words: count_total_words(content),
        word_count: count_word_occurrences(content, target_word),
    }
}

// ─────────────────────────────────────────────
// Вывод результатов анализа в консоль
// ─────────────────────────────────────────────
fn print_results(result: &AnalysisResult, target_word: &str) {
    println!("──────────────────────────────────");
    println!("  Результаты анализа");
    println!("──────────────────────────────────");
    println!("  Всего слов в файле : {}", result.total_words);
    println!(
        "  Слово «{}» встречается: {} раз(а)",
        target_word, result.word_count
    );
    println!("──────────────────────────────────");
}

// ─────────────────────────────────────────────
// Точка входа
// ─────────────────────────────────────────────
fn main() {
    // Сбор аргументов командной строки
    let args: Vec<String> = env::args().collect();

    // Проверка наличия обязательных аргументов
    if args.len() < 3 {
        eprintln!("Использование: {} <путь_к_файлу> <слово>", args[0]);
        eprintln!("Пример: {} ./text.txt hello", args[0]);
        process::exit(1);
    }

    let file_path = &args[1];
    let target_word = &args[2];

    println!("Файл  : {}", file_path);
    println!("Слово : {}", target_word);

    // Чтение файла с обработкой возможных ошибок
    let content = match read_file(file_path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("Ошибка при чтении файла «{}»: {}", file_path, e);
            process::exit(1);
        }
    };

    // Анализ и вывод результатов
    let result = analyze_text(&content, target_word);
    print_results(&result, target_word);
}

// ═════════════════════════════════════════════
//  Модуль тестирования
// ═════════════════════════════════════════════
#[cfg(test)]
mod tests {
    use super::*;

    // ── Тест: базовый подсчёт вхождений ───────
    #[test]
    fn test_count_word_occurrences_basic() {
        let content = "hello world hello rust hello";
        assert_eq!(count_word_occurrences(content, "hello"), 3);
    }

    // ── Тест: регистронезависимый поиск ───────
    #[test]
    fn test_count_word_occurrences_case_insensitive() {
        let content = "Hello HELLO hello HeLLo";
        assert_eq!(count_word_occurrences(content, "hello"), 4);
    }

    // ── Тест: слово отсутствует в тексте ──────
    #[test]
    fn test_count_word_occurrences_not_found() {
        let content = "the quick brown fox";
        assert_eq!(count_word_occurrences(content, "cat"), 0);
    }

    // ── Тест: слово со знаками препинания ─────
    #[test]
    fn test_count_word_occurrences_with_punctuation() {
        let content = "Hello, world! Hello. Is anyone hello?";
        assert_eq!(count_word_occurrences(content, "hello"), 3);
    }

    // ── Тест: пустой текст ────────────────────
    #[test]
    fn test_count_word_occurrences_empty_content() {
        let content = "";
        assert_eq!(count_word_occurrences(content, "hello"), 0);
    }

    // ── Тест: подсчёт общего числа слов ───────
    #[test]
    fn test_count_total_words() {
        let content = "one two three four five";
        assert_eq!(count_total_words(content), 5);
    }

    // ── Тест: пустой текст — 0 слов ───────────
    #[test]
    fn test_count_total_words_empty() {
        assert_eq!(count_total_words(""), 0);
    }

    // ── Тест: текст только из пробелов ────────
    #[test]
    fn test_count_total_words_whitespace_only() {
        assert_eq!(count_total_words("     \n\t  "), 0);
    }

    // ── Тест: структура AnalysisResult ────────
    #[test]
    fn test_analyze_text() {
        let content = "rust is great and rust is fast";
        let result = analyze_text(content, "rust");
        assert_eq!(result.total_words, 7);
        assert_eq!(result.word_count, 2);
    }

    // ── Тест: чтение несуществующего файла ────
    #[test]
    fn test_read_file_not_found() {
        let result = read_file("/nonexistent/path/file.txt");
        assert!(result.is_err());
    }
}
