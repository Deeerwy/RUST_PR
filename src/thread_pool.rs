use std::sync::{Arc, Mutex};
use std::thread;

/// Тип задачи: замыкание, которое можно отправить между потоками
type Job = Box<dyn FnOnce() + Send + 'static>;

/// Простой пул потоков для параллельной обработки задач
pub struct ThreadPool {
    /// Хранит дескрипторы рабочих потоков
    workers: Vec<Worker>,
    /// Канал отправки задач в пул
    sender: Option<std::sync::mpsc::Sender<Job>>,
}

impl ThreadPool {
    /// Создаёт новый пул потоков с заданным числом воркеров
    ///
    /// # Аргументы
    /// * `size` - количество потоков в пуле (минимум 1)
    pub fn new(size: usize) -> Self {
        assert!(size > 0, "Размер пула потоков должен быть больше 0");

        let (sender, receiver) = std::sync::mpsc::channel::<Job>();
        // Оборачиваем приёмник в Arc<Mutex<>> для совместного доступа из потоков
        let receiver = Arc::new(Mutex::new(receiver));

        let mut workers = Vec::with_capacity(size);
        for id in 0..size {
            workers.push(Worker::new(id, Arc::clone(&receiver)));
        }

        Self {
            workers,
            sender: Some(sender),
        }
    }

    /// Отправляет задачу на выполнение в пул
    pub fn execute<F>(&self, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let job = Box::new(f);
        self.sender
            .as_ref()
            .expect("Пул потоков уже завершил работу")
            .send(job)
            .expect("Не удалось отправить задачу в пул потоков");
    }
}

impl Drop for ThreadPool {
    /// При удалении пула закрываем канал и дожидаемся завершения всех потоков
    fn drop(&mut self) {
        // Закрываем отправитель — воркеры получат сигнал завершения
        drop(self.sender.take());

        for worker in &mut self.workers {
            println!("Завершение воркера {}", worker.id);
            if let Some(thread) = worker.thread.take() {
                thread.join().expect("Не удалось завершить поток воркера");
            }
        }
    }
}

/// Рабочий поток пула
struct Worker {
    id: usize,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    /// Создаёт нового воркера и запускает его в отдельном потоке
    fn new(id: usize, receiver: Arc<Mutex<std::sync::mpsc::Receiver<Job>>>) -> Self {
        let thread = thread::spawn(move || loop {
            // Получаем задачу из канала
            let message = receiver
                .lock()
                .expect("Мьютекс приёмника отравлен")
                .recv();

            match message {
                Ok(job) => {
                    println!("Воркер {id}: получена задача, выполняем...");
                    job(); // Выполняем задачу
                }
                Err(_) => {
                    // Канал закрыт — завершаем воркер
                    println!("Воркер {id}: канал закрыт, завершение работы.");
                    break;
                }
            }
        });

        Self {
            id,
            thread: Some(thread),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_thread_pool_executes_tasks() {
        let pool = ThreadPool::new(4);
        let counter = Arc::new(AtomicUsize::new(0));

        for _ in 0..8 {
            let counter_clone = Arc::clone(&counter);
            pool.execute(move || {
                counter_clone.fetch_add(1, Ordering::SeqCst);
            });
        }

        // Даём время потокам завершиться
        drop(pool);
        assert_eq!(counter.load(Ordering::SeqCst), 8);
    }

    #[test]
    #[should_panic]
    fn test_thread_pool_zero_size_panics() {
        let _ = ThreadPool::new(0);
    }
}
