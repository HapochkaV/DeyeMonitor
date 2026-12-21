use crate::{config::Config, engine::Snapshot};
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];
pub const COUNT: usize = 19;
pub fn title(id: usize, en: bool) -> &'static str {
    let (ru, eng) = [
        ("Заряд", "SOC"),
        ("Остаток", "Remaining"),
        ("Ёмкость", "Capacity"),
        ("Доступно", "Usable"),
        ("Напряжение АКБ", "Battery V"),
        ("Ток АКБ", "Current"),
        ("Мощность АКБ", "Battery"),
        ("Зарядка", "Charging"),
        ("Разряд", "Discharge"),
        ("Температура", "Temperature"),
        ("Сеть", "Grid"),
        ("Напряжение сети", "Grid V"),
        ("Мощность сети", "Grid power"),
        ("Нагрузка", "Load"),
        ("Солнце", "Solar"),
        ("Автономность", "Runtime"),
        ("До заряда", "Time to full"),
        ("Инвертор", "Inverter"),
        ("Обновлено", "Last update"),
    ][id];
    if en { eng } else { ru }
}
const GREEN: Rgb = [48, 211, 144];
const RED: Rgb = [252, 91, 92];
const ORANGE: Rgb = [255, 154, 68];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: usize,
    pub enabled: bool,
    pub name: String,
    pub label: bool,
    pub value: bool,
    pub unit: bool,
    pub icon: bool,
    pub colors: [Rgb; 3],
    pub size: f32,
    pub digits: usize,
    pub units: u8,
    pub conditional: bool,
    pub padding: f32,
    pub min_width: f32,
    pub when: u8,
    pub layout: u8,
}
impl Default for Item {
    fn default() -> Self {
        Self {
            id: 0,
            enabled: false,
            name: String::new(),
            label: true,
            value: true,
            unit: true,
            icon: false,
            colors: [[168, 188, 208], [241, 246, 252], [188, 205, 222]],
            size: 0.,
            digits: 1,
            units: 0,
            conditional: true,
            padding: 1.,
            min_width: 0.,
            when: 0,
            layout: 0,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub items: Vec<Item>,
    pub font: String,
    pub sizes: [f32; 3],
    pub weight: i32,
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub max_width: f32,
    pub gap: f32,
    pub row_gap: f32,
    pub padding: f32,
    pub align: u8,
    pub layout: u8,
    pub transparent: bool,
    pub background: Rgb,
    pub opacity: u8,
    pub radius: f32,
    pub divider: f32,
    pub divider_color: Rgb,
    pub border: f32,
    pub border_color: Rgb,
    pub colors: [Rgb; 8],
    pub stale: Rgb,
    pub low: f64,
    pub high: f64,
    pub auto_text: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Custom".into(),
            items: (0..COUNT)
                .map(|id| Item {
                    id,
                    enabled: matches!(id, 0 | 10 | 13),
                    digits: match id {
                        0 => 0,
                        1 | 3 | 4 => 2,
                        _ => 1,
                    },
                    ..Default::default()
                })
                .collect(),
            font: "Segoe UI".into(),
            sizes: [12., 16., 12.],
            weight: 600,
            scale: 100.,
            width: 0.,
            height: 0.,
            min_width: 0.,
            max_width: 900.,
            gap: 12.,
            row_gap: 0.,
            padding: 4.,
            align: 1,
            layout: 0,
            transparent: true,
            background: [24, 34, 46],
            opacity: 255,
            radius: 7.,
            divider: 1.,
            divider_color: [96, 112, 131],
            border: 0.,
            border_color: [105, 128, 149],
            colors: [
                GREEN,
                ORANGE,
                GREEN,
                RED,
                GREEN,
                [251, 193, 52],
                RED,
                [148, 155, 164],
            ],
            stale: [128, 135, 146],
            low: 20.,
            high: 50.,
            auto_text: true,
        }
    }
}
impl Profile {
    pub fn normalize(&mut self) {
        let mut seen = [false; COUNT];
        self.items.retain_mut(|i| {
            if i.id >= COUNT || seen[i.id] {
                return false;
            }
            seen[i.id] = true;
            i.name = i.name.chars().take(64).collect();
            i.size = i.size.clamp(0., 96.);
            i.digits = i.digits.min(4);
            i.padding = i.padding.clamp(0., 100.);
            i.min_width = i.min_width.clamp(0., 1000.);
            i.units = i.units.min(2);
            i.when = i.when.min(6);
            i.layout = i.layout.min(2);
            true
        });
        for (id, s) in seen.into_iter().enumerate() {
            if !s {
                self.items.push(Item {
                    id,
                    ..Default::default()
                })
            }
        }
        self.name = self.name.chars().take(64).collect();
        self.font = self.font.chars().take(31).collect();
        self.weight = self.weight.clamp(100, 1000);
        self.scale = self.scale.clamp(50., 200.);
        for size in &mut self.sizes {
            *size = size.clamp(6., 96.)
        }
        self.max_width = self.max_width.clamp(40., 8192.);
        self.min_width = self.min_width.clamp(0., self.max_width);
        self.width = self.width.clamp(0., self.max_width);
        self.height = self.height.clamp(0., 400.);
        for size in [
            &mut self.gap,
            &mut self.row_gap,
            &mut self.padding,
            &mut self.radius,
            &mut self.divider,
            &mut self.border,
        ] {
            *size = size.clamp(0., 100.)
        }
        self.align = self.align.min(2);
        self.layout = self.layout.min(3);
        self.opacity = self.opacity.max(15);
        self.low = self.low.clamp(0., 100.);
        self.high = self.high.clamp(self.low, 100.);
    }
}
pub fn presets() -> Vec<Profile> {
    [
        ("Minimal", 2, &[0, 10][..]),
        ("Compact", 0, &[0, 13, 10]),
        ("TrafficMonitor Style", 1, &[0, 6, 13, 10]),
        ("Detailed", 0, &[0, 1, 3, 4, 6, 9, 10, 13, 15, 16]),
        ("Custom", 3, &[0, 10, 13]),
    ]
    .into_iter()
    .map(|(name, layout, ids)| {
        let mut p = Profile {
            name: name.into(),
            layout,
            ..Default::default()
        };
        for i in &mut p.items {
            i.enabled = ids.contains(&i.id);
            i.icon = layout == 2;
            i.when = match i.id {
                15 => 4,
                16 => 3,
                _ => 0,
            }
        }
        p.items
            .sort_by_key(|i| ids.iter().position(|&id| id == i.id).unwrap_or(COUNT));
        p
    })
    .collect()
}
fn number(id: usize, c: &Config, s: &Snapshot) -> Option<f64> {
    let r = &s.reading;
    match id {
        0 => r.soc,
        1 => s.remaining.map(|v| v * 1000.),
        2 => Some(c.battery.capacity * 1000.),
        3 => s.available.map(|v| v * 1000.),
        4 => r.voltage,
        5 => r.current,
        6 => r.battery,
        7 => r.battery.map(|v| (-v).max(0.)),
        8 => r.battery.map(|v| v.max(0.)),
        9 => r.temp,
        11 => r.grid_v,
        12 => r.grid_w,
        13 => r.load,
        14 => r.solar,
        15 => s.runtime,
        16 => s.charge_time,
        18 => s.age.map(|v| v as f64),
        _ => None,
    }
}
pub fn format_metric(id: usize, c: &Config, s: &Snapshot) -> (String, String) {
    let i = c.profile().items.iter().find(|i| i.id == id);
    let r = &s.reading;
    let word = match id {
        10 => Some(match r.grid {
            Some(true) => "ON",
            Some(false) => "OFF",
            None => "—",
        }),
        17 => Some(if s.stale {
            "STALE"
        } else if s.online {
            "ONLINE"
        } else {
            "OFFLINE"
        }),
        _ => None,
    };
    if let Some(w) = word {
        return (w.into(), String::new());
    }
    let Some(mut v) = number(id, c, s) else {
        return ("—".into(), String::new());
    };
    if id == 15 || id == 16 {
        let m = (v * 60.).round() as u64;
        return (format!("≈{}:{:02}", m / 60, m % 60), String::new());
    }
    let k = match i.map(|i| i.units) {
        Some(1) => false,
        Some(2) => true,
        _ => v.abs() >= 1000.,
    };
    let unit = match id {
        0 => "%",
        1..=3 => {
            if k {
                "kWh"
            } else {
                "Wh"
            }
        }
        4 | 11 => "V",
        5 => "A",
        9 => "°C",
        18 => {
            if c.english {
                "s ago"
            } else {
                "с назад"
            }
        }
        _ => {
            if k {
                "kW"
            } else {
                "W"
            }
        }
    };
    if unit.starts_with('k') {
        v /= 1000.
    }
    let d = if id == 18 {
        0
    } else {
        i.map_or(1, |i| i.digits.min(4))
    };
    let prefix = match id {
        1 | 3 => "≈",
        7 => "↑",
        8 => "↓",
        _ => "",
    };
    (format!("{prefix}{v:.d$}"), unit.into())
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub id: usize,
    pub parts: [String; 3],
    pub colors: [Rgb; 3],
    pub sizes: [f32; 3],
    pub padding: f32,
    pub min_width: f32,
    pub layout: u8,
}
pub fn render(c: &Config, s: &Snapshot, dark: bool) -> Vec<Cell> {
    let p = c.profile();
    let r = &s.reading;
    let mut cells = Vec::new();
    for i in p.items.iter().filter(|i| i.enabled) {
        let (v, u) = format_metric(i.id, c, s);
        if !match i.when {
            1 => r.grid == Some(true),
            2 => r.grid == Some(false),
            3 => r.charging(),
            4 => r.discharging(),
            5 => r.solar.is_some_and(|v| v > 0.),
            6 => v != "—",
            _ => true,
        } {
            continue;
        }
        let layout = if p.layout == 3 { i.layout } else { p.layout };
        let mut sizes = p.sizes;
        if i.size > 0. {
            sizes[1] = i.size
        }
        let mut colors = i.colors;
        if p.auto_text {
            colors = if dark {
                Item::default().colors
            } else {
                [[62, 74, 90], [17, 29, 45], [55, 71, 89]]
            }
        }
        let palette = &p.colors;
        if i.conditional {
            let idx = match i.id {
                0 => r.soc.map(|soc| {
                    if soc > p.high {
                        4
                    } else if soc < p.low {
                        6
                    } else {
                        5
                    }
                }),
                6 | 7 | 16 if r.charging() => Some(0),
                6 | 8 | 15 if r.discharging() => Some(1),
                10..=12 => r.grid.map(|on| if on { 2 } else { 3 }),
                _ => None,
            };
            if let Some(idx) = idx {
                colors[1] = palette[idx];
                if p.auto_text && !dark && palette[idx] == Profile::default().colors[idx] {
                    colors[1] = colors[1].map(|v| (v as u16 * 62 / 100) as u8)
                }
            }
        }
        if s.stale {
            colors = [p.stale; 3]
        } else if !s.online {
            colors = [palette[7]; 3]
        }
        let mut parts = [String::new(), String::new(), String::new()];
        if i.label && layout != 2 {
            parts[0] = if i.name.is_empty() {
                title(i.id, c.english).into()
            } else {
                i.name.clone()
            }
        }
        if i.icon {
            let a = usize::from(parts[0].is_empty());
            let icon = [
                "▣", "◈", "▤", "◇", "ϟ", "↯", "±", "↑", "↓", "°", "ϟ", "∿", "↔", "⌂", "☀", "◷",
                "◴", "●", "◷",
            ][i.id];
            parts[a] = format!("{} {}", icon, parts[a])
        }
        if i.value {
            parts[1].push_str(&v)
        }
        if i.unit {
            parts[2] = u
        }
        if parts.iter().any(|a| !a.is_empty()) {
            cells.push(Cell {
                id: i.id,
                parts,
                colors,
                sizes,
                padding: i.padding,
                min_width: i.min_width,
                layout,
            })
        }
    }
    let state = if s.stale {
        "STALE"
    } else if !s.online {
        "OFFLINE"
    } else {
        ""
    };
    let tag = format!("{}{}", if c.connection.demo { "DEMO " } else { "" }, state);
    if !tag.is_empty() {
        cells.insert(
            0,
            Cell {
                id: 17,
                parts: [String::new(), tag.trim().into(), String::new()],
                colors: [if c.connection.demo { ORANGE } else { p.stale }; 3],
                sizes: [11.; 3],
                padding: 1.,
                min_width: 0.,
                layout: 2,
            },
        )
    }
    cells
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conditions_and_units() {
        let mut c = Config::default();
        c.connection.demo = false;
        let mut s = Snapshot {
            online: true,
            ..Default::default()
        };
        s.reading.load = Some(2400.);
        assert_eq!(format_metric(13, &c, &s), ("2.4".into(), "kW".into()));
        assert_eq!(format_metric(14, &c, &s).0, "—");
        c.profile_mut().items[0].when = 2;
        assert!(!render(&c, &s, true).iter().any(|i| i.id == 0));
        s.reading.grid = Some(false);
        assert!(render(&c, &s, true).iter().any(|i| i.id == 0));
    }
}
