use std::{fs, io, path::Path};

use crate::config;

#[derive(Clone, serde::Serialize)]
pub struct Preferences {
    pub dark: bool,
    pub font_size: f32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: true,
            font_size: 15.,
        }
    }
}

impl Preferences {
    pub fn load(root: &Path) -> io::Result<Self> {
        let bytes = match fs::read(config::config_path(root)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let document: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&bytes)?;
        let mut preferences = Self::default();
        if let Some(theme) = document.get("theme") {
            preferences.dark = match theme.as_str() {
                Some("dark") => true,
                Some("light") => false,
                _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid theme")),
            };
        }
        if let Some(size) = document.get("fontSize") {
            preferences.font_size = size
                .as_f64()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid font size"))?
                as f32;
        }
        preferences.normalize()?;
        Ok(preferences)
    }

    fn normalize(&mut self) -> io::Result<()> {
        if !self.font_size.is_finite() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid font size",
            ));
        }
        self.font_size = self.font_size.clamp(11., 28.);
        Ok(())
    }

    pub fn save(&self, root: &Path) -> io::Result<()> {
        let mut value = self.clone();
        value.normalize()?;
        config::update_config(root, |document| {
            document.insert(
                "theme".into(),
                if value.dark { "dark" } else { "light" }.into(),
            );
            document.insert("fontSize".into(), value.font_size.into());
            Ok(())
        })
    }
}
