use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Config {
    pub monitoring: MonitoringConfig,
    pub thresholds: ThresholdConfig,
    pub timeouts: TimeoutConfig,
    pub logging: LoggingConfig,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MonitoringConfig {
    pub url: String,
    pub check_interval_secs: u64,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ThresholdConfig {
    pub memory_usage_percent: f32,
    pub cpu_usage_percent: f32,
    pub cpu_high_duration_secs: u64,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct TimeoutConfig {
    pub internet_loss_secs: u64,
    pub minimum_uptime_secs: u64,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoggingConfig {
    pub log_dir: String,
    pub log_level: String,
}

impl Config {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let contents = fs::read_to_string(path)?;
        let config: Config = toml::from_str(&contents)?;

        // Validate configuration
        config.validate()?;

        Ok(config)
    }

    fn validate(&self) -> Result<(), Box<dyn std::error::Error>> {
        if self.monitoring.url.is_empty() {
            return Err("Monitoring URL cannot be empty".into());
        }

        if self.thresholds.memory_usage_percent <= 0.0 || self.thresholds.memory_usage_percent > 100.0 {
            return Err("Memory usage threshold must be between 0 and 100".into());
        }

        if self.thresholds.cpu_usage_percent <= 0.0 || self.thresholds.cpu_usage_percent > 100.0 {
            return Err("CPU usage threshold must be between 0 and 100".into());
        }

        if self.timeouts.minimum_uptime_secs < 60 {
            return Err("Minimum uptime must be at least 60 seconds".into());
        }

        Ok(())
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            monitoring: MonitoringConfig {
                url: "https://example.com".to_string(),
                check_interval_secs: 30,
            },
            thresholds: ThresholdConfig {
                memory_usage_percent: 95.0,
                cpu_usage_percent: 95.0,
                cpu_high_duration_secs: 300,
            },
            timeouts: TimeoutConfig {
                internet_loss_secs: 300,
                minimum_uptime_secs: 300,
            },
            logging: LoggingConfig {
                log_dir: "/var/log/server-nanny".to_string(),
                log_level: "info".to_string(),
            },
        }
    }
}
