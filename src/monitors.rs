use sysinfo::System;
use std::time::{Duration, Instant};
use log::{warn, error};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MonitorStatus {
    Healthy,
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct MonitorResult {
    pub status: MonitorStatus,
    pub message: String,
}

impl MonitorResult {
    pub fn healthy(message: String) -> Self {
        Self { status: MonitorStatus::Healthy, message }
    }

    pub fn warning(message: String) -> Self {
        Self { status: MonitorStatus::Warning, message }
    }

    pub fn critical(message: String) -> Self {
        Self { status: MonitorStatus::Critical, message }
    }
}

pub struct ConnectivityMonitor {
    url: String,
    client: reqwest::Client,
    last_success: Option<Instant>,
    failure_start: Option<Instant>,
    timeout_duration: Duration,
}

impl ConnectivityMonitor {
    pub fn new(url: String, timeout_secs: u64) -> Self {
        Self {
            url,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("Failed to create HTTP client"),
            last_success: Some(Instant::now()),
            failure_start: None,
            timeout_duration: Duration::from_secs(timeout_secs),
        }
    }

    pub async fn check(&mut self) -> MonitorResult {
        match self.client.get(&self.url).send().await {
            Ok(response) if response.status().is_success() => {
                self.last_success = Some(Instant::now());
                self.failure_start = None;
                MonitorResult::healthy(format!("Connectivity OK: {}", self.url))
            }
            Ok(response) => {
                let status = response.status();
                self.handle_failure(format!("HTTP error: {}", status))
            }
            Err(e) => {
                self.handle_failure(format!("Connection failed: {}", e))
            }
        }
    }

    fn handle_failure(&mut self, error_msg: String) -> MonitorResult {
        let now = Instant::now();

        if self.failure_start.is_none() {
            self.failure_start = Some(now);
            warn!("Connectivity check failed: {}", error_msg);
            return MonitorResult::warning(error_msg);
        }

        let failure_duration = now.duration_since(self.failure_start.unwrap());

        if failure_duration >= self.timeout_duration {
            error!(
                "Internet connectivity lost for {:?} - CRITICAL",
                failure_duration
            );
            MonitorResult::critical(format!(
                "No internet connectivity for {:?}",
                failure_duration
            ))
        } else {
            warn!(
                "Connectivity failing for {:?} (threshold: {:?})",
                failure_duration, self.timeout_duration
            );
            MonitorResult::warning(format!(
                "Connectivity issues for {:?}",
                failure_duration
            ))
        }
    }
}

pub struct MemoryMonitor {
    threshold_percent: f32,
}

impl MemoryMonitor {
    pub fn new(threshold_percent: f32) -> Self {
        Self { threshold_percent }
    }

    pub fn check(&self, sys: &System) -> MonitorResult {
        let total_memory = sys.total_memory();
        let used_memory = sys.used_memory();
        let usage_percent = (used_memory as f32 / total_memory as f32) * 100.0;

        if usage_percent >= self.threshold_percent {
            error!(
                "Memory usage critical: {:.2}% (threshold: {:.2}%)",
                usage_percent, self.threshold_percent
            );
            MonitorResult::critical(format!(
                "Memory usage at {:.2}% (threshold: {:.2}%)",
                usage_percent, self.threshold_percent
            ))
        } else if usage_percent >= self.threshold_percent - 5.0 {
            warn!(
                "Memory usage high: {:.2}% (threshold: {:.2}%)",
                usage_percent, self.threshold_percent
            );
            MonitorResult::warning(format!(
                "Memory usage at {:.2}%",
                usage_percent
            ))
        } else {
            MonitorResult::healthy(format!(
                "Memory usage normal: {:.2}%",
                usage_percent
            ))
        }
    }
}

pub struct CpuMonitor {
    threshold_percent: f32,
    high_duration_threshold: Duration,
    high_start: Option<Instant>,
}

impl CpuMonitor {
    pub fn new(threshold_percent: f32, high_duration_secs: u64) -> Self {
        Self {
            threshold_percent,
            high_duration_threshold: Duration::from_secs(high_duration_secs),
            high_start: None,
        }
    }

    pub fn check(&mut self, sys: &System) -> MonitorResult {
        let cpu_usage = sys.global_cpu_usage();

        if cpu_usage >= self.threshold_percent {
            let now = Instant::now();

            if self.high_start.is_none() {
                self.high_start = Some(now);
                warn!(
                    "CPU usage high: {:.2}% (threshold: {:.2}%)",
                    cpu_usage, self.threshold_percent
                );
                return MonitorResult::warning(format!(
                    "CPU usage at {:.2}%",
                    cpu_usage
                ));
            }

            let high_duration = now.duration_since(self.high_start.unwrap());

            if high_duration >= self.high_duration_threshold {
                error!(
                    "CPU usage critical: {:.2}% for {:?} (threshold: {:?})",
                    cpu_usage, high_duration, self.high_duration_threshold
                );
                MonitorResult::critical(format!(
                    "CPU maxed at {:.2}% for {:?}",
                    cpu_usage, high_duration
                ))
            } else {
                warn!(
                    "CPU usage high: {:.2}% for {:?}",
                    cpu_usage, high_duration
                );
                MonitorResult::warning(format!(
                    "CPU at {:.2}% for {:?}",
                    cpu_usage, high_duration
                ))
            }
        } else {
            self.high_start = None;
            MonitorResult::healthy(format!(
                "CPU usage normal: {:.2}%",
                cpu_usage
            ))
        }
    }
}

pub struct ProcessMonitor {
    last_process_count: usize,
    stable_count: usize,
    deadlock_threshold: usize,
}

impl ProcessMonitor {
    pub fn new() -> Self {
        Self {
            last_process_count: 0,
            stable_count: 0,
            deadlock_threshold: 10, // 10 consecutive checks with same count
        }
    }

    pub fn check(&mut self, sys: &System) -> MonitorResult {
        let process_count = sys.processes().len();

        // Check if process count hasn't changed
        if process_count == self.last_process_count && self.last_process_count > 0 {
            self.stable_count += 1;
        } else {
            self.stable_count = 0;
            self.last_process_count = process_count;
        }

        // If process count is suspiciously stable, might indicate deadlock
        if self.stable_count >= self.deadlock_threshold {
            warn!(
                "Process count unchanged for {} checks - possible deadlock",
                self.stable_count
            );
            MonitorResult::warning(format!(
                "System appears stalled ({} processes, {} checks)",
                process_count, self.stable_count
            ))
        } else {
            MonitorResult::healthy(format!(
                "Process activity normal ({} processes)",
                process_count
            ))
        }
    }
}
