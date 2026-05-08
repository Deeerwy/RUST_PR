use std::fmt;

/// Структура для хранения результатов анализа одного файла
#[derive(Debug, Clone)]
pub struct FileAnalysis {
    /// Имя (путь) файла
    pub file_name: String,
    /// Количество слов в файле
    pub word_count: usize,
    /// Количество символов в файле (без пробелов и переносов строк)
    pub char_count: usize,
    /// Флаг успешности обработки
    pub success: bool,
    /// Сообщение об ошибке (если есть)
    pub error_message: Option<String>,
}

impl FileAnalysis {
    /// Создаёт успешный результат анализа
    pub fn new(file_name: String, word_count: usize, char_count: usize) -> Self {
        Self {
            file_name,
            word_count,
            char_count,
            success: true,
            error_message: None,
        }
    }

    /// Создаёт результат с ошибкой
    pub fn with_error(file_name: String, error: String) -> Self {
        Self {
            file_name,
            word_count: 0,
            char_count: 0,
            success: false,
            error_message: Some(error),
        }
    }
}

impl fmt::Display for FileAnalysis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.success {
            write!(
                f,
                "{}: {} слов, {} символов",
                self.file_name, self.word_count, self.char_count
            )
        } else {
            write!(
                f,
                "{}: ОШИБКА — {}",
                self.file_name,
                self.error_message.as_deref().unwrap_or("неизвестная ошибка")
            )
        }
    }
}

/// Enum для представления статуса обработки файла
#[derive(Debug)]
pub enum AnalysisStatus {
    /// Файл успешно обработан
    Success(FileAnalysis),
    /// При обработке возникла ошибка
    Failed { file_name: String, reason: String },
}

/// Анализирует текст: считает слова и символы
///
/// # Аргументы
/// * `content` - содержимое файла в виде строки
///
/// # Возвращает
/// Кортеж (количество слов, количество символов)
pub fn analyze_text(content: &str) -> (usize, usize) {
    // Подсчёт слов: разбиваем по пробельным символам и фильтруем пустые
    let word_count = content
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .count();

    // Подсчёт символов: все символы включая пробелы (стандартная интерпретация)
    let char_count = content.chars().count();

    (word_count, char_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_analyze_text_basic() {
        let content = "Hello world foo bar";
        let (words, chars) = analyze_text(content);
        assert_eq!(words, 4);
        assert_eq!(chars, 19);
    }

    #[test]
    fn test_analyze_text_empty() {
        let (words, chars) = analyze_text("");
        assert_eq!(words, 0);
        assert_eq!(chars, 0);
    }

    #[test]
    fn test_analyze_text_multiline() {
        let content = "line one\nline two\nline three";
        let (words, chars) = analyze_text(content);
        assert_eq!(words, 6);
        // 28 символов включая \n
        assert_eq!(chars, 28);
    }

    #[test]
    fn test_analyze_text_extra_spaces() {
        let content = "  hello   world  ";
        let (words, chars) = analyze_text(content);
        assert_eq!(words, 2);
        assert_eq!(chars, 17);
    }

    #[test]
    fn test_file_analysis_display_success() {
        let fa = FileAnalysis::new("test.txt".to_string(), 10, 50);
        let display = format!("{}", fa);
        assert!(display.contains("test.txt"));
        assert!(display.contains("10 слов"));
        assert!(display.contains("50 символов"));
    }

    #[test]
    fn test_file_analysis_display_error() {
        let fa = FileAnalysis::with_error("missing.txt".to_string(), "файл не найден".to_string());
        let display = format!("{}", fa);
        assert!(display.contains("ОШИБКА"));
        assert!(display.contains("файл не найден"));
    }
}
