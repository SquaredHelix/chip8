use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use std::time::Instant;

pub struct Task {
    function: Box<dyn FnMut()>,
    repeating: bool,
    pub interval: Duration,
    next_run: Instant,
    pub tag: String,
}
impl Task {
    fn new<F>(function: F, repeating: bool, interval: Duration, tag: String) -> Task
    where
        F: FnMut() + 'static,
    {
        Task {
            function: Box::new(function),
            repeating,
            interval,
            next_run: Instant::now() + interval,
            tag,
        }
    }
}

pub struct Scheduler {
    tasks: VecDeque<Task>,
    pub interval_changes: Rc<RefCell<HashMap<String, Duration>>>,
    tick_frequency: Duration,
}
impl Scheduler {
    pub fn new(tick_frequency: Duration) -> Scheduler {
        Scheduler {
            tasks: VecDeque::new(),
            interval_changes: Rc::new(RefCell::new(HashMap::new())),
            tick_frequency,
        }
    }

    pub fn _schedule<F>(&mut self, func: F, interval: Duration, tag: String)
    where
        F: FnMut() + 'static,
    {
        let task = Task::new(func, false, interval, tag);
        self.tasks.push_back(task);
    }

    pub fn schedule_repeating<F>(&mut self, func: F, interval: Duration, tag: String)
    where
        F: FnMut() + 'static,
    {
        let task = Task::new(func, true, interval, tag);
        self.tasks.push_back(task);
    }

    pub fn _start(&mut self) {
        loop {
            self.tick();
        }
    }

    pub fn tick(&mut self) {
        let tasks = &mut self.tasks;
        let now = Instant::now();
        for _ in 0..tasks.len() {
            if let Some(mut task) = tasks.pop_front() {
                {
                    let changes_ptr = self.interval_changes.clone();
                    let interval_changes = changes_ptr.borrow_mut();
                    if let Some(duration) = interval_changes.get(&task.tag) {
                        task.interval = *duration;
                    }
                }
                if now >= task.next_run {
                    (task.function)();
                    task.next_run += task.interval;
                    if task.repeating {
                        tasks.push_back(task);
                    }
                } else {
                    tasks.push_back(task);
                }
            }
        }
        let elapsed = now.elapsed();
        if elapsed < self.tick_frequency {
            //thread::sleep(self.tick_frequency - elapsed);
        }
    }
}

pub trait FrequencyConversion {
    fn from_hz(frequency: u32) -> Duration;
    fn as_hz(&self) -> u32;
}
impl FrequencyConversion for Duration {
    fn from_hz(frequency: u32) -> Duration {
        Duration::from_secs_f64(1.0 / frequency as f64)
    }
    fn as_hz(&self) -> u32 {
        (1.0 / self.as_secs_f64()) as u32
    }
}
