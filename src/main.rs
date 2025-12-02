use std::io::{self, Write}; // Используем io::Write для очистки буфера
use std::fs; // Для работы с файловой системой (чтение/запись)
use std::error::Error; // Базовый типаж для унифицированной обработки ошибок


#[derive(Debug)] // Нужно для вывода структуры в консоль
struct Editor {
    filepath: Option<String>, // Путь к файлу (None, если файл новый). Используем Option, чтобы показать гибкость.
    current_text: String,     // Текущее содержимое документа
    history: Vec<String>,     // Стек для истории состояний (Undo)
    future: Vec<String>,      // Стек для отмененных состояний (Redo)
}

// --- 2. Методы Редактора (Editor Logic) ---
impl Editor {
    // Конструктор: Создает новый пустой редактор
    fn new() -> Self {
        Editor {
            filepath: None,
            current_text: String::new(),
            history: Vec::new(),
            future: Vec::new(),
        }
    }

    // Сохраняет текущее состояние текста в историю (для Undo/Redo)
    fn push_history(&mut self) {
      
        self.history.push(self.current_text.clone());
        // Любое новое действие очищает стек Redo
        self.future.clear(); 
    }

    // --- Задача 3: Отмена (Undo) ---
    fn undo(&mut self) {
        if let Some(previous_state) = self.history.pop() {
            // Текущее состояние отправляем в стек Redo
            self.future.push(self.current_text.clone());
            // Возвращаемся к предыдущему состоянию
            self.current_text = previous_state;
            println!("[СЛУЖЕБНОЕ]: Отменено (Undo).");
        } else {
            println!("[СЛУЖЕБНОЕ]: Нечего отменять.");
        }
    }

    // --- Задача 3: Повтор (Redo) ---
    fn redo(&mut self) {
        if let Some(future_state) = self.future.pop() {
            // Текущее состояние отправляем обратно в историю
            self.history.push(self.current_text.clone());
            // Переходим к повторенному состоянию
            self.current_text = future_state;
            println!("[СЛУЖЕБНОЕ]: Повторено (Redo).");
        } else {
            println!("[СЛУЖЕБНОЕ]: Нечего повторять.");
        }
    }
    
    // --- Задача 2: Открытие файла ---
    fn open_file(&mut self, path: String) -> Result<(), Box<dyn Error>> {
        println!("[СЛУЖЕБНОЕ]: Пытаемся открыть файл: {}", path);
        
        let contents = fs::read_to_string(&path)?; // Оператор ? для простой обработки ошибки I/O

        // Успешно открыли: обновляем состояние
        self.push_history(); // Сохраняем пустой документ в историю перед загрузкой
        self.current_text = contents;
        self.filepath = Some(path);
        
        println!("\n[УСПЕХ]: Файл загружен. Переключено на редактирование.");
        Ok(())
    }

    // --- Задача 2: Сохранение файла ---
    fn save_file(&self) -> Result<(), Box<dyn Error>> {
        // Мы используем 'if let' для извлечения пути, что показывает хорошее знание Rust
        if let Some(path) = &self.filepath {
            println!("[СЛУЖЕБНОЕ]: Сохраняем в файл: {}", path);
            fs::write(path, &self.current_text)?; // Оператор ? для обработки ошибки записи I/O
            println!("\n[УСПЕХ]: Файл успешно сохранен.");
            Ok(())
        } else {
        
            Err("Путь к файлу не установлен. Используйте команду 's <путь>'.".into())
        }
    }

    // --- Задача 4: Поиск текста ---
    fn find_text(&self, search_term: &str) {
        if search_term.is_empty() {
            println!("[ОШИБКА]: Введите непустой текст для поиска.");
            return;
        }

        let count = self.current_text.matches(search_term).count();
        
        println!("\n[ПОИСК]: Найдено {} совпадений для текста '{}'.", count, search_term);
      
    }
    
    // --- Задача 1: Отображение интерфейса и текста ---
    fn display(&self) {
        // Красивое отображение (насколько это возможно в консоли)
        let filename = self.filepath.as_deref().unwrap_or("БЕЗ ИМЕНИ");
        println!("\n=======================================================");
        println!("  Текстовый Редактор | Файл: {} | Символов: {}", filename, self.current_text.len());
        println!("=======================================================");
        
        // Выводим текст
    
        for (i, line) in self.current_text.lines().enumerate() {
            println!("{:4}| {}", i + 1, line);
        }
        
        println!("=======================================================");
        println!("Введите команду (например, 'o <путь>', 's', 'u', 'r', 'f <текст>') или текст для добавления.");
        println!("Команды: 'e' (редактировать/добавить), 'o' (открыть), 's' (сохранить), 'u' (undo), 'r' (redo), 'f' (поиск), 'q' (выход).");
        print!("> ");
        // Обязательно очищаем буфер вывода, чтобы prompt отобразился сразу
        let _ = io::stdout().flush(); 
    }
}


fn read_line() -> String {
    let mut input = String::new();
    // Игнорируем потенциальную ошибку чтения, используя unwrap()
    io::stdin().read_line(&mut input).unwrap(); 
    input.trim().to_string()
}
// --- 4. Главная функция: Цикл Редактирования ---
fn main() {
    let mut editor = Editor::new();
    
    // Главный цикл (имитация интерфейса)
    loop {
        editor.display();
        let input = read_line();
        let parts: Vec<&str> = input.splitn(2, ' ').collect();
        let command = parts[0].to_lowercase();
        
        let result: Result<(), Box<dyn Error>> = match command.as_str() {
            "q" => {
                println!("[ВЫХОД]: Программа завершена.");
                break;
            }
            "o" => { // Open (Открыть)
                if parts.len() < 2 {
                    Err("Нужен путь: o <путь_к_файлу>".into())
                } else {
                    editor.open_file(parts[1].to_string())
                }
            }
            "s" => { // Save (Сохранить)
                if parts.len() > 1 {
                    // Разрешаем сохранение в новый файл через команду 's <путь>'
                    editor.filepath = Some(parts[1].to_string());
                }
                editor.save_file()
            }
            "u" => { // Undo (Отмена)
                editor.undo();
                Ok(())
            }
            "r" => { // Redo (Повтор)
                editor.redo();
                Ok(())
            }
            "f" => { // Find (Поиск)
                if parts.len() < 2 {
                    Err("Нужен текст: f <текст_для_поиска>".into())
                } else {
                    editor.find_text(parts[1]);
                    Ok(())
                }
            }
            "e" => { // Edit (Редактирование/Добавление)
                println!("[РЕЖИМ РЕДАКТИРОВАНИЯ]: Введите текст. Введите 'КОНЕЦ' на новой строке для сохранения.");
                editor.push_history(); // Сохраняем состояние до начала редактирования
                
                let mut new_content = editor.current_text.clone();
                
                // Простой цикл для ввода текста
                loop {
                    let line = read_line();
                    if line == "КОНЕЦ" {
                        break;
                    }
                    new_content.push_str(&line);
                    new_content.push('\n'); // Добавляем перенос строки, как в текстовом редакторе
                }
                editor.current_text = new_content.trim_end().to_string(); // Удаляем лишний перенос
                println!("[СЛУЖЕБНОЕ]: Редактирование завершено. Состояние сохранено.");
                Ok(())
            }
            _ => {
                // Если команда не распознана
                eprintln!("[ОШИБКА]: Неизвестная команда: {}", command);
                Ok(())
            }
        };
        
        // Обработка ошибок, возвращенных из match
        if let Err(e) = result {
            eprintln!("\n ОШИБКА ДЕЙСТВИЯ: {}", e);
        }
    }
}