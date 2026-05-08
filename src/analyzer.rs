/// Модуль для анализа текстового содержимого файлов

/// Результат анализа файла
#[derive(Debug, Clone)]
pub struct AnalysisResult {
    pub file_name: String,
    pub lines: usize,
    pub words: usize,
    pub chars: usize,
}

impl AnalysisResult {
    /// Форматирует результат анализа в строку для отправки клиенту
    pub fn to_response_string(&self) -> String {
        format!(
            "Имя файла: {}\nСтрок: {}, Слов: {}, Символов: {}\n",
            self.file_name, self.lines, self.words, self.chars
        )
    }

    /// Форматирует результат для сохранения в файл журнала
    pub fn to_log_string(&self) -> String {
        format!(
            "[{}] Строк: {}, Слов: {}, Символов: {}\n",
            self.file_name, self.lines, self.words, self.chars
        )
    }
}

/// Анализирует текстовое содержимое и возвращает статистику
///
/// # Аргументы
/// * `content` - текстовое содержимое файла
/// * `file_name` - имя файла для отчёта
pub fn analyze_text(content: &str, file_name: &str) -> AnalysisResult {
    let lines = content.lines().count();
    let words = content.split_whitespace().count();
    let chars = content.chars().count();

    AnalysisResult {
        file_name: file_name.to_string(),
        lines,
        words,
        chars,
    }
}

#[cfg(test)]
mod tests {
    use super::analyze_text; // импортируем явно, а не через *

    #[test]
    fn test_analyze_empty_text() {
        let result = analyze_text("", "empty.txt");
        assert_eq!(result.lines, 0);
        assert_eq!(result.words, 0);
        assert_eq!(result.chars, 0);
    }

    #[test]
    fn test_analyze_single_line() {
        let result = analyze_text("Hello World", "test.txt");
        assert_eq!(result.lines, 1);
        assert_eq!(result.words, 2);
        assert_eq!(result.chars, 11);
    }

    #[test]
    fn test_analyze_multiline() {
        let content = "Hello World\nFoo Bar Baz\nRust is great";
        let result = analyze_text(content, "multi.txt");
        assert_eq!(result.lines, 3);
        assert_eq!(result.words, 8); // Hello World Foo Bar Baz Rust is great = 8
        assert_eq!(result.chars, content.chars().count());
    }

    #[test]
    fn test_response_format() {
        let result = analyze_text("Hello\nWorld", "test.txt");
        let response = result.to_response_string();
        assert!(response.contains("Имя файла: test.txt"));
        assert!(response.contains("Строк:"));
        assert!(response.contains("Слов:"));
        assert!(response.contains("Символов:"));
    }
}
