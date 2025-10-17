# Server Nanny

A robust system monitoring daemon written in Rust that acts as a "dead man's switch" for servers. It monitors critical system conditions and automatically reboots the system when necessary to maintain uptime, with built-in protections against boot loops.

## Features

- **Internet Connectivity Monitoring**: Checks connectivity to a configured URL and triggers reboot after prolonged loss
- **Memory Usage Monitoring**: Monitors memory usage and reboots when critically high (>95% by default)
- **CPU Usage Monitoring**: Detects sustained high CPU usage (>95% for >5 minutes by default)
- **Process Deadlock Detection**: Identifies potential system stalls
- **Boot Loop Protection**: Prevents accidental reboot loops with minimum uptime checks
- **Comprehensive Logging**: All events and reboots are logged with timestamps and reasons
- **Dry-Run Mode**: Test the daemon without actually rebooting
- **Test Mode**: Manual reboot trigger for testing purposes

## Security Considerations

This daemon runs with root privileges to perform system reboots. Security measures:

- Configuration file restricted to root:root with 0600 permissions
- State file protected in /var/lib/server-nanny/
- Systemd hardening features enabled (where compatible with reboot capability)
- Minimal privileged code sections
- Input validation on all configuration values
- SUID option available but **NOT RECOMMENDED** (use systemd service instead)

## Installation

### Prerequisites

- Rust toolchain (install from https://rustup.rs/)
- Linux system with systemd
- Root access

### Quick Install

```bash
sudo ./install.sh
```

The install script will:
1. Prompt for your monitoring URL
2. Build the release binary
3. Create necessary directories
4. Generate configuration file
5. Install systemd service
6. Optionally enable and start the service

### Manual Installation

1. Build the project:
```bash
cargo build --release
```

2. Copy the binary:
```bash
sudo cp target/release/server-nanny /usr/local/bin/
sudo chmod 755 /usr/local/bin/server-nanny
sudo chown root:root /usr/local/bin/server-nanny
```

3. Create directories:
```bash
sudo mkdir -p /etc/server-nanny
sudo mkdir -p /var/log/server-nanny
sudo mkdir -p /var/lib/server-nanny
```

4. Create configuration (see config.toml.example):
```bash
sudo cp config.toml.example /etc/server-nanny/config.toml
sudo chmod 600 /etc/server-nanny/config.toml
sudo nano /etc/server-nanny/config.toml  # Edit as needed
```

5. Install systemd service:
```bash
sudo cp server-nanny.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable server-nanny
sudo systemctl start server-nanny
```

## Configuration

Edit `/etc/server-nanny/config.toml`:

```toml
[monitoring]
url = "https://yoursite.com"  # URL to monitor
check_interval_secs = 30       # How often to check

[thresholds]
memory_usage_percent = 95.0    # Memory threshold
cpu_usage_percent = 95.0       # CPU threshold
cpu_high_duration_secs = 300   # CPU must be high this long

[timeouts]
internet_loss_secs = 300       # Internet must be down this long
minimum_uptime_secs = 300      # Minimum uptime before any reboot

[logging]
log_dir = "/var/log/server-nanny"
log_level = "info"
```

## Testing

### Testing Without Risk of Actual Reboot

**IMPORTANT**: Always test in dry-run mode first!

#### 1. Dry-Run Mode

Test the daemon without actually rebooting:

```bash
sudo /usr/local/bin/server-nanny --dry-run
```

This will:
- Run all monitoring checks
- Log what *would* trigger a reboot
- Never actually reboot the system
- Continue monitoring indefinitely

Watch the output to see monitoring in action:
```bash
# In another terminal
sudo journalctl -u server-nanny -f
```

#### 2. Test Manual Reboot Trigger (Dry-Run)

Test the reboot mechanism without rebooting:

```bash
sudo /usr/local/bin/server-nanny --test-reboot --dry-run
```

This will:
- Check if system meets reboot requirements
- Log the reboot attempt
- Exit without actually rebooting

**Output examples:**
- Success: "DRY-RUN MODE: Would reboot now, but skipping actual reboot"
- Blocked: "Cannot reboot: System uptime is X seconds (minimum: Y seconds)"

#### 3. Simulate Critical Conditions

**Memory Test**: Create a memory-intensive process
```bash
# Install stress-ng if not available
sudo apt-get install stress-ng

# Stress memory to 95%+ (adjust based on your RAM)
stress-ng --vm 2 --vm-bytes 90% --timeout 30s
```

**CPU Test**: Max out CPU
```bash
# Max out all CPU cores for 6 minutes (longer than 5-minute threshold)
stress-ng --cpu 0 --timeout 360s
```

**Network Test**: Temporarily break network connectivity
```bash
# Block outgoing HTTPS (temporarily)
sudo iptables -A OUTPUT -p tcp --dport 443 -j DROP

# Wait 6+ minutes for timeout, monitor logs
sudo journalctl -u server-nanny -f

# Restore connectivity
sudo iptables -D OUTPUT -p tcp --dport 443 -j DROP
```

#### 4. Test Boot Loop Protection

Check the state file:
```bash
sudo cat /var/lib/server-nanny/state
# Format: timestamp,reboot_count
```

The daemon will refuse to reboot if:
- System uptime < minimum_uptime_secs (default 300s)
- Last reboot was < 10 minutes ago

### Testing With Actual Reboots

**WARNING**: Only test actual reboots on non-production systems!

#### 5. Real Reboot Test

Once confident with dry-run testing:

```bash
# Test the actual reboot mechanism
sudo /usr/local/bin/server-nanny --test-reboot
```

System will reboot if:
- Uptime > 5 minutes
- No reboot in last 10 minutes

#### 6. Production Deployment

Enable the service:
```bash
sudo systemctl enable server-nanny
sudo systemctl start server-nanny
```

Monitor for the first few hours:
```bash
# Watch logs
sudo journalctl -u server-nanny -f

# Check status
sudo systemctl status server-nanny

# View reboot log
sudo cat /var/log/server-nanny/reboots.log
```

## Monitoring and Logs

### View Live Logs
```bash
sudo journalctl -u server-nanny -f
```

### View Reboot History
```bash
sudo cat /var/log/server-nanny/reboots.log
```

Each reboot is logged with:
- Timestamp
- Reason for reboot
- Whether it was a dry-run

### Check Daemon State
```bash
sudo cat /var/lib/server-nanny/state
```

Shows:
- Last reboot attempt timestamp
- Total reboot count

### Service Management
```bash
# Status
sudo systemctl status server-nanny

# Stop
sudo systemctl stop server-nanny

# Restart
sudo systemctl restart server-nanny

# Disable
sudo systemctl disable server-nanny
```

## Troubleshooting

### Daemon Won't Start
```bash
# Check logs for errors
sudo journalctl -u server-nanny -n 50

# Verify configuration
sudo /usr/local/bin/server-nanny --dry-run

# Check permissions
ls -la /etc/server-nanny/config.toml
ls -la /usr/local/bin/server-nanny
```

### False Positives

If the daemon is triggering reboots too aggressively:

1. Adjust thresholds in `/etc/server-nanny/config.toml`
2. Increase timeout values
3. Increase check interval
4. Restart service: `sudo systemctl restart server-nanny`

### Boot Loop Detected

If you see "Boot loop detected" in logs:
1. System is rebooting too frequently
2. Check `/var/log/server-nanny/reboots.log` for reasons
3. Fix underlying issue causing repeated reboots
4. May need to boot into recovery mode to disable service

### Network Check Failing

If connectivity checks fail but network works:
1. Verify URL is accessible: `curl -I https://your-url.com`
2. Check DNS resolution: `nslookup your-url.com`
3. Verify firewall rules
4. Try different monitoring URL

## Uninstallation

```bash
# Stop and disable service
sudo systemctl stop server-nanny
sudo systemctl disable server-nanny

# Remove files
sudo rm /usr/local/bin/server-nanny
sudo rm /etc/systemd/system/server-nanny.service
sudo rm -rf /etc/server-nanny
sudo rm -rf /var/log/server-nanny
sudo rm -rf /var/lib/server-nanny

# Reload systemd
sudo systemctl daemon-reload
```

## Architecture

### Components

- **config.rs**: Configuration loading and validation
- **monitors.rs**: Individual monitoring modules (connectivity, memory, CPU, processes)
- **main.rs**: Main daemon loop, reboot logic, state management

### Monitoring Flow

1. Load configuration and state
2. Initialize all monitors
3. Loop every `check_interval_secs`:
   - Refresh system information
   - Run all monitors
   - Collect critical status results
   - If critical conditions exist:
     - Check if reboot is allowed (uptime, boot loop)
     - Log and execute reboot if allowed

### Reboot Safety

1. **Minimum uptime check**: System must be up for at least 5 minutes
2. **Boot loop prevention**: Won't reboot if last reboot was <10 minutes ago
3. **Filesystem sync**: Calls `sync()` before reboot
4. **Graceful reboot**: Uses proper reboot syscall via nix crate

## Contributing

Issues and pull requests welcome! Please ensure:
- Code compiles without warnings
- Security implications are considered
- Test in dry-run mode
- Update documentation

## License

See LICENSE file.

## Disclaimer

This software can automatically reboot your system. Test thoroughly in dry-run mode before production use. The authors are not responsible for any data loss or downtime.
