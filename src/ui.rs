//! Stateless rendering of telemetry and editing of the caller's configuration.
//! No network requests, timers, or platform handles are owned by this view.
use crate::{config::Config, engine::Snapshot, model::Reading, style::*};
use eframe::egui::{self, *};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
};

#[derive(Default)]
pub struct UiState {
    pub page: usize,
    metric: usize,
    json: String,
    path: String,
    notice: String,
    delete: bool,
}

#[derive(Clone, Copy)]
struct Lang(bool);
impl Lang {
    fn t<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        if self.0 { en } else { ru }
    }
    fn seconds(self, n: u64) -> String {
        format!("{n} {}", self.t("с", "s"))
    }
    fn status(self, s: &Snapshot) -> &'static str {
        if !s.online && !s.stale {
            if s.error.is_empty() {
                self.t("Ожидание", "Waiting")
            } else {
                self.t("Нет связи", "Offline")
            }
        } else if s.stale {
            self.t("Данные устарели", "Stale data")
        } else {
            self.t("Подключено", "Online")
        }
    }
}

fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(64, 213, 173)
    } else {
        Color32::from_rgb(2, 115, 96)
    }
}
fn muted(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(160, 175, 193)
    } else {
        Color32::from_rgb(84, 100, 118)
    }
}
fn surface(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(34, 41, 52)
    } else {
        Color32::WHITE
    }
}
fn base(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(22, 28, 37)
    } else {
        Color32::from_rgb(241, 245, 249)
    }
}
fn rgb([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(12.).color(muted(ui)));
}
fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(surface(ui))
        .corner_radius(10)
        .inner_margin(13)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}
fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).strong().size(15.));
    ui.add_space(2.);
}
fn setting(ui: &mut Ui, key: &str, contents: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = ui.available_width() * 0.43;
        ui.allocate_ui_with_layout(
            vec2(width, 22.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.add(Label::new(key).wrap());
            },
        );
        contents(ui);
    });
}
fn choice(ui: &mut Ui, key: &str, current: &mut u8, names: &[&str]) {
    setting(ui, key, |ui| {
        ComboBox::from_id_salt(key)
            .width(ui.available_width().min(242.))
            .selected_text(names.get(*current as usize).copied().unwrap_or("—"))
            .show_ui(ui, |ui| {
                for (idx, name) in names.iter().enumerate() {
                    ui.selectable_value(current, idx as u8, *name);
                }
            });
    });
}
fn number<T: egui::emath::Numeric>(
    ui: &mut Ui,
    key: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
) {
    setting(ui, key, |ui| {
        ui.add(
            DragValue::new(value)
                .range(range)
                .speed(if T::INTEGRAL { 1. } else { 0.1 })
                .suffix(suffix),
        );
    });
}
fn color(ui: &mut Ui, key: &str, value: &mut Rgb) {
    setting(ui, key, |ui| {
        ui.color_edit_button_srgb(value);
    });
}

fn general(ui: &mut Ui, c: &mut Config, l: Lang) {
    card(ui, |ui| {
        setting(ui, l.t("Язык", "Language"), |ui| {
            ui.selectable_value(&mut c.english, false, "Русский");
            ui.selectable_value(&mut c.english, true, "English");
        });
        choice(
            ui,
            l.t("Тема", "Theme"),
            &mut c.theme,
            &[
                l.t("Системная", "System"),
                l.t("Светлая", "Light"),
                l.t("Тёмная", "Dark"),
            ],
        );
        ui.separator();
        ui.checkbox(
            &mut c.autostart,
            l.t("Запускать при входе в систему", "Launch at login"),
        );
        ui.checkbox(&mut c.hidden, l.t("Скрыть виджет", "Hide widget"));
        if c.hidden {
            c.tray = true;
        }
        ui.add_enabled(
            !c.hidden,
            Checkbox::new(
                &mut c.tray,
                l.t("Показывать значок в трее", "Show tray icon"),
            ),
        );
        hint(
            ui,
            l.t(
                "Скрытый виджет можно вернуть через меню значка в трее.",
                "Restore the hidden widget from its tray menu.",
            ),
        );
    });
    card(ui, |ui| {
        heading(ui, l.t("Расположение", "Position"));
        number(ui, l.t("Монитор", "Monitor"), &mut c.monitor, 0..=31, "");
        hint(ui,l.t("0 — основной дисплей. Остальные номера соответствуют дополнительным панелям задач.","0 is the primary display. Other indices select secondary taskbars."));
        setting(ui, l.t("Положение", "Anchor"), |ui| {
            ui.selectable_value(&mut c.left, false, l.t("У трея", "Near tray"));
            ui.selectable_value(&mut c.left, true, l.t("Слева", "Left"));
        });
        number(
            ui,
            l.t("Смещение по горизонтали", "Horizontal offset"),
            &mut c.x,
            -8192..=8192,
            " px",
        );
        number(
            ui,
            l.t("Смещение по вертикали", "Vertical offset"),
            &mut c.y,
            -1024..=1024,
            " px",
        );
        hint(
            ui,
            l.t(
                "Размер и положение ограничены свободным местом на панели задач.",
                "Size and position are constrained by the free space on the taskbar.",
            ),
        );
    });
}

fn connection(ui: &mut Ui, c: &mut Config, s: &Snapshot, l: Lang) -> bool {
    let a = &mut c.connection;
    let mut test = false;
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(l.status(s))
                    .strong()
                    .color(if s.online && !s.stale {
                        accent(ui)
                    } else {
                        muted(ui)
                    }),
            );
            if let Some(age) = s.age {
                hint(
                    ui,
                    format!(
                        "{} {}",
                        l.t("С последнего ответа прошло", "Time since last reply"),
                        l.seconds(age)
                    ),
                );
            }
        });
        if !s.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &s.error);
        }
        ui.checkbox(
            &mut a.demo,
            l.t(
                "Демонстрация без подключения к инвертору",
                "Simulate without contacting the inverter",
            ),
        );
        ui.add_enabled_ui(!a.demo, |ui| {
            ui.separator();
            heading(ui, "Solarman V5  /  Modbus RTU");
            setting(ui, l.t("IP-адрес логгера", "Logger IP"), |ui| {
                ui.add(TextEdit::singleline(&mut a.ip).char_limit(45));
            });
            number(ui, l.t("Порт TCP", "TCP port"), &mut a.port, 1..=65535, "");
            number(
                ui,
                l.t("Серийный номер логгера", "Logger serial"),
                &mut a.serial,
                0..=u32::MAX,
                "",
            );
            hint(
                ui,
                l.t(
                    "Укажите номер с наклейки логгера. Нажмите на число для ввода с клавиатуры.",
                    "Use the serial printed on the logger. Click the number to type it.",
                ),
            );
            ui.scope(|ui| number(ui, "Modbus ID", &mut a.slave, 1..=247, ""))
                .response
                .on_hover_text(l.t(
                    "Адрес инвертора на шине Modbus. Для одного инвертора обычно 1.",
                    "Inverter address on the Modbus bus. Usually 1 for a single inverter.",
                ));
            ui.scope(|ui| {
                number(
                    ui,
                    l.t("Тайм-аут", "Timeout"),
                    &mut a.timeout,
                    1..=30,
                    l.t(" с", " s"),
                )
            })
            .response
            .on_hover_text(l.t(
                "Время ожидания ответа от логгера. Увеличьте при медленном Wi-Fi.",
                "Maximum wait for the logger response. Increase on slow Wi-Fi.",
            ));
            ui.checkbox(
                &mut a.reconnect,
                l.t(
                    "Автоматически восстанавливать связь",
                    "Automatically reconnect",
                ),
            );
            test = ui
                .button(l.t("Проверить соединение", "Test connection"))
                .clicked();
        });
    });
    card(ui, |ui| {
        heading(ui, l.t("Интервал опроса", "Poll interval"));
        ui.horizontal_wrapped(|ui| {
            for seconds in [1, 2, 3, 5, 10, 30] {
                ui.selectable_value(&mut a.interval, seconds, l.seconds(seconds));
            }
        });
        hint(
            ui,
            l.t(
                "Оптимально 5 с. При частых ошибках увеличьте интервал.",
                "5 s is recommended. Increase the interval if errors occur frequently.",
            ),
        );
    });
    test
}

fn battery(ui: &mut Ui, c: &mut Config, l: Lang) {
    let b = &mut c.battery;
    card(ui, |ui| {
        heading(ui, l.t("Пределы заряда", "Charge limits"));
        number(
            ui,
            l.t("Номинальная ёмкость", "Rated capacity"),
            &mut b.capacity,
            0.1..=10000.,
            " kWh",
        );
        number(
            ui,
            l.t("Минимальный SOC", "Minimum SOC"),
            &mut b.min_soc,
            0.0..=b.max_soc - 1.,
            " %",
        );
        number(
            ui,
            l.t("Максимальный SOC", "Maximum SOC"),
            &mut b.max_soc,
            b.min_soc + 1.0..=100.,
            " %",
        );
        hint(ui,l.t("Пределы используются только для оценки энергии и времени. Настройки инвертора не меняются.","These limits are local estimates only. Inverter settings stay unchanged."));
    });
    card(ui, |ui| {
        heading(ui, l.t("Расчёт автономности", "Runtime estimate"));
        ui.radio_value(
            &mut b.use_load,
            false,
            l.t("По мощности разряда батареи", "Use battery discharge power"),
        );
        ui.radio_value(
            &mut b.use_load,
            true,
            l.t("По потреблению дома", "Use household load"),
        );
        ui.add_enabled_ui(b.use_load, |ui| {
            number(
                ui,
                l.t("КПД инвертора", "Inverter efficiency"),
                &mut b.efficiency,
                1.0..=100.,
                " %",
            );
        });
        hint(ui,l.t("КПД учитывается только для нагрузки переменного тока. Время зарядки рассчитывается по мощности батареи.","Efficiency applies to AC loads only. Charge time uses actual battery power."));
        ui.separator();
        heading(ui, l.t("Усреднение мощности", "Power averaging"));
        ui.horizontal_wrapped(|ui| {
            for seconds in [30, 60, 300, 900] {
                let label = if seconds < 60 {
                    l.seconds(seconds)
                } else {
                    format!("{} {}", seconds / 60, l.t("мин", "min"))
                };
                ui.selectable_value(&mut b.average, seconds, label);
            }
        });
    });
}
fn alerts(ui: &mut Ui, c: &mut Config, l: Lang) {
    let a = &mut c.alerts;
    card(ui, |ui| {
        heading(ui, l.t("Городская сеть", "Utility grid"));
        ui.checkbox(&mut a.grid_off, l.t("Отключение сети", "Grid failure"));
        ui.checkbox(&mut a.grid_on, l.t("Восстановление сети", "Grid restored"));
        ui.separator();
        heading(ui, l.t("Батарея", "Battery"));
        ui.checkbox(&mut a.low, l.t("Низкий заряд", "Low charge"));
        number(
            ui,
            l.t("Нижний порог", "Low threshold"),
            &mut a.threshold,
            0.0..=100.,
            " %",
        );
        ui.checkbox(
            &mut a.full,
            format!(
                "{} ({}%)",
                l.t("Заряд достиг максимума", "Maximum charge reached"),
                c.battery.max_soc
            ),
        );
        hint(
            ui,
            l.t(
                "Верхний порог настраивается в разделе «Батарея».",
                "Set the maximum SOC on the Battery page.",
            ),
        );
        ui.separator();
        heading(ui, l.t("Подключение к логгеру", "Logger connection"));
        ui.checkbox(&mut a.lost, l.t("Связь потеряна", "Connection lost"));
        ui.checkbox(
            &mut a.restored,
            l.t("Связь восстановлена", "Connection restored"),
        );
    });
}

fn sample(id: usize, r: &Reading) -> Option<f32> {
    match id {
        0 => r.soc,
        6 => r.battery,
        10 => r.grid.map(|v| if v { 1. } else { 0. }),
        13 => r.load,
        _ => None,
    }
    .map(|v| v as _)
}

fn chart(ui: &mut Ui, id: usize, s: &Snapshot, color: Color32, _l: Lang) {
    let (outer, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
    if !ui.is_rect_visible(outer) {
        return;
    }
    let area = outer.shrink(2.);
    let p = ui.painter();
    let stroke = Stroke::new(1., muted(ui).gamma_multiply(0.23));
    for k in 0..=4 {
        let x = area.left() + area.width() * (k as f32 / 4.);
        p.vline(x, area.y_range(), stroke);
    }
    p.hline(area.x_range(), area.bottom(), stroke);
    let (lo, hi) = match id {
        0 => (0., 100.),
        10 => (0., 1.),
        _ => s
            .history
            .iter()
            .filter_map(|(_, r)| sample(id, r))
            .fold((0_f32, 1_f32), |(a, b), v| (a.min(v), b.max(v))),
    };
    let y = |v: f32| area.bottom() - area.height() * ((v - lo) / (hi - lo));
    if lo < 0. {
        p.hline(area.x_range(), y(0.), stroke);
    }
    let mut last: Option<Pos2> = None;
    let mut line = Vec::new();
    let mut selected = None;
    let hover = response.hover_pos();
    let mut nearest = f32::MAX;
    for &(age, ref r) in &s.history {
        if let Some(v) = sample(id, r) {
            let point = pos2(area.right() - area.width() * (age as f32 / 3600.), y(v));
            if let Some(mouse) = hover {
                let dx = (point.x - mouse.x).abs();
                if dx < nearest {
                    nearest = dx;
                    selected = Some((age, point, v));
                }
            }
            if id == 10
                && let Some(prev) = last
                && prev.y != point.y
            {
                line.push(pos2(point.x, prev.y));
            }
            line.push(point);
            last = Some(point);
        } else if !line.is_empty() {
            if let Some(prev) = last {
                p.circle_filled(prev, 1.8, color);
            }
            p.add(Shape::line(
                std::mem::take(&mut line),
                Stroke::new(1.8, color),
            ));
            last = None;
        }
    }
    if let Some(pt) = last {
        p.add(Shape::line(line, Stroke::new(1.8, color)));
        p.circle_filled(pt, 2.5, color);
    }
    if let Some((age, pt, v)) = selected {
        p.circle_filled(pt, 3.5, color);
        let value = match id {
            0 => format!("{v:.0}%"),
            10 => {
                if v > 0. {
                    "ON".to_owned()
                } else {
                    "OFF".to_owned()
                }
            }
            _ => format!("{v:.0} W"),
        };
        response.on_hover_text(format!("−{}:{:02}   {value}", age / 60, age % 60));
    }
}

fn stats(ui: &mut Ui, c: &Config, s: &Snapshot, l: Lang) {
    let display = |id| {
        let (v, u) = format_metric(id, c, s);
        format!("{v} {u}")
    };
    let colors = if ui.visuals().dark_mode {
        [
            [61, 210, 178],
            [108, 177, 250],
            [247, 175, 87],
            [164, 165, 252],
        ]
    } else {
        [[0, 126, 99], [26, 100, 185], [174, 89, 3], [96, 88, 198]]
    };
    if s.stale || !s.error.is_empty() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            l.t(
                "Нет свежих данных. Откройте раздел «Подключение» для диагностики.",
                "No fresh data. See Connection for diagnostics.",
            ),
        );
    }
    hint(
        ui,
        l.t(
            "За последний час   ·   Наведите курсор на график для просмотра значений",
            "Last hour   ·   Hover over a chart to inspect samples",
        ),
    );
    for row in [[0, 13], [6, 10]] {
        ui.columns(2, |cols| {
            for (column, id) in cols.iter_mut().zip(row) {
                card(column, |ui| {
                    let idx = match id {
                        0 => 0,
                        13 => 1,
                        6 => 2,
                        _ => 3,
                    };
                    let color = if s.stale {
                        muted(ui)
                    } else if id == 6 && s.reading.charging() {
                        rgb(colors[0])
                    } else if id == 10 && s.reading.grid == Some(false) {
                        ui.visuals().error_fg_color
                    } else {
                        rgb(colors[idx])
                    };
                    ui.horizontal_wrapped(|ui| {
                        let name = match id {
                            0 => l.t("Заряд", "SOC"),
                            13 => l.t("Дом", "Load"),
                            6 => l.t("Батарея", "Battery"),
                            _ => l.t("Сеть", "Grid"),
                        };
                        ui.label(RichText::new(name).color(muted(ui)).size(13.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(display(id)).color(color).strong().size(18.));
                        });
                    });
                    chart(ui, id, s, color, l);
                });
            }
        });
    }
    card(ui, |ui| {
        let ids = [1, 3, 2, 4, 5, 9, 7, 8, 14, 11, 12, 18, 15, 16, 17];
        for row in ids.chunks(3) {
            ui.columns(3, |cols| {
                for (ui, &id) in cols.iter_mut().zip(row) {
                    ui.spacing_mut().item_spacing.y = 1.;
                    ui.add(
                        Label::new(RichText::new(title(id, l.0)).size(12.).color(muted(ui)))
                            .truncate(),
                    );
                    ui.label(RichText::new(display(id)).size(15.).strong());
                }
            });
        }
    });
    hint(
        ui,
        l.t(
            "≈ Оценка по SOC и средней мощности. Прочерк означает отсутствие данных.",
            "≈ Estimate based on SOC and average power. A dash indicates missing data.",
        ),
    );
}

fn layouts(l: Lang) -> [&'static str; 4] {
    [
        l.t("Две строки", "Two rows"),
        l.t("Одна строка", "One row"),
        l.t("Компактно", "Compact"),
        l.t("Индивидуально", "Per metric"),
    ]
}
fn appearance(ui: &mut Ui, c: &mut Config, l: Lang) {
    let p = c.profile_mut();
    card(ui, |ui| {
        heading(ui, l.t("Компоновка", "Layout"));
        choice(ui, l.t("Режим", "Mode"), &mut p.layout, &layouts(l));
        setting(ui, l.t("Масштаб", "Scale"), |ui| {
            ui.add(Slider::new(&mut p.scale, 50.0..=200.).integer().suffix("%"));
        });
        choice(
            ui,
            l.t("Выравнивание", "Alignment"),
            &mut p.align,
            &[
                l.t("Слева", "Left"),
                l.t("По центру", "Center"),
                l.t("Справа", "Right"),
            ],
        );
        number(
            ui,
            l.t("Ширина", "Width"),
            &mut p.width,
            0.0..=p.max_width,
            " px",
        );
        number(
            ui,
            l.t("Высота", "Height"),
            &mut p.height,
            0.0..=400.,
            " px",
        );
        hint(
            ui,
            l.t(
                "Нулевой размер означает автоматический подбор.",
                "Zero selects automatic sizing.",
            ),
        );
        number(
            ui,
            l.t("Мин. ширина", "Min width"),
            &mut p.min_width,
            0.0..=p.max_width,
            " px",
        );
        number(
            ui,
            l.t("Макс. ширина", "Max width"),
            &mut p.max_width,
            p.min_width.max(40.)..=8192.,
            " px",
        );
        number(
            ui,
            l.t("Между показателями", "Metric spacing"),
            &mut p.gap,
            0.0..=100.,
            " px",
        );
        number(
            ui,
            l.t("Между строками", "Row spacing"),
            &mut p.row_gap,
            0.0..=100.,
            " px",
        );
        number(
            ui,
            l.t("Внутренний отступ", "Padding"),
            &mut p.padding,
            0.0..=100.,
            " px",
        );
    });
    card(ui, |ui| {
        heading(ui, l.t("Шрифт", "Font"));
        setting(ui, l.t("Семейство", "Family"), |ui| {
            ui.add(TextEdit::singleline(&mut p.font).char_limit(31));
        });
        ui.horizontal_wrapped(|ui| {
            for font in [
                "Segoe UI", "Calibri", "Arial", "Verdana", "Consolas", "Tahoma",
            ] {
                if ui.selectable_label(p.font == font, font).clicked() {
                    p.font = font.into();
                }
            }
        });
        number(ui, l.t("Толщина", "Weight"), &mut p.weight, 100..=1000, "");
        for (i, label) in [
            l.t("Название", "Label"),
            l.t("Значение", "Value"),
            l.t("Единицы", "Unit"),
        ]
        .iter()
        .enumerate()
        {
            number(ui, label, &mut p.sizes[i], 6.0..=96., " px");
        }
        ui.checkbox(
            &mut p.auto_text,
            l.t("Цвет текста по теме системы", "Automatic text colors"),
        );
        let mut colors = p.items.first().map(|it| it.colors).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (i, (key, color)) in [
                l.t("Название", "Label"),
                l.t("Значение", "Value"),
                l.t("Единицы", "Unit"),
            ]
            .iter()
            .zip(&mut colors)
            .enumerate()
            {
                ui.label(*key);
                if ui.color_edit_button_srgb(color).changed() {
                    p.auto_text = false;
                    for item in &mut p.items {
                        item.colors[i] = *color;
                    }
                }
            }
        });
        if ui
            .button(l.t(
                "Применить шрифт и цвета ко всем",
                "Apply font and colors to all",
            ))
            .clicked()
        {
            for item in &mut p.items {
                item.size = 0.;
                item.colors = colors;
            }
        }
        hint(
            ui,
            l.t(
                "Общие цвета берутся из первого показателя. Условная окраска имеет приоритет.",
                "Shared colors start with the first metric. Conditional colors take precedence.",
            ),
        );
    });
    card(ui, |ui| {
        heading(ui, l.t("Фон и линии", "Background and lines"));
        ui.checkbox(
            &mut p.transparent,
            l.t("Прозрачный фон", "Transparent background"),
        );
        ui.add_enabled_ui(!p.transparent, |ui| {
            color(ui, l.t("Цвет фона", "Background"), &mut p.background);
        });
        number(
            ui,
            l.t("Непрозрачность", "Opacity"),
            &mut p.opacity,
            15..=255,
            " / 255",
        );
        number(
            ui,
            l.t("Скругление", "Corner radius"),
            &mut p.radius,
            0.0..=100.,
            " px",
        );
        number(
            ui,
            l.t("Толщина разделителей", "Divider width"),
            &mut p.divider,
            0.0..=100.,
            " px",
        );
        color(ui, l.t("Разделители", "Dividers"), &mut p.divider_color);
        number(
            ui,
            l.t("Толщина границы", "Border width"),
            &mut p.border,
            0.0..=100.,
            " px",
        );
        color(ui, l.t("Граница", "Border"), &mut p.border_color);
    });
    card(ui, |ui| {
        heading(ui, l.t("Условные цвета", "Conditional colors"));
        number(
            ui,
            l.t("Низкий SOC до", "Low SOC below"),
            &mut p.low,
            0.0..=p.high,
            " %",
        );
        number(
            ui,
            l.t("Высокий SOC выше", "High SOC above"),
            &mut p.high,
            p.low..=100.,
            " %",
        );
        for (name, col) in [
            l.t("Зарядка", "Charging"),
            l.t("Разрядка", "Discharging"),
            l.t("Есть сеть", "Grid on"),
            l.t("Нет сети", "Grid off"),
            l.t("Высокий SOC", "High SOC"),
            l.t("Средний SOC", "Medium SOC"),
            l.t("Низкий SOC", "Low SOC"),
            l.t("Нет связи", "Offline"),
        ]
        .iter()
        .zip(&mut p.colors)
        {
            color(ui, name, col);
        }
        color(ui, l.t("Устаревшие данные", "Stale"), &mut p.stale);
    });
    if ui
        .button(l.t("Сбросить оформление профиля", "Reset profile appearance"))
        .clicked()
    {
        let mut original = presets()
            .into_iter()
            .find(|a| a.name == p.name)
            .unwrap_or_default();
        original.name = p.name.clone();
        *p = original;
    }
}

fn justified(space: f32, content: f32, align: u8) -> f32 {
    (space - content).max(0.)
        * match align {
            0 => 0.,
            1 => 0.5,
            _ => 1.,
        }
}
fn preview(ui: &mut Ui, c: &Config, s: &Snapshot, l: Lang) -> Option<usize> {
    let p = c.profile();
    let cells = render(c, s, ui.visuals().dark_mode);
    let mut clicked = None;
    let scale = p.scale / 100.;
    let alpha = p.opacity as f32 / 255.;
    let family = FontFamily::Name("preview".into());
    let family = if ui.ctx().fonts(|fonts| fonts.families().contains(&family)) {
        family
    } else {
        FontFamily::Proportional
    };
    let gap = p.gap * scale;
    let pad = p.padding * scale;
    let col = |color: Rgb| rgb(color).gamma_multiply(alpha);
    let mut total = pad * 2.;
    let mut height = 0_f32;
    let mut measured = Vec::new();
    for (n, cell) in cells.iter().enumerate() {
        let mut sizes = [Vec2::ZERO; 3];
        let labels = std::array::from_fn::<_, 3, _>(|i| {
            let label = ui.painter().layout_no_wrap(
                cell.parts[i].clone(),
                FontId::new(cell.sizes[i] * scale, family.clone()),
                col(cell.colors[i]),
            );
            if !cell.parts[i].is_empty() {
                sizes[i] = label.size();
            }
            label
        });
        let bottom = sizes[1].y.max(sizes[2].y);
        let two = cell.layout == 0 && sizes[0].x > 0. && bottom > 0.;
        let space = if sizes[1].x > 0. && sizes[2].x > 0. && cell.parts[2] != "%" {
            3. * scale
        } else {
            0.
        };
        let row = sizes[1].x + space + sizes[2].x;
        let row_gap = p.row_gap * scale;
        let label_gap = if sizes[0].x > 0. && row > 0. {
            4. * scale
        } else {
            0.
        };
        let (w, h) = if two {
            (row.max(sizes[0].x), sizes[0].y + row_gap + bottom)
        } else {
            (sizes[0].x + label_gap + row, bottom.max(sizes[0].y))
        };
        let content = w.max(cell.min_width * scale);
        let inset = cell.padding * scale;
        let extent = content + 2. * inset;
        height = height.max(h);
        total += extent + if n == 0 { 0. } else { gap };
        let top = if two { sizes[0].y + row_gap } else { 0. };
        let x0 = inset + justified(content, if two { sizes[0].x } else { w }, p.align);
        let x1 = if two {
            inset + justified(content, row, p.align)
        } else {
            x0 + sizes[0].x + label_gap
        };
        let offsets = [
            vec2(x0, if two { 0. } else { (h - sizes[0].y) / 2. }),
            vec2(x1, top + (h - top - sizes[1].y) / 2.),
            vec2(x1 + sizes[1].x + space, top + (h - top - sizes[2].y) / 2.),
        ];
        measured.push((cell.id, extent, h, labels, offsets));
    }
    let width = if p.width > 0. { p.width * scale } else { total }
        .clamp(p.min_width * scale, p.max_width * scale);
    let height = if p.height > 0. {
        p.height * scale
    } else {
        height + pad * 2.
    };
    Frame::new()
        .fill(surface(ui))
        .corner_radius(9)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&p.name).strong().color(accent(ui)));
                hint(
                    ui,
                    l.t(
                        "Нажмите на показатель для настройки",
                        "Click a metric to edit",
                    ),
                );
            });
            if measured.is_empty() {
                hint(ui, l.t("Нет видимых показателей", "No visible metrics"));
                return;
            }
            ScrollArea::both()
                .max_height(125.)
                .id_salt("preview")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width.max(1.), height.max(1.)), Sense::hover());
                    let paint = ui.painter_at(rect);
                    if !p.transparent {
                        paint.rect_filled(rect, p.radius * scale, col(p.background));
                    }
                    if p.border > 0. {
                        paint.rect_stroke(
                            rect,
                            p.radius * scale,
                            Stroke::new(p.border * scale, col(p.border_color)),
                            StrokeKind::Inside,
                        );
                    }
                    let mut x = rect.left() + pad + justified(width, total, p.align);
                    for (n, (id, w, h, labels, offsets)) in measured.into_iter().enumerate() {
                        if n > 0 && p.divider > 0. {
                            paint.vline(
                                x - gap / 2.,
                                rect.shrink(height * 0.2).y_range(),
                                Stroke::new(p.divider * scale, col(p.divider_color)),
                            );
                        }
                        let cell_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(w, height))
                            .intersect(rect);
                        if cell_rect.is_positive() {
                            let r = ui
                                .interact(
                                    cell_rect,
                                    ui.scope_id().with(("preview-cell", n)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if r.hovered() {
                                paint.rect_filled(cell_rect, 3., accent(ui).gamma_multiply(0.14));
                            }
                            if r.clicked() {
                                clicked = Some(id);
                            }
                            for (label, offset) in labels.into_iter().zip(offsets) {
                                let pos = pos2(x, rect.center().y - h / 2.) + offset;
                                if p.weight >= 600 {
                                    paint.galley(
                                        pos + vec2(0.5, 0.),
                                        label.clone(),
                                        Color32::WHITE,
                                    );
                                }
                                paint.galley(pos, label, Color32::WHITE);
                            }
                        }
                        x += w + gap;
                    }
                });
            if total > width + 0.1 {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    l.t(
                        "Увеличьте ширину или уменьшите шрифт.",
                        "Increase the width or reduce the font size.",
                    ),
                );
            }
        });
    clicked
}

fn reorder(items: &mut Vec<Item>, from: usize, to: usize) {
    if from < items.len() && to < items.len() && from != to {
        let item = items.remove(from);
        items.insert(to, item);
    }
}
fn metrics(ui: &mut Ui, p: &mut Profile, selected: &mut usize, l: Lang) {
    ui.horizontal_top(|ui|{
        let list=(ui.available_width()*0.38).clamp(168.,236.);
        ui.allocate_ui_with_layout(vec2(list,ui.available_height()),Layout::top_down(Align::Min),|ui|{
            ui.set_width(list);
            card(ui,|ui|{
                hint(ui,l.t("Тяните за ≡ для сортировки","Drag ≡ to reorder"));
                let mut movement=None;
                let len=p.items.len();
                ui.spacing_mut().item_spacing.y=4.;
                for (n,item) in p.items.iter_mut().enumerate(){
                    let row=ui.horizontal(|ui|{
                        ui.spacing_mut().item_spacing.x=5.;
                        ui.dnd_drag_source(ui.scope_id().with(("move",item.id)),n,|ui|{
                            ui.label(RichText::new("≡").size(18.).color(muted(ui)));
                        });
                        ui.checkbox(&mut item.enabled,"");
                        let key=title(item.id,l.0);
                        let b=Button::selectable(*selected==item.id,key).truncate();
                        if ui.add_sized([ui.available_width(),24.],b).on_hover_text(key).clicked(){*selected=item.id;}
                    }).response;
                    if let Some(src)=row.dnd_hover_payload::<usize>() && *src!=n {
                        let y=if *src<n{row.rect.bottom()}else{row.rect.top()};
                        ui.painter().hline(row.rect.x_range(),y,Stroke::new(2.,accent(ui)));
                    }
                    if let Some(src)=row.dnd_release_payload::<usize>(){movement=Some((*src,n));}
                }
                ui.separator();
                if let Some(n)=p.items.iter().position(|it|it.id==*selected){
                    ui.horizontal_wrapped(|ui|{
                        for (caption,to) in [("↑",n.checked_sub(1)),("↓",(n+1<len).then_some(n+1))]{
                            if ui.add_enabled(to.is_some(),Button::new(caption)).clicked(){movement=to.map(|t|(n,t));}
                        }
                    });
                }
                if let Some((a,b))=movement {reorder(&mut p.items,a,b);}
            });
        });
        ui.vertical(|ui|{
            let Some(item)=p.items.iter_mut().find(|i|i.id==*selected)else{return};
            ui.push_id(item.id,|ui|{
                card(ui,|ui|{
                    heading(ui,title(item.id,l.0));
                    ui.checkbox(&mut item.enabled,l.t("Включить","Enable"));
                    ui.add(TextEdit::singleline(&mut item.name).desired_width(ui.available_width()).char_limit(64).hint_text(title(item.id,l.0)));
                    ui.horizontal_wrapped(|ui|{
                        ui.checkbox(&mut item.label,l.t("Название","Label"));
                        ui.checkbox(&mut item.value,l.t("Значение","Value"));
                        ui.checkbox(&mut item.unit,l.t("Единицы","Units"));
                        ui.checkbox(&mut item.icon,l.t("Значок","Icon"));
                    });
                    choice(ui,l.t("Показывать","Show"),&mut item.when,&[l.t("Всегда","Always"),l.t("Есть сеть","Grid on"),l.t("Нет сети","Grid off"),l.t("Идёт заряд","Charging"),l.t("Идёт разряд","Discharging"),l.t("Солнце > 0","Solar > 0"),l.t("Есть данные","If available")]);
                    if p.layout==3 {choice(ui,l.t("Режим","Mode"),&mut item.layout,&layouts(l)[..3]);}
                    else {hint(ui,l.t("Для выбора режима этого показателя включите индивидуальную компоновку.","Select Per metric layout to change this metric’s layout."));}
                    if matches!(item.id,1..=3|6..=8|12..=14) {
                        let units=if (1..=3).contains(&item.id){["Wh","kWh"]}else{["W","kW"]};
                        choice(ui,l.t("Единицы","Units"),&mut item.units,&[l.t("Авто","Auto"),units[0],units[1]]);
                    }
                    if !matches!(item.id,10|15..=18){number(ui,l.t("Десятичных знаков","Decimals"),&mut item.digits,0..=4,"");}
                    number(ui,l.t("Шрифт значения","Value font"),&mut item.size,0.0..=96.," px");
                    hint(ui,l.t("0 — общий размер","0 uses the shared size"));
                    number(ui,l.t("Отступ","Padding"),&mut item.padding,0.0..=100.," px");
                    number(ui,l.t("Мин. ширина","Min width"),&mut item.min_width,0.0..=1000.," px");
                });
                card(ui,|ui|{
                    heading(ui,l.t("Цвета","Colors"));
                    ui.checkbox(&mut item.conditional,l.t("Условная окраска","Conditional color"));
                    let before=item.colors;
                    for (name,color_value) in [l.t("Название","Label"),l.t("Значение","Value"),l.t("Единицы","Units")].iter().zip(&mut item.colors){
                        color(ui,name,color_value);
                    }
                    if before!=item.colors{p.auto_text=false;}
                    hint(ui,l.t("Выбор цвета отключает автоцвет профиля. Правила и пороги доступны в разделе «Внешний вид».","Selecting a color disables automatic text colors. Edit conditions on the Appearance page."));
                });
            });
        });
    });
}

fn parse_profile(json: &str, l: Lang) -> Result<Profile, String> {
    if json.len() > 262144 {
        return Err(l
            .t("Размер JSON превышает 256 КиБ", "JSON exceeds 256 KiB")
            .into());
    }
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if !value["items"].is_array() || !value["name"].is_string() {
        return Err(l
            .t(
                "Ожидается профиль с полями name и items",
                "Expected a profile containing name and items",
            )
            .into());
    }
    let mut p: Profile = serde_json::from_value(value).map_err(|e| e.to_string())?;
    p.normalize();
    Ok(p)
}
fn append(c: &mut Config, mut p: Profile) {
    if c.profiles.len() >= 64 {
        return;
    }
    let name = p.name.chars().take(59).collect::<String>();
    let mut n = 2;
    while c.profiles.iter().any(|other| other.name == p.name) {
        p.name = format!("{name} ({n})");
        n += 1;
    }
    c.active = c.profiles.len();
    c.profiles.push(p);
}
impl UiState {
    fn transfer(&mut self, c: &mut Config, import: bool, l: Lang) -> Result<(), String> {
        let path = self.path.trim().trim_matches('"');
        if !path.is_empty() && !path.to_ascii_lowercase().ends_with(".json") {
            return Err(l
                .t(
                    "Укажите файл с расширением .json",
                    "Choose a file ending in .json",
                )
                .into());
        }
        if import {
            if !path.is_empty() {
                self.json.clear();
                File::open(path)
                    .and_then(|f| f.take(262145).read_to_string(&mut self.json))
                    .map_err(|e| e.to_string())?;
            }
            append(c, parse_profile(&self.json, l)?);
            self.notice = l.t("Профиль импортирован", "Profile imported").into();
        } else {
            self.json = serde_json::to_string_pretty(c.profile()).map_err(|e| e.to_string())?;
            if !path.is_empty() {
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(self.json.as_bytes()))
                    .map_err(|e| e.to_string())?;
                self.notice = l.t("Файл сохранён", "File saved").into();
            } else {
                self.notice = l.t("JSON готов к копированию", "JSON ready to copy").into();
            }
        }
        Ok(())
    }

    fn profiles(&mut self, ui: &mut Ui, c: &mut Config, l: Lang) {
        let before = c.active;
        let can_add = c.profiles.len() < 64;
        card(ui, |ui| {
            heading(ui, l.t("Активный профиль", "Active profile"));
            ui.horizontal_wrapped(|ui| {
                for (idx, p) in c.profiles.iter().enumerate() {
                    ui.selectable_value(
                        &mut c.active,
                        idx,
                        if p.name.is_empty() { "—" } else { &p.name },
                    );
                }
            });
            setting(ui, l.t("Имя", "Name"), |ui| {
                ui.add(TextEdit::singleline(&mut c.profile_mut().name).char_limit(64));
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_add, Button::new(l.t("Создать", "Create")))
                    .clicked()
                {
                    append(
                        c,
                        Profile {
                            name: l.t("Новый профиль", "New profile").into(),
                            ..Profile::default()
                        },
                    );
                }
                if ui
                    .add_enabled(can_add, Button::new(l.t("Дублировать", "Duplicate")))
                    .clicked()
                {
                    let copied = c.profile().clone();
                    append(c, copied);
                }
                if ui
                    .add_enabled(c.profiles.len() > 1, Button::new(l.t("Удалить", "Delete")))
                    .clicked()
                {
                    self.delete = true;
                }
            });
            if !can_add {
                hint(
                    ui,
                    l.t(
                        "Достигнут предел в 64 профиля.",
                        "Maximum of 64 profiles reached.",
                    ),
                );
            }
            if before != c.active {
                self.delete = false;
            }
            if self.delete {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} «{}»?",
                        l.t("Удалить", "Delete"),
                        c.profile().name
                    ));
                    if ui.button(l.t("Да, удалить", "Confirm")).clicked() {
                        if c.profiles.len() > 1 {
                            c.profiles.remove(c.active);
                            c.active = c.active.min(c.profiles.len() - 1);
                        }
                        self.delete = false;
                    }
                    if ui.button(l.t("Отмена", "Cancel")).clicked() {
                        self.delete = false;
                    }
                });
            }
        });
        card(ui, |ui| {
            heading(ui, l.t("Перенос профиля", "Transfer profile"));
            hint(ui,l.t("Введите полный путь к файлу .json или оставьте поле пустым для работы с текстом. Экспорт создаёт новый файл.","Enter a full .json file path or leave blank to use text below. Export creates a new file."));
            ui.add(
                TextEdit::singleline(&mut self.path)
                    .desired_width(ui.available_width())
                    .hint_text(l.t("Путь к файлу .json", "Path to .json file")),
            );
            ui.horizontal_wrapped(|ui| {
                for (import, name) in [
                    (false, l.t("Экспорт JSON", "Export JSON")),
                    (true, l.t("Импорт JSON", "Import JSON")),
                ] {
                    if ui
                        .add_enabled(!import || can_add, Button::new(name))
                        .clicked()
                        && let Err(e) = self.transfer(c, import, l)
                    {
                        self.notice = e;
                    }
                }
                if ui
                    .add_enabled(
                        !self.json.is_empty(),
                        Button::new(l.t("Копировать текст", "Copy text")),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(self.json.clone());
                    self.notice = l.t("Скопировано", "Copied").into();
                }
            });
            if !self.notice.is_empty() {
                hint(ui, &self.notice);
            }
            ScrollArea::vertical()
                .id_salt("json")
                .max_height(168.)
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut self.json)
                            .desired_width(ui.available_width())
                            .desired_rows(5)
                            .code_editor()
                            .char_limit(262145)
                            .hint_text(l.t("Вставьте JSON для импорта", "Paste JSON to import")),
                    );
                });
        });
    }

    pub fn show(&mut self, ui: &mut Ui, c: &mut Config, s: &Snapshot) -> bool {
        let l = Lang(c.english);
        let names = [
            l.t("Статистика", "Statistics"),
            l.t("Общие", "General"),
            l.t("Подключение", "Connection"),
            l.t("Показатели", "Metrics"),
            l.t("Внешний вид", "Appearance"),
            l.t("Батарея", "Battery"),
            l.t("Уведомления", "Notifications"),
            l.t("Профили", "Profiles"),
            l.t("О программе", "About"),
        ];
        self.page = self.page.min(names.len() - 1);
        let mut test = false;
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        ui.spacing_mut().button_padding = vec2(8., 5.);
        ui.spacing_mut().interact_size.y = 23.;
        let focus = accent(ui);
        ui.visuals_mut().selection.bg_fill = focus.gamma_multiply(0.38);
        ui.visuals_mut().selection.stroke = Stroke::new(1., focus);
        Panel::left("navigation")
            .exact_size(162.)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(surface(ui)).inner_margin(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (logo, _) = ui.allocate_exact_size(vec2(22., 24.), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(logo, 6., focus);
                    let points = [vec2(14., 4.), vec2(7., 13.), vec2(15., 11.), vec2(8., 20.)]
                        .map(|pt| logo.min + pt);
                    p.add(Shape::line(points.to_vec(), Stroke::new(2., surface(ui))));
                    ui.label(RichText::new("DeyeMonitor").size(16.).strong());
                });
                ui.add_space(10.);
                for (idx, label) in names.iter().enumerate() {
                    let selected = self.page == idx;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
                    let p = ui.painter();
                    let fg = if selected {
                        focus
                    } else {
                        ui.visuals().text_color()
                    };
                    if selected || response.hovered() {
                        p.rect_filled(
                            rect,
                            7.,
                            if selected {
                                focus.gamma_multiply(0.14)
                            } else {
                                base(ui)
                            },
                        );
                    }
                    if selected {
                        p.rect_filled(
                            Rect::from_center_size(
                                rect.left_center() + vec2(3., 0.),
                                vec2(3., 16.),
                            ),
                            2.,
                            focus,
                        );
                    }
                    p.text(
                        rect.left_center() + vec2(13., 0.),
                        Align2::LEFT_CENTER,
                        *label,
                        FontId::proportional(14.),
                        fg,
                    );
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.page = idx;
                        self.delete = false;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    hint(ui, concat!("v", env!("CARGO_PKG_VERSION")));
                    ui.horizontal(|ui| {
                        let (status, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
                        ui.painter().circle_filled(
                            status.center(),
                            4.,
                            if s.online && !s.stale {
                                focus
                            } else {
                                ui.visuals().warn_fg_color
                            },
                        );
                        ui.label(RichText::new(l.status(s)).size(12.));
                    });
                });
            });
        CentralPanel::default().frame(Frame::new().fill(base(ui)).inner_margin(16)).show(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new(names[self.page]).size(22.).strong());
                if c.connection.demo {ui.label(RichText::new(" DEMO ").strong().color(Color32::BLACK).background_color(Color32::from_rgb(255,194,92)));}
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    if self.page==0{if let Some(age)=s.age{hint(ui,format!("{} {}",l.t("Давность","Age"),l.seconds(age)));}}
                    else if self.page!=8{hint(ui,l.t("Автосохранение","Auto-save"));}
                });
            });
            ui.add_space(3.);
            if matches!(self.page,3|4|7)&&let Some(id)=preview(ui,c,s,l){self.metric=id;self.page=3;}
            ScrollArea::vertical().auto_shrink([false,false]).id_salt(("settings",self.page)).show(ui,|ui|{
                ui.push_id(self.page,|ui|match self.page{
                    0=>stats(ui,c,s,l),
                    1=>general(ui,c,l),
                    2=>test=connection(ui,c,s,l),
                    3=>metrics(ui,c.profile_mut(),&mut self.metric,l),
                    4=>appearance(ui,c,l),
                    5=>battery(ui,c,l),
                    6=>alerts(ui,c,l),
                    7=>self.profiles(ui,c,l),
                    _=>card(ui,|ui|{
                        heading(ui,concat!("DeyeMonitor  ",env!("CARGO_PKG_VERSION")));
                        ui.label(l.t("Локальный монитор гибридного инвертора Deye и батареи.","Local monitoring for Deye hybrid inverters and batteries."));
                        ui.separator();
                        ui.label(l.t("Solarman V5 · Только чтение регистров Modbus (03).","Solarman V5 · Read holding registers only (03)."));
                        hint(ui,l.t("Левой кнопкой откройте статистику, правой — меню виджета. Окно настроек можно закрыть без остановки мониторинга.","Left-click to open statistics or right-click for the widget menu. Closing settings leaves monitoring active."));
                        hint(ui,l.t("Оценки энергии и времени зависят от точности SOC и стабильности нагрузки.","Energy and time estimates depend on SOC accuracy and load stability."));
                        ui.separator();
                        hint(ui,"Rust  ·  egui  ·  eframe  ·  serde");
                    })
                });
            });
        });
        test
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_order_and_transfer() {
        let mut c = Config::default();
        let p = c.profile_mut();
        let id = p.items[0].id;
        reorder(&mut p.items, 0, 5);
        assert_eq!(p.items[5].id, id);
        let mut ui = UiState::default();
        ui.transfer(&mut c, false, Lang(true)).unwrap();
        let items = c.profile().items.clone();
        ui.transfer(&mut c, true, Lang(true)).unwrap();
        assert_eq!(c.profile().items, items);
        assert_ne!(c.profile().name, "Compact");
        assert!(parse_profile("{}", Lang(false)).is_err());
        assert!(parse_profile(r#"{"name":""}"#, Lang(true)).is_err());
    }

    #[test]
    fn dragging_a_handle_reorders_the_metrics() {
        let ctx = Context::default();
        let mut cfg = Config::default();
        let mut view = UiState {
            page: 3,
            ..Default::default()
        };
        let snap = Snapshot::default();
        let id = cfg.profile().items[0].id;
        let mut render = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(844., 640.))),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                view.show(ui, &mut cfg, &snap);
            });
            let handles = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == "≡" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            output.drop_without_applying_deltas();
            handles
        };
        render(vec![]);
        let handles = render(vec![]);
        let from = handles[0];
        let to = handles[2];
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(from), button(from, true)]);
        render(vec![Event::PointerMoved(to)]);
        render(vec![button(to, false)]);
        assert_eq!(cfg.profile().items[2].id, id);
    }
    #[test]
    fn both_languages_render_every_page() {
        let ctx = Context::default();
        let mut cfg = Config::default();
        let mut view = UiState::default();
        let snap = Snapshot::default();
        for english in [false, true] {
            cfg.english = english;
            for page in 0..=8 {
                view.page = page;
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 580.))),
                    ..Default::default()
                };
                ctx.run_ui(input, |ui| {
                    assert!(!view.show(ui, &mut cfg, &snap));
                })
                .drop_without_applying_deltas();
            }
        }
    }
}
