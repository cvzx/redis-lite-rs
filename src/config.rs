use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Config {
    pub dir: PathBuf,
    pub db_filename: PathBuf,
}

impl Config {
    pub fn new(dir: PathBuf, db_filename: PathBuf) -> Config {
        Config { dir, db_filename }
    }

    pub fn from_file(path: impl AsRef<Path>) -> Result<Config> {
        let content = fs::read_to_string(path.as_ref())?;
        let config: Config = toml::from_str(&content)?;

        Ok(config)
    }

    pub fn db_path(&self) -> PathBuf {
        self.dir.join(&self.db_filename)
    }
}
