use serde::{Deserialize, Serialize};

/// Instantaneous values in V, A, °C, Hz, W, and percentage points.
/// Positive battery power denotes discharge. Missing is distinct from zero.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub soc: Option<f64>,
    pub load: Option<f64>,
    pub temp: Option<f64>,
    pub voltage: Option<f64>,
    pub battery: Option<f64>,
    pub grid_v: Option<f64>,
    pub grid_hz: Option<f64>,
    pub current: Option<f64>,
    pub grid_w: Option<f64>,
    pub solar: Option<f64>,
    pub grid: Option<bool>,
}

impl Reading {
    pub fn charging(&self) -> bool {
        self.battery.is_some_and(|w| w < -10.0)
    }

    pub fn discharging(&self) -> bool {
        self.battery.is_some_and(|w| w > 10.0)
    }

    pub fn valid(&self) -> bool {
        self.soc.is_none_or(|s| (0.0..=100.0).contains(&s))
            && [
                self.load,
                self.temp,
                self.battery,
                self.current,
                self.grid_w,
            ]
            .into_iter()
            .flatten()
            .all(f64::is_finite)
            && [self.voltage, self.grid_v, self.grid_hz, self.solar]
                .into_iter()
                .flatten()
                .all(|v| v.is_finite() && v >= 0.0)
            && self != &Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub ip: String,
    pub port: u16,
    pub serial: u32,
    pub slave: u8,
    pub timeout: u64,
    pub interval: u64,
    pub reconnect: bool,
    pub demo: bool,
}

impl Default for Connection {
    fn default() -> Self {
        Self {
            ip: String::new(),
            port: 8899,
            serial: 0,
            slave: 1,
            timeout: 3,
            interval: 5,
            reconnect: true,
            demo: false,
        }
    }
}

impl Connection {
    pub fn normalize(&mut self) {
        self.ip = self.ip.trim().to_owned();
        if self.port == 0 {
            self.port = Self::default().port;
        }
        self.slave = self.slave.clamp(1, 247);
        self.timeout = self.timeout.clamp(1, 30);
        if !matches!(self.interval, 1 | 2 | 3 | 5 | 10 | 30) {
            self.interval = Self::default().interval;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battery {
    pub capacity: f64,
    pub min_soc: f64,
    pub max_soc: f64,
    pub efficiency: f64,
    pub average: u64,
    pub use_load: bool,
}

impl Default for Battery {
    fn default() -> Self {
        Self {
            capacity: 14.4,
            min_soc: 20.0,
            max_soc: 100.0,
            efficiency: 95.0,
            average: 60,
            use_load: false,
        }
    }
}

fn safe(x: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        fallback.clamp(lo, hi)
    }
}

impl Battery {
    pub fn normalize(&mut self) {
        let defaults = Self::default();
        self.capacity = safe(self.capacity, 0.1, 10000.0, defaults.capacity);
        self.min_soc = safe(self.min_soc, 0.0, 99.0, defaults.min_soc);
        self.max_soc = safe(self.max_soc, self.min_soc + 1.0, 100.0, defaults.max_soc);
        self.efficiency = safe(self.efficiency, 1.0, 100.0, defaults.efficiency);
        if !matches!(self.average, 30 | 60 | 300 | 900) {
            self.average = defaults.average;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub grid_off: bool,
    pub grid_on: bool,
    pub low: bool,
    pub full: bool,
    pub lost: bool,
    pub restored: bool,
    pub threshold: f64,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            grid_off: false,
            grid_on: false,
            low: false,
            full: false,
            lost: false,
            restored: false,
            threshold: 20.0,
        }
    }
}

impl Alerts {
    pub fn normalize(&mut self) {
        self.threshold = safe(self.threshold, 0.0, 100.0, Self::default().threshold);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standby_deadband() {
        for power in [None, Some(-10.0), Some(0.0), Some(10.0)] {
            let r = Reading {
                battery: power,
                ..Reading::default()
            };
            assert!(!r.charging() && !r.discharging());
        }
        let mut r = Reading {
            battery: Some(11.0),
            ..Reading::default()
        };
        assert!(r.discharging() && !r.charging());
        r.battery = Some(-11.0);
        assert!(!r.discharging() && r.charging());
    }

    #[test]
    fn repair_invalid_preferences() {
        let mut c: Connection =
            serde_json::from_str(r#"{"timeout":0,"interval":22,"port":0,"slave":255}"#).unwrap();
        c.normalize();
        assert_eq!((c.timeout, c.interval, c.port, c.slave), (1, 5, 8899, 247));
        let mut b = Battery {
            capacity: f64::NAN,
            min_soc: 95.0,
            max_soc: 10.0,
            efficiency: -1.0,
            average: u64::MAX,
            use_load: true,
        };
        b.normalize();
        assert_eq!(
            (b.capacity, b.max_soc, b.efficiency, b.average),
            (14.4, 96.0, 1.0, 60)
        );
        let mut a = Alerts {
            threshold: 200.0,
            ..Alerts::default()
        };
        a.normalize();
        assert_eq!(a.threshold, 100.0);
    }
}
