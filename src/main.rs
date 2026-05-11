#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;
use std::time::Duration;

use rfd::FileDialog;
use rodio::Player;
use rodio::Source;
use slint::ComponentHandle;
use slint::Image;
use slint::Rgba8Pixel;
use slint::SharedPixelBuffer;
use slint::Timer;
use slint::language::KeyEvent;
use slint::winit_030::EventResult;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::event::WindowEvent;

use crate::chip::Chip;
use crate::scheduler::FrequencyConversion;
use crate::scheduler::Scheduler;

slint::include_modules!();

mod buffer;
mod chip;
mod scheduler;

fn main() -> Result<(), slint::PlatformError> {
    let keymap = Rc::new(RefCell::new(HashMap::from([
        ("1", 0x1),
        ("2", 0x2),
        ("3", 0x3),
        ("4", 0xC),
        ("Q", 0x4),
        ("W", 0x5),
        ("E", 0x6),
        ("R", 0xD),
        ("A", 0x7),
        ("S", 0x8),
        ("D", 0x9),
        ("F", 0xE),
        ("Z", 0xA),
        ("X", 0x0),
        ("C", 0xB),
        ("V", 0xF),
    ])));

    let ui = AppWindow::new()?;
    let clocks = ClocksWindow::new()?;
    let chip = Rc::new(RefCell::new(Chip::new()));

    let scheduler_frequency = Duration::from_hz(100000); // Iterations of the scheduler per second
    let loop_frequency = Duration::from_hz(20); // Scheduler ticks to execute inside the slint scheduler per second
    let mut scheduler = Scheduler::new(scheduler_frequency);

    let mut handle =
        rodio::DeviceSinkBuilder::open_default_sink().expect("open default audio stream");
    handle.log_on_drop(false);
    let player = rodio::Player::connect_new(&handle.mixer());
    let beep = rodio::source::SquareWave::new(400.0).amplify(0.20);
    player.pause();
    player.append(beep);
    let player = Rc::new(RefCell::new(player));

    setup_events(&mut scheduler, &ui, &clocks, &chip, &keymap, &player);
    setup_clocks(&mut scheduler, &chip, &ui, &player);

    let inner_iterations =
        Duration::from_secs_f64(scheduler_frequency.as_secs_f64() / loop_frequency.as_secs_f64())
            .as_hz();
    let timer = Timer::default();
    timer.start(slint::TimerMode::Repeated, loop_frequency, move || {
        for _ in 0..inner_iterations {
            scheduler.tick();
        }
    });
    ui.run()
}

fn setup_events(
    scheduler: &mut Scheduler,
    ui: &AppWindow,
    clocks: &ClocksWindow,
    chip: &Rc<RefCell<Chip>>,
    keymap: &Rc<RefCell<HashMap<&'static str, u8>>>,
    player: &Rc<RefCell<Player>>,
) {
    ui.on_quit(move || {
        slint::quit_event_loop().unwrap();
    });

    let clocks_weak = clocks.as_weak();
    ui.on_open_clocks(move || {
        if let Some(clocks) = clocks_weak.upgrade() {
            // Due to a really weird bug in Slint on MacOS we are required to set the PhysicalSize width to 1px
            // less than what the Slint definition has
            clocks.window().set_size(slint::PhysicalSize::new(299, 370));
            clocks.show().unwrap();
        }
    });

    let chip_handle = chip.clone();
    let ui_weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, event| {
        match event {
            WindowEvent::DroppedFile(path) => {
                if let Ok(file) = fs::read(path.as_path()) {
                    let mut chip = Chip::new();
                    chip.memory[0x200..0x200 + file.len()].copy_from_slice(&file);
                    chip.running = true;
                    chip_handle.replace(chip);
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.set_is_running(true);
                    }
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });

    let chip_handle = chip.clone();
    let ui_weak = ui.as_weak();
    ui.on_load_rom(move || {
        let dialog = FileDialog::new()
            .add_filter("CHIP-8 ROM", &["ch8"])
            .add_filter("Any", &["*"])
            .set_directory("/")
            .pick_file();
        if let Some(file) = dialog {
            let file = fs::read(file).unwrap();
            let mut chip = Chip::new();
            chip.memory[0x200..0x200 + file.len()].copy_from_slice(&file);
            chip.running = true;
            chip_handle.replace(chip);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_running(true);
            }
        }
    });

    let keymap_handle = keymap.clone();
    let chip_handle = chip.clone();
    ui.on_key_pressed(move |e: KeyEvent| {
        let key_string = e.text.to_uppercase();
        let keymap = keymap_handle.borrow();
        if let Some(key) = keymap.get(key_string.as_str()) {
            chip_handle.borrow_mut().key_down(*key);
        }
    });

    let keymap_handle = keymap.clone();
    let chip_handle = chip.clone();
    ui.on_key_released(move |e: KeyEvent| {
        let key_string = e.text.to_uppercase();
        let keymap = keymap_handle.borrow();
        if let Some(key) = keymap.get(key_string.as_str()) {
            chip_handle.borrow_mut().key_up(*key);
        }
    });

    let changes_handle = scheduler.interval_changes.clone();
    let clocks_weak = clocks.as_weak();
    let player_handle = player.clone();
    clocks.on_apply(move || {
        if let Some(clocks) = clocks_weak.upgrade() {
            let mut changes = changes_handle.borrow_mut();
            let player = player_handle.borrow();
            changes.insert("cpu".into(), Duration::from_hz(clocks.get_cpu() as u32));
            changes.insert("draw".into(), Duration::from_hz(clocks.get_draw() as u32));
            changes.insert("delay".into(), Duration::from_hz(clocks.get_delay() as u32));
            player.clear();
            player.append(rodio::source::SquareWave::new(clocks.get_audio() as f32).amplify(0.20));
        }
    });
}

fn setup_clocks(
    scheduler: &mut Scheduler,
    chip: &Rc<RefCell<Chip>>,
    ui: &AppWindow,
    player: &Rc<RefCell<Player>>,
) {
    let chip_handle = chip.clone();
    scheduler.schedule_repeating(
        move || {
            let mut chip = chip_handle.borrow_mut();
            chip.fetch();
        },
        Duration::from_hz(700),
        "cpu".into(),
    );

    let mut pixel_buffer = SharedPixelBuffer::<Rgba8Pixel>::new(64, 32);
    let chip_handle = chip.clone();
    let ui_weak = ui.as_weak();
    scheduler.schedule_repeating(
        move || {
            let chip = chip_handle.borrow_mut();
            let pixels = pixel_buffer.make_mut_bytes();
            let frame_buffer = &chip.frame_buffer;
            let canvas = frame_buffer.squash();

            for x in 0..64 {
                for y in 0..32 {
                    let is_on = canvas[x][y];
                    let color: u8 = if is_on { 255 } else { 0 };

                    let index = (y as usize * 64 as usize + x as usize) * 4;
                    pixels[index] = color; // R
                    pixels[index + 1] = color; // G
                    pixels[index + 2] = color; // B
                    pixels[index + 3] = 255; // A
                }
            }

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_display_buffer(Image::from_rgba8(pixel_buffer.clone()));
            }
        },
        Duration::from_hz(60),
        "draw".into(),
    );

    let chip_handle = chip.clone();
    scheduler.schedule_repeating(
        move || {
            let mut chip = chip_handle.borrow_mut();
            chip.tick_delay();
        },
        Duration::from_hz(60),
        "delay".into(),
    );

    let player_handle = player.clone();
    let chip_handle = chip.clone();
    scheduler.schedule_repeating(
        move || {
            let mut chip = chip_handle.borrow_mut();
            let player = player_handle.borrow();
            chip.tick_audio();
            if chip.sound_timer > 0 {
                player.play();
            } else {
                player.pause();
            }
        },
        Duration::from_hz(60),
        "audio".into(),
    );
}
