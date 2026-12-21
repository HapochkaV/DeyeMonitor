use crate::model::{Alerts, Battery, Reading};
use std::collections::VecDeque;

const HOUR: u64 = 3600;
const COOLDOWN: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    GridOff,
    GridOn,
    Low,
    Full,
    Lost,
    Restored,
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub reading: Reading,
    pub remaining: Option<f64>,
    pub available: Option<f64>,
    /// All durations below are in hours except age and history offsets (seconds).
    pub runtime: Option<f64>,
    pub charge_time: Option<f64>,
    pub online: bool,
    pub stale: bool,
    pub error: String,
    pub age: Option<u64>,
    /// Oldest first. An empty sample breaks the line after a failed request.
    pub history: Vec<(u64, Reading)>,
}

#[derive(Default)]
pub struct Engine {
    history: VecDeque<(u64, Reading)>,
    reading: Reading,
    last_success: Option<u64>,
    connected: Option<bool>,
    error: String,
    config: Battery,
    last_alert: [Option<u64>; 6],
}

impl Engine {
    pub fn configure(&mut self, battery: &Battery) {
        self.config = battery.clone();
        self.config.normalize();
    }
    pub fn update(
        &mut self,
        now: u64,
        sample: Result<Reading, String>,
        battery: &Battery,
        alerts: &Alerts,
    ) -> Vec<Event> {
        self.configure(battery);
        let mut events = Vec::new();
        let mut emit = |event: Event, enabled: bool| {
            let last = &mut self.last_alert[event as usize];
            if enabled && last.is_none_or(|at| now.saturating_sub(at) >= COOLDOWN) {
                events.push(event);
                *last = Some(now);
            }
        };
        let sample = sample.and_then(|r| {
            if r.valid() {
                Ok(r)
            } else {
                Err("Invalid telemetry".into())
            }
        });
        let point = match sample {
            Ok(reading) => {
                if self.connected == Some(false) {
                    emit(Event::Restored, alerts.restored);
                }
                match (self.reading.grid, reading.grid) {
                    (Some(true), Some(false)) => emit(Event::GridOff, alerts.grid_off),
                    (Some(false), Some(true)) => emit(Event::GridOn, alerts.grid_on),
                    _ => {}
                }
                if let (Some(prev), Some(soc)) = (self.reading.soc, reading.soc) {
                    if prev > alerts.threshold && soc <= alerts.threshold {
                        emit(Event::Low, alerts.low);
                    }
                    if prev < self.config.max_soc && soc >= self.config.max_soc {
                        emit(Event::Full, alerts.full);
                    }
                }
                self.last_success = Some(now);
                self.reading = reading;
                self.connected = Some(true);
                self.error.clear();
                reading
            }
            Err(error) => {
                if self.connected == Some(true) {
                    emit(Event::Lost, alerts.lost);
                }
                self.connected = Some(false);
                self.error = error;
                Reading::default()
            }
        };
        // One point per second even when the user presses Refresh repeatedly.
        if self.history.back().is_some_and(|(at, _)| *at == now) {
            self.history.pop_back();
        }
        while self
            .history
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) > HOUR)
            || self.history.len() > HOUR as usize
        {
            self.history.pop_front();
        }
        self.history.push_back((now, point));
        events
    }

    /// Cheap snapshot without the plot buffers for background/widget updates.
    pub fn summary(&self, now: u64, interval: u64) -> Snapshot {
        let age = self.last_success.map(|when| now.saturating_sub(when));
        let stale_after = interval.saturating_mul(3).max(10);
        let online = self.connected == Some(true) && age.is_some_and(|age| age <= stale_after);
        let mut result = Snapshot {
            reading: self.reading,
            online,
            stale: age.is_some() && !online,
            age,
            error: self.error.clone(),
            ..Snapshot::default()
        };
        if online && let Some(soc) = self.reading.soc {
            let config = &self.config;
            result.remaining = Some(config.capacity * soc / 100.0);
            let available = config.capacity * (soc - config.min_soc).max(0.0) / 100.0;
            result.available = Some(available);
            if let Some(watts) = self.mean_power(stale_after) {
                if self.reading.charging() {
                    let deficit = config.capacity * (config.max_soc - soc).max(0.0) / 100.0;
                    result.charge_time = Some(deficit * 1000.0 / watts);
                } else {
                    // Battery DC watts already include inverter losses.
                    let factor = if config.use_load {
                        config.efficiency / 100.0
                    } else {
                        1.0
                    };
                    result.runtime = Some(available * factor * 1000.0 / watts);
                }
            }
        }
        result
    }

    pub fn snapshot(&self, now: u64, interval: u64) -> Snapshot {
        let mut result = self.summary(now, interval);
        result.history = self
            .history
            .iter()
            .map(|(timestamp, value)| (now.saturating_sub(*timestamp), *value))
            .filter(|(age, _)| *age <= HOUR)
            .collect();
        result
    }

    // Time weighting makes a manual refresh or jittered poll less influential.
    // Never integrate across a dropout, standby, or change of direction.
    fn mean_power(&self, stale_after: u64) -> Option<f64> {
        let charge = self.reading.charging();
        let power = |r: &Reading| {
            if charge && r.charging() {
                r.battery.map(f64::abs)
            } else if !charge && r.discharging() {
                if self.config.use_load {
                    r.load.filter(|w| *w > 10.0)
                } else {
                    r.battery
                }
            } else {
                None
            }
        };
        let mut at = self.last_success?;
        let mut watts = power(&self.reading)?;
        let mut duration = 0;
        let mut total = 0.0;
        for (when, reading) in self.history.iter().rev().skip(1) {
            let Some(prev) = power(reading) else { break };
            let delta = at.saturating_sub(*when);
            if delta == 0 || delta > stale_after {
                break;
            }
            let span = delta.min(self.config.average - duration);
            let start = watts + (prev - watts) * span as f64 / delta as f64;
            total += (start + watts) * 0.5 * span as f64;
            duration += span;
            if duration == self.config.average {
                break;
            }
            at = *when;
            watts = prev;
        }
        (duration > 0 && total.is_finite() && total > 0.0).then(|| total / duration as f64)
    }
}

/// Accelerated four-minute cycle, isolated from the physical data source.
pub fn demo(seconds: u64) -> Result<Reading, String> {
    let t = seconds % 240;
    if (180..210).contains(&t) {
        return Err("DEMO • timeout".into());
    }
    let phase = t as f64 / 240.0 * std::f64::consts::TAU;
    let grid = !(60..150).contains(&t);
    let load = 2100.0 + 600.0 * (phase * 5.0).sin();
    let solar = 700.0 + 500.0 * phase.cos();
    let battery = if grid {
        -1600.0 + 200.0 * (phase * 2.0).sin()
    } else {
        load - solar
    };
    let soc = match t {
        0..60 => 76.0 + t as f64 * 0.4,
        60..150 => 100.0 - (t - 60) as f64 * 0.8,
        _ => 28.0 + (t - 150) as f64 * (48.0 / 90.0),
    };
    let voltage = 48.0 + soc / 16.0;
    Ok(Reading {
        soc: Some(soc.round()),
        load: Some(load.round()),
        temp: Some(25.0 + phase.sin() * 2.0),
        voltage: Some(voltage),
        battery: Some(battery.round()),
        grid_v: Some(if grid { 230.0 + 2.0 * phase.cos() } else { 0.0 }),
        grid_hz: Some(if grid { 50.0 } else { 0.0 }),
        current: Some(battery / voltage),
        grid_w: Some(if grid {
            (load - solar - battery).round()
        } else {
            0.0
        }),
        solar: Some(solar.round()),
        grid: Some(grid),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(soc: f64, power: f64) -> Reading {
        Reading {
            soc: Some(soc),
            battery: Some(power),
            load: Some(1800.0),
            ..Reading::default()
        }
    }

    fn approx(act: Option<f64>, expected: f64) {
        assert!(
            (act.unwrap() - expected).abs() < 1e-8,
            "{act:?} != {expected}"
        );
    }

    fn poll(engine: &mut Engine, now: u64, reading: Reading, config: &Battery) -> Snapshot {
        engine.update(now, Ok(reading), config, &Alerts::default());
        engine.summary(now, 5)
    }

    #[test]
    fn stored_energy_and_discharge_do_not_apply_efficiency_twice() {
        let mut e = Engine::default();
        let mut b = Battery {
            efficiency: 90.0,
            ..Battery::default()
        };
        let r = value(78.0, 1200.0);
        let first = poll(&mut e, 0, r, &b);
        approx(first.remaining, 11.232);
        approx(first.available, 8.352);
        assert!(first.runtime.is_none());
        let next = poll(&mut e, 5, r, &b);
        approx(next.runtime, 6.96);
        assert!(next.charge_time.is_none());
        b.use_load = true;
        approx(poll(&mut e, 10, r, &b).runtime, 4.176);
        let under = poll(&mut e, 15, value(18.0, 1200.0), &b);
        approx(under.available, 0.0);
        approx(under.runtime, 0.0);
    }

    #[test]
    fn charge_uses_dc_measurement_and_stops_at_target() {
        let mut e = Engine::default();
        let b = Battery {
            max_soc: 90.0,
            use_load: true,
            ..Battery::default()
        };
        let r = Reading {
            grid_w: Some(3000.0),
            ..value(70.0, -1440.0)
        };
        poll(&mut e, 0, value(70.0, 900.0), &b);
        let switch = poll(&mut e, 5, r, &b);
        assert!(switch.runtime.is_none() && switch.charge_time.is_none());
        approx(poll(&mut e, 10, r, &b).charge_time, 2.0);
        approx(poll(&mut e, 15, value(100.0, -1440.0), &b).charge_time, 0.0);
    }

    #[test]
    fn average_is_time_weighted_and_clipped_at_window_boundary() {
        let mut e = Engine::default();
        let b = Battery {
            average: 30,
            ..Battery::default()
        };
        for (now, power) in [
            (0, 14000.0),
            (10, 1000.0),
            (20, 1000.0),
            (25, 3000.0),
            (30, 1000.0),
            (40, 1000.0),
        ] {
            poll(&mut e, now, value(70.0, power), &b);
        }
        // Last 30 seconds include a ten-second triangular spike.
        approx(e.summary(40, 5).runtime, 7.2 / (40.0 / 30.0));
        // At t=45 only the constant last 5 seconds of t=10..20 still count.
        approx(poll(&mut e, 45, value(70.0, 1000.0), &b).runtime, 5.4);
    }

    #[test]
    fn missing_values_are_not_zero() {
        let mut e = Engine::default();
        let b = Battery::default();
        let night = Reading {
            soc: Some(0.0),
            solar: Some(0.0),
            ..Reading::default()
        };
        let s = poll(&mut e, 0, night, &b);
        approx(s.remaining, 0.0);
        assert_eq!(s.reading.grid, None);
        let s = poll(
            &mut e,
            1,
            Reading {
                battery: Some(0.0),
                ..Reading::default()
            },
            &b,
        );
        assert!(s.remaining.is_none() && s.runtime.is_none() && s.charge_time.is_none());
        for n in [1, 2] {
            let s = poll(&mut e, n, value(50.0, 0.0), &b);
            assert!(s.runtime.is_none() && s.charge_time.is_none());
        }
        let b = Battery {
            use_load: true,
            ..b
        };
        for n in [3, 4] {
            let r = Reading {
                load: Some(0.0),
                ..value(50.0, 1200.0)
            };
            assert!(poll(&mut e, n, r, &b).runtime.is_none());
        }
    }

    #[test]
    fn stale_and_invalid_reads_suppress_estimates_and_break_average() {
        let mut e = Engine::default();
        let b = Battery::default();
        let r = value(60.0, 1000.0);
        poll(&mut e, 0, r, &b);
        assert!(poll(&mut e, 5, r, &b).runtime.is_some());
        let s = e.summary(25, 5);
        assert!(s.stale && !s.online && s.runtime.is_none() && s.remaining.is_none());
        for bad in [
            value(-1.0, 0.0),
            value(100.01, 0.0),
            value(f64::NAN, 0.0),
            value(55.0, f64::INFINITY),
            Reading::default(),
        ] {
            let s = poll(&mut e, 30, bad, &b);
            assert_eq!(s.reading, r);
            assert!(s.stale && !s.online && s.age == Some(25));
            assert!(s.available.is_none());
        }
        assert!(poll(&mut e, 35, r, &b).runtime.is_none());
        assert!(poll(&mut e, 40, r, &b).runtime.is_some());
    }

    #[test]
    fn alerts_crossings_and_flapping() {
        use Event::*;
        let mut e = Engine::default();
        let b = Battery::default();
        let a = Alerts {
            grid_off: true,
            grid_on: true,
            low: true,
            full: true,
            lost: true,
            restored: true,
            threshold: 20.0,
        };
        let up = Ok(Reading {
            grid: Some(true),
            ..value(100.0, 0.0)
        });
        let down = Ok(Reading {
            grid: Some(false),
            ..value(20.0, 500.0)
        });
        let fail = Err("timeout".to_string());
        assert!(e.update(0, up.clone(), &b, &a).is_empty());
        assert_eq!(e.update(1, down.clone(), &b, &a), [GridOff, Low]);
        assert!(e.update(2, down.clone(), &b, &a).is_empty());
        assert_eq!(e.update(3, up.clone(), &b, &a), [GridOn, Full]);
        assert!(e.update(4, down.clone(), &b, &a).is_empty());
        assert_eq!(e.update(5, fail.clone(), &b, &a), [Lost]);
        assert!(e.update(6, fail.clone(), &b, &a).is_empty());
        assert_eq!(e.update(7, down.clone(), &b, &a), [Restored]);
        assert!(e.update(8, fail, &b, &a).is_empty());
        assert!(e.update(9, up.clone(), &b, &a).is_empty());
        assert_eq!(e.update(61, down, &b, &a), [GridOff, Low]);
        assert!(e.update(120, up, &b, &Alerts::default()).is_empty());
    }

    #[test]
    fn finite_history_including_gaps() {
        let mut e = Engine::default();
        for n in 0..=7300 {
            e.update(n, demo(n), &Battery::default(), &Alerts::default());
        }
        e.update(7300, demo(7300), &Battery::default(), &Alerts::default());
        assert!(e.summary(7300, 1).history.is_empty());
        let s = e.snapshot(7300, 1);
        assert_eq!(s.history.len(), 3601);
        assert_eq!(s.history.first().unwrap().0, 3600);
        assert_eq!(s.history.last().unwrap().0, 0);
        assert!(s.history.iter().any(|(_, r)| *r == Reading::default()));
        assert!(e.snapshot(10901, 1).history.is_empty());
    }

    #[test]
    fn demo_has_full_cycle() {
        assert!(demo(0).unwrap().charging());
        assert!(demo(90).unwrap().discharging());
        assert_eq!(demo(90).unwrap().grid, Some(false));
        assert_eq!(demo(150).unwrap().grid, Some(true));
        assert!(demo(200).is_err());
        assert!(demo(210).unwrap().valid());
        assert_eq!(demo(240), demo(0));
    }
}
