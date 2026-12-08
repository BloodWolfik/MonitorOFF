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

fn draw_top_bar_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id_salt: &str,
    symbol: &str,
) -> bool {
    let resp = ui.interact(rect, ui.id().with(id_salt), egui::Sense::click());
    let bg = if resp.hovered() {
        egui::Color32::from_rgba_premultiplied(90, 90, 100, 170)
    } else {
        egui::Color32::from_rgba_premultiplied(20, 20, 25, 110)
    };
    ui.painter().rect_filled(rect, 0.0, bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        symbol,
        egui::FontId::proportional(15.0),
        egui::Color32::WHITE,
    );
    resp.clicked()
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
                let win_rect = ui.max_rect();

                // 1. Фон на всё окно
                if let Some(tex) = &self.bg_texture {
                    egui::Image::new(tex)
                        .uv(egui::Rect::from_min_max(
                            egui::pos2(0.0, 0.0),
                            egui::pos2(1.0, 1.0),
                        ))
                        .paint_at(ui, win_rect);
                }

                // 2. Зона перетаскивания окна за верхнюю полосу (кроме кнопок справа)
                let btn_w = 36.0;
                let btn_h = 32.0;
                let drag_rect = egui::Rect::from_min_size(
                    win_rect.min,
                    egui::vec2((win_rect.width() - btn_w * 2.0).max(0.0), btn_h),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    ui.id().with("titlebar_drag"),
                    egui::Sense::drag(),
                );
                if drag_resp.drag_started() || drag_resp.is_pointer_button_down_on() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Заголовок "Monitor Off" слева вверху
                let title_pos = egui::pos2(win_rect.left() + 12.0, win_rect.top() + 8.0);
                ui.painter().text(
                    title_pos,
                    egui::Align2::LEFT_TOP,
                    "Monitor Off",
                    egui::FontId::proportional(14.5),
                    egui::Color32::WHITE,
                );

                // Кнопки "-" и "×" в правом верхнем углу
                let min_rect = egui::Rect::from_min_size(
                    egui::pos2(win_rect.right() - btn_w * 2.0, win_rect.top()),
                    egui::vec2(btn_w, btn_h),
                );
                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(win_rect.right() - btn_w, win_rect.top()),
                    egui::vec2(btn_w, btn_h),
                );

                if draw_top_bar_button(ui, min_rect, "btn_min", "-") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if draw_top_bar_button(ui, close_rect, "btn_close", "×") {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                // 3. Нижняя панель настроек или обратного отсчёта по центру внизу
                if let Some(rem) = self.remaining_secs {
                    let timer_rect = egui::Rect::from_min_size(
                        egui::pos2(win_rect.center().x - 160.0, win_rect.bottom() - 108.0),
                        egui::vec2(320.0, 92.0),
                    );
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_premultiplied(20, 20, 25, 195))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .rounding(4.0)
                        .show_inside(ui, |ui| {
                            ui.set_clip_rect(timer_rect);
                            ui.allocate_ui_at_rect(timer_rect, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("Выключение монитора через:")
                                            .size(12.5)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    );
                                    ui.label(
                                        egui::RichText::new(format_time(rem))
                                            .size(26.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(255, 80, 80)),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("ОТМЕНА (Esc)")
                                                    .size(11.5)
                                                    .strong()
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .fill(egui::Color32::from_rgb(65, 65, 75))
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        self.cancel_countdown();
                                    }
                                });
                            });
                        });
                } else {
                    let panel_w = 198.0;
                    let panel_h = 84.0;
                    let panel_rect = egui::Rect::from_min_size(
                        egui::pos2(
                            win_rect.center().x - panel_w * 0.5,
                            win_rect.bottom() - panel_h - 14.0,
                        ),
                        egui::vec2(panel_w, panel_h),
                    );

                    ui.painter().rect_filled(
                        panel_rect,
                        2.0,
                        egui::Color32::from_rgba_premultiplied(22, 22, 27, 215),
                    );

                    let inner_rect = panel_rect.shrink2(egui::vec2(10.0, 6.0));
                    ui.allocate_ui_at_rect(inner_rect, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("Укажите время выключения")
                                    .size(12.5)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            );
                            ui.add_space(5.0);

                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [62.0, 22.0],
                                    egui::DragValue::new(&mut self.value).range(1..=86400),
                                );
                                ui.add_sized(
                                    [86.0, 22.0],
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
                                        })
                                        .response,
                                );
                            });

                            ui.add_space(5.0);

                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized(
                                        [76.0, 24.0],
                                        egui::Button::new(
                                            egui::RichText::new("СТАРТ")
                                                .size(12.0)
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(190, 45, 55))
                                        .rounding(0.0)
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    self.start_countdown();
                                }

                                if ui
                                    .add_sized(
                                        [76.0, 24.0],
                                        egui::Button::new(
                                            egui::RichText::new("Фон")
                                                .size(12.0)
                                                .color(egui::Color32::from_rgb(225, 225, 232)),
                                        )
                                        .fill(egui::Color32::from_rgb(58, 58, 66))
                                        .rounding(0.0)
                                        .frame(false),
                                    )
                                    .clicked()
                                {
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
