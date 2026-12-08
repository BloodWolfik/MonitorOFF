#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
mod win_api {
    use std::time::Duration;
    use windows::Win32::Foundation::{POINT, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SendMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
    };

    const MONITOR_OFF: isize = 2;
    const MONITOR_ON: isize = -1;

    pub fn turn_off_monitor_until_mouse_move() {
        unsafe {
            let _ = SendMessageW(
                HWND_BROADCAST,
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(MONITOR_OFF),
            );

            let mut last_pos = POINT::default();
            let _ = GetCursorPos(&mut last_pos);

            loop {
                std::thread::sleep(Duration::from_millis(200));
                let mut cur_pos = POINT::default();
                if GetCursorPos(&mut cur_pos).is_ok()
                    && (cur_pos.x != last_pos.x || cur_pos.y != last_pos.y)
                {
                    break;
                }
            }

            let _ = SendMessageW(
                HWND_BROADCAST,
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(MONITOR_ON),
            );
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum TimeUnit {
    Seconds,
    Minutes,
}

struct MonitorApp {
    value: u32,
    unit: TimeUnit,
    remaining_secs: Option<u32>,
    last_tick: Instant,
    bg_texture: Option<egui::TextureHandle>,
    config_file: PathBuf,
    monitor_off_triggered: bool,
}

impl MonitorApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config_dir = PathBuf::from(r"C:\Temp");
        let _ = fs::create_dir_all(&config_dir);
        let config_file = config_dir.join("bg_config.txt");

        let mut app = Self {
            value: 60,
            unit: TimeUnit::Seconds,
            remaining_secs: None,
            last_tick: Instant::now(),
            bg_texture: None,
            config_file,
            monitor_off_triggered: false,
        };

        if let Ok(saved) = fs::read_to_string(&app.config_file) {
            let trimmed = saved.trim().to_string();
            if !trimmed.is_empty() {
                app.load_background(&cc.egui_ctx, &trimmed);
            }
        }

        app
    }

    fn load_background(&mut self, ctx: &egui::Context, path_str: &str) {
        if let Ok(bytes) = fs::read(path_str) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let pixels = rgba.into_raw();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
                self.bg_texture = Some(ctx.load_texture(
                    "bg_image",
                    color_image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    fn start_countdown(&mut self) {
        let mult = match self.unit {
            TimeUnit::Seconds => 1,
            TimeUnit::Minutes => 60,
        };
        let total = self.value.saturating_mul(mult);
        if total > 0 {
            self.remaining_secs = Some(total);
            self.last_tick = Instant::now();
        }
    }

    fn cancel_countdown(&mut self) {
        self.remaining_secs = None;
    }
}

fn format_time(secs: u32) -> String {
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let rem_secs = secs % 60;
    if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, mins, rem_secs)
    } else {
        format!("{:02}:{:02}", mins, rem_secs)
    }
}

impl eframe::App for MonitorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.remaining_secs.is_some() {
            self.cancel_countdown();
        }

        if let Some(rem) = self.remaining_secs {
            ctx.request_repaint_after(Duration::from_millis(200));
            if self.last_tick.elapsed() >= Duration::from_secs(1) {
                self.last_tick += Duration::from_secs(1);
                if rem > 1 {
                    self.remaining_secs = Some(rem - 1);
                } else {
                    self.remaining_secs = None;
                    if !self.monitor_off_triggered {
                        self.monitor_off_triggered = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        thread::spawn(|| {
                            #[cfg(windows)]
                            win_api::turn_off_monitor_until_mouse_move();
                            std::process::exit(0);
                        });
                    }
                }
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::from_rgb(25, 25, 30)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();

                if let Some(tex) = &self.bg_texture {
                    egui::Image::new(tex)
                        .uv(egui::Rect::from_min_max(
                            egui::pos2(0.0, 0.0),
                            egui::pos2(1.0, 1.0),
                        ))
                        .paint_at(ui, rect);
                }

                // Верхняя панель: перетаскивание за любую свободную область заголовка
                let title_bar_rect = egui::Rect::from_min_size(
                    rect.min,
                    egui::vec2(rect.width() - 74.0, 32.0),
                );
                let drag_resp = ui.interact(
                    title_bar_rect,
                    ui.id().with("title_drag"),
                    egui::Sense::drag(),
                );
                if drag_resp.drag_started() || drag_resp.is_pointer_button_down_on() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("Monitor Off")
                            .strong()
                            .color(egui::Color32::WHITE),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new("x")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 120))
                            .min_size(egui::vec2(32.0, 28.0)),
                        );
                        if close_btn.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let min_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new("-")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 120))
                            .min_size(egui::vec2(32.0, 28.0)),
                        );
                        if min_btn.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });

                ui.add_space(78.0);

                ui.vertical_centered(|ui| {
                    if let Some(rem) = self.remaining_secs {
                        ui.label(
                            egui::RichText::new("Выключение монитора через:")
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        ui.label(
                            egui::RichText::new(format_time(rem))
                                .size(28.0)
                                .strong()
                                .color(egui::Color32::from_rgb(255, 80, 80)),
                        );
                        if ui.button("ОТМЕНА (Esc)").clicked() {
                            self.cancel_countdown();
                        }
                    } else {
                        egui::Frame::none()
                            .fill(egui::Color32::from_rgba_premultiplied(20, 20, 25, 195))
                            .inner_margin(10.0)
                            .rounding(6.0)
                            .show(ui, |ui| {
                                ui.set_max_width(185.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("Укажите время выключения")
                                            .size(12.0)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut self.value)
                                                .range(1..=86400),
                                        );
                                        egui::ComboBox::from_id_salt("unit_combo")
                                            .selected_text(match self.unit {
                                                TimeUnit::Seconds => "секунд",
                                                TimeUnit::Minutes => "минут",
                                            })
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut self.unit,
                                                    TimeUnit::Seconds,
                                                    "секунд",
                                                );
                                                ui.selectable_value(
                                                    &mut self.unit,
                                                    TimeUnit::Minutes,
                                                    "минут",
                                                );
                                            });
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("СТАРТ")
                                                        .strong()
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(egui::Color32::from_rgb(190, 45, 55)),
                                            )
                                            .clicked()
                                        {
                                            self.start_countdown();
                                        }
                                        if ui.button("Фон").clicked() {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .add_filter(
                                                    "Изображения",
                                                    &["png", "jpg", "jpeg", "bmp"],
                                                )
                                                .pick_file()
                                            {
                                                let p_str = path.to_string_lossy().to_string();
                                                self.load_background(ctx, &p_str);
                                                let _ = fs::write(&self.config_file, &p_str);
                                            }
                                        }
                                    });
                                });
                            });
                    }
                });
            });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Monitor Off")
            .with_inner_size([450.0, 270.0])
            .with_min_inner_size([260.0, 180.0])
            .with_decorations(false)
            .with_always_on_top(),
        ..Default::default()
    };

    eframe::run_native(
        "Monitor Off",
        options,
        Box::new(|cc| Ok(Box::new(MonitorApp::new(cc)))),
    )
}
