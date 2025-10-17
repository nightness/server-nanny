mod config;
mod monitors;

use config::Config;
use monitors::{ConnectivityMonitor, MemoryMonitor, CpuMonitor, ProcessMonitor, MonitorStatus};
use sysinfo::System;
use std::fs::{self, OpenOptions};
use std::io::Write as IoWrite;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use log::{info, warn, error, debug};
use chrono::Local;

const CONFIG_PATH: &str = "/etc/server-nanny/config.toml";
const STATE_FILE: &str = "/var/lib/server-nanny/state";
const REBOOT_LOG: &str = "/var/log/server-nanny/reboots.log";

#[derive(Debug)]
struct DaemonState {
    last_reboot_attempt: Option<u64>,
    reboot_count: u32,
}

impl DaemonState {
    fn load() -> Self {
        if let Ok(contents) = fs::read_to_string(STATE_FILE) {
            let parts: Vec<&str> = contents.split(',').collect();
            if parts.len() == 2 {
                if let (Ok(timestamp), Ok(count)) = (parts[0].parse(), parts[1].parse()) {
                    return DaemonState {
                        last_reboot_attempt: Some(timestamp),
                        reboot_count: count,
                    };
                }
            }
        }

        DaemonState {
            last_reboot_attempt: None,
            reboot_count: 0,
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let dir = Path::new(STATE_FILE).parent().unwrap();
        fs::create_dir_all(dir)?;

        let contents = format!(
            "{},{}",
            self.last_reboot_attempt.unwrap_or(0),
            self.reboot_count
        );

        fs::write(STATE_FILE, contents)?;
        Ok(())
    }

    fn can_reboot(&self, min_uptime_secs: u64) -> Result<bool, String> {
        let uptime_secs = get_system_uptime()?;

        // Check minimum uptime requirement
        if uptime_secs < min_uptime_secs {
            return Ok(false);
        }

        // Check if we recently attempted a reboot (boot loop protection)
        if let Some(last_reboot) = self.last_reboot_attempt {
            let current_time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| format!("Time error: {}", e))?
                .as_secs();

            let time_since_last = current_time.saturating_sub(last_reboot);

            // If we rebooted less than 10 minutes ago, something is wrong
            if time_since_last < 600 {
                error!(
                    "Boot loop detected! Last reboot was {} seconds ago (count: {})",
                    time_since_last, self.reboot_count
                );
                return Ok(false);
            }
        }

        Ok(true)
    }

    fn record_reboot(&mut self) -> std::io::Result<()> {
        let current_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("Time went backwards")
            .as_secs();

        self.last_reboot_attempt = Some(current_time);
        self.reboot_count += 1;
        self.save()
    }
}

fn get_system_uptime() -> Result<u64, String> {
    let uptime_str = fs::read_to_string("/proc/uptime")
        .map_err(|e| format!("Failed to read /proc/uptime: {}", e))?;

    let uptime_secs = uptime_str
        .split_whitespace()
        .next()
        .ok_or("Invalid uptime format")?
        .parse::<f64>()
        .map_err(|e| format!("Failed to parse uptime: {}", e))?;

    Ok(uptime_secs as u64)
}

fn log_reboot_reason(reason: &str, dry_run: bool) -> std::io::Result<()> {
    let log_dir = Path::new(REBOOT_LOG).parent().unwrap();
    fs::create_dir_all(log_dir)?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(REBOOT_LOG)?;

    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
    let mode = if dry_run { "[DRY-RUN]" } else { "" };

    writeln!(file, "{} {} Reboot triggered: {}", timestamp, mode, reason)?;
    Ok(())
}

fn perform_reboot(reason: &str, dry_run: bool, state: &mut DaemonState) -> Result<(), Box<dyn std::error::Error>> {
    error!("INITIATING REBOOT: {}", reason);

    // Log the reboot
    log_reboot_reason(reason, dry_run)?;

    if dry_run {
        warn!("DRY-RUN MODE: Would reboot now, but skipping actual reboot");
        return Ok(());
    }

    // Record the reboot attempt
    state.record_reboot()?;

    // Sync filesystems before reboot
    info!("Syncing filesystems...");
    unsafe {
        libc::sync();
    }

    // Give a moment for sync to complete
    std::thread::sleep(Duration::from_secs(2));

    // Perform the reboot using nix crate
    info!("Executing reboot command...");
    match nix::sys::reboot::reboot(nix::sys::reboot::RebootMode::RB_AUTOBOOT) {
        Ok(_) => {
            // If we get here, reboot was initiated
            info!("Reboot command executed successfully");
            std::thread::sleep(Duration::from_secs(60)); // Wait for reboot
            Ok(())
        }
        Err(e) => {
            error!("Failed to execute reboot: {}", e);
            Err(format!("Reboot failed: {}", e).into())
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    let dry_run = args.contains(&"--dry-run".to_string());
    let test_reboot = args.contains(&"--test-reboot".to_string());

    // Initialize logger
    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Info)
        .init();

    info!("Server Nanny daemon starting...");

    if dry_run {
        warn!("Running in DRY-RUN mode - no actual reboots will occur");
    }

    // Load configuration
    let config = match Config::load(CONFIG_PATH) {
        Ok(cfg) => {
            info!("Configuration loaded from {}", CONFIG_PATH);
            cfg
        }
        Err(e) => {
            error!("Failed to load config: {}", e);
            info!("Using default configuration");
            Config::default()
        }
    };

    // Ensure log directory exists
    let log_dir = Path::new(&config.logging.log_dir);
    fs::create_dir_all(log_dir)?;

    // Load daemon state
    let mut state = DaemonState::load();
    info!("Daemon state loaded (reboot count: {})", state.reboot_count);

    // Handle test-reboot mode
    if test_reboot {
        info!("TEST-REBOOT mode activated");

        match state.can_reboot(config.timeouts.minimum_uptime_secs) {
            Ok(true) => {
                info!("Reboot check passed, initiating test reboot...");
                perform_reboot("Manual test reboot requested", dry_run, &mut state)?;
            }
            Ok(false) => {
                let uptime = get_system_uptime()?;
                error!("Cannot reboot: System uptime is {} seconds (minimum: {} seconds)",
                    uptime, config.timeouts.minimum_uptime_secs);
                if let Some(last) = state.last_reboot_attempt {
                    let current = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
                    error!("Last reboot attempt was {} seconds ago", current - last);
                }
                std::process::exit(1);
            }
            Err(e) => {
                error!("Failed to check reboot eligibility: {}", e);
                std::process::exit(1);
            }
        }

        return Ok(());
    }

    // Initialize system monitoring
    let mut sys = System::new_all();
    sys.refresh_all();

    // Initialize monitors
    let mut connectivity_monitor = ConnectivityMonitor::new(
        config.monitoring.url.clone(),
        config.timeouts.internet_loss_secs,
    );

    let memory_monitor = MemoryMonitor::new(config.thresholds.memory_usage_percent);

    let mut cpu_monitor = CpuMonitor::new(
        config.thresholds.cpu_usage_percent,
        config.thresholds.cpu_high_duration_secs,
    );

    let mut process_monitor = ProcessMonitor::new();

    info!("All monitors initialized");
    info!("Monitoring URL: {}", config.monitoring.url);
    info!("Check interval: {} seconds", config.monitoring.check_interval_secs);
    info!("Minimum uptime before reboot: {} seconds", config.timeouts.minimum_uptime_secs);

    // Main monitoring loop
    let check_interval = Duration::from_secs(config.monitoring.check_interval_secs);

    loop {
        debug!("Running monitoring checks...");

        // Refresh system information
        sys.refresh_all();

        // Check connectivity
        let connectivity_result = connectivity_monitor.check().await;
        debug!("Connectivity: {:?}", connectivity_result);

        // Check memory
        let memory_result = memory_monitor.check(&sys);
        debug!("Memory: {:?}", memory_result);

        // Check CPU
        let cpu_result = cpu_monitor.check(&sys);
        debug!("CPU: {:?}", cpu_result);

        // Check processes
        let process_result = process_monitor.check(&sys);
        debug!("Processes: {:?}", process_result);

        // Determine if reboot is needed
        let critical_results: Vec<_> = vec![
            &connectivity_result,
            &memory_result,
            &cpu_result,
            &process_result,
        ]
        .into_iter()
        .filter(|r| r.status == MonitorStatus::Critical)
        .collect();

        if !critical_results.is_empty() {
            error!("CRITICAL CONDITIONS DETECTED:");
            for result in &critical_results {
                error!("  - {}", result.message);
            }

            // Check if we can reboot
            match state.can_reboot(config.timeouts.minimum_uptime_secs) {
                Ok(true) => {
                    let reasons: Vec<String> = critical_results
                        .iter()
                        .map(|r| r.message.clone())
                        .collect();

                    let reason = reasons.join("; ");

                    error!("System is eligible for reboot. Initiating reboot...");
                    perform_reboot(&reason, dry_run, &mut state)?;

                    // If we're in dry-run mode, we'll reach this point
                    if dry_run {
                        info!("Dry-run reboot completed, continuing monitoring...");
                    }
                }
                Ok(false) => {
                    let uptime = get_system_uptime()?;
                    warn!(
                        "Critical condition detected but cannot reboot yet (uptime: {}s, required: {}s)",
                        uptime, config.timeouts.minimum_uptime_secs
                    );
                }
                Err(e) => {
                    error!("Failed to check reboot eligibility: {}", e);
                }
            }
        }

        // Sleep until next check
        tokio::time::sleep(check_interval).await;
    }
}
