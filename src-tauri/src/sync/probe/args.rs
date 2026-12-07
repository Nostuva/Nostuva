use std::collections::HashMap;
use std::path::PathBuf;

pub struct Args {
    pub command: String,
    options: HashMap<String, String>,
}

impl Args {
    pub fn from_env() -> Self {
        Self::from_words(std::env::args().skip(1).collect())
    }

    pub fn from_words(words: Vec<String>) -> Self {
        let mut raw = words.into_iter();
        let command = raw.next().unwrap_or_default();
        let mut options = HashMap::new();
        while let Some(flag) = raw.next() {
            let Some(name) = flag.strip_prefix("--") else {
                continue;
            };
            let value = match raw.next() {
                Some(value) if !value.starts_with("--") => value,
                _ => String::new(),
            };
            options.insert(name.to_string(), value);
        }
        Self { command, options }
    }

    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.options
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("--{name} is required"))
    }

    pub fn optional(&self, name: &str) -> Option<&str> {
        self.options.get(name).map(String::as_str)
    }

    pub fn path(&self, name: &str) -> Result<PathBuf, String> {
        self.text(name).map(PathBuf::from)
    }

    pub fn number(&self, name: &str, default: u64) -> Result<u64, String> {
        match self.options.get(name) {
            Some(value) => value
                .parse()
                .map_err(|_| format!("--{name} must be a number")),
            None => Ok(default),
        }
    }
}
