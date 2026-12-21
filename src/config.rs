use crate::{model::*, style::*};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub english: bool,
    pub theme: u8,
    pub autostart: bool,
    pub hidden: bool,
    pub tray: bool,
    pub monitor: usize,
    pub x: i32,
    pub y: i32,
    pub left: bool,
    pub connection: Connection,
    pub battery: Battery,
    pub alerts: Alerts,
    #[serde(skip)]
    pub profiles: Vec<Profile>,
    pub active: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            english: false,
            theme: 0,
            autostart: false,
            hidden: false,
            tray: true,
            monitor: 0,
            x: 0,
            y: 0,
            left: false,
            connection: Default::default(),
            battery: Default::default(),
            alerts: Default::default(),
            profiles: presets(),
            active: 1,
        }
    }
}
fn read<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let p = dir.join(name);
    let parse = |path: &Path| {
        if fs::metadata(path).ok()?.len() > 4_194_304 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    };
    if let Some(v) = parse(&p) {
        return Some(v);
    }
    if p.exists() {
        let _ = fs::rename(&p, p.with_extension("corrupt"));
    }
    parse(&p.with_extension("bak"))
}
fn save<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) -> io::Result<()> {
    let path = dir.join(name);
    let tmp = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(value)?;
    if fs::read(&path).is_ok_and(|b| b == data) {
        return Ok(());
    }
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&data)?;
    file.sync_all()?;
    drop(file);
    if path.exists() {
        fs::copy(&path, path.with_extension("bak"))?;
    }
    fs::rename(tmp, path)
}
impl Config {
    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active]
    }
    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.active]
    }
    pub fn normalize(&mut self) {
        self.connection.normalize();
        self.battery.normalize();
        self.alerts.normalize();
        self.theme = self.theme.min(2);
        self.x = self.x.clamp(-8192, 8192);
        self.y = self.y.clamp(-1024, 1024);
        self.profiles.truncate(64);
        if self.profiles.is_empty() {
            self.profiles = presets()
        }
        self.active = self.active.min(self.profiles.len() - 1);
        for p in &mut self.profiles {
            p.normalize()
        }
    }
    pub fn load(dir: &Path) -> Self {
        let mut c: Self = read(dir, "config.json").unwrap_or_default();
        c.profiles = read(dir, "profiles.json").unwrap_or_else(presets);
        if c.version == 0 {
            c.active = c.active.saturating_sub(1);
            c.version = 1
        }
        c.normalize();
        c
    }
    pub fn store(&self, dir: &Path) -> io::Result<()> {
        if self.version != 1 {
            return Err(io::Error::other("Unsupported configuration version"));
        }
        fs::create_dir_all(dir)?;
        save(dir, "profiles.json", &self.profiles)?;
        save(dir, "config.json", self)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_restore_and_profile_switch() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("deye-settings-{}", std::process::id()));
        let mut c = Config::default();
        c.store(&dir)?;
        c.active = 2;
        c.profile_mut().scale = 132.;
        c.store(&dir)?;
        assert_eq!(Config::load(&dir), c);
        fs::write(dir.join("config.json"), b"{")?;
        let prev = Config::load(&dir);
        assert_eq!(prev.active, 1);
        assert_eq!(prev.profiles[2].scale, 132.);
        fs::write(dir.join("config.json"), br#"{"version":0,"active":3}"#)?;
        assert_eq!(Config::load(&dir).active, 2);
        fs::remove_dir_all(dir)
    }
    #[test]
    fn invalid_profile_is_normalized() {
        let mut p: Profile =
            serde_json::from_str(r#"{"items":[{"id":200},{"id":1},{"id":1}],"scale":3000}"#)
                .unwrap();
        p.normalize();
        assert_eq!(p.items.len(), COUNT);
        assert_eq!(p.scale, 200.);
    }
}
