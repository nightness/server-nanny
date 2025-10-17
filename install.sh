#!/bin/bash

set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Check if running as root
if [ "$EUID" -ne 0 ]; then
    echo -e "${RED}Error: This script must be run as root${NC}"
    echo "Please run with: sudo ./install.sh"
    exit 1
fi

echo -e "${GREEN}========================================${NC}"
echo -e "${GREEN}  Server Nanny Installation Script${NC}"
echo -e "${GREEN}========================================${NC}"
echo ""

# Check if binary already exists
if [ ! -f "target/release/server-nanny" ]; then
    echo -e "${YELLOW}Binary not found. Building is required.${NC}"
    echo ""

    # Get the original user who ran sudo
    if [ -n "$SUDO_USER" ]; then
        ORIGINAL_USER="$SUDO_USER"
        USER_HOME=$(getent passwd "$SUDO_USER" | cut -d: -f6)

        # Check if user has cargo installed
        if [ -f "$USER_HOME/.cargo/bin/cargo" ]; then
            echo -e "${YELLOW}Building as user $ORIGINAL_USER...${NC}"

            # Prompt for monitoring URL first
            read -p "Enter the URL to monitor for connectivity (e.g., https://yoursite.com): " MONITOR_URL

            if [ -z "$MONITOR_URL" ]; then
                echo -e "${RED}Error: URL cannot be empty${NC}"
                exit 1
            fi

            # Build as the original user
            sudo -u "$ORIGINAL_USER" "$USER_HOME/.cargo/bin/cargo" build --release

            if [ $? -ne 0 ]; then
                echo -e "${RED}Build failed!${NC}"
                exit 1
            fi
        else
            echo -e "${RED}Error: Cargo not found for user $ORIGINAL_USER${NC}"
            echo "Please build first as your user:"
            echo "  cargo build --release"
            echo "Then run this script again."
            exit 1
        fi
    else
        echo -e "${RED}Error: Binary not found and cannot determine original user${NC}"
        echo "Please build first:"
        echo "  cargo build --release"
        echo "Then run this script again with sudo."
        exit 1
    fi
else
    echo -e "${GREEN}Using existing binary at target/release/server-nanny${NC}"

    # Prompt for monitoring URL
    echo ""
    echo -e "${YELLOW}Configuration:${NC}"
    echo ""
    read -p "Enter the URL to monitor for connectivity (e.g., https://yoursite.com): " MONITOR_URL

    if [ -z "$MONITOR_URL" ]; then
        echo -e "${RED}Error: URL cannot be empty${NC}"
        exit 1
    fi
fi

echo -e "${GREEN}Build successful!${NC}"
echo ""

# Create directories
echo -e "${YELLOW}Creating directories...${NC}"
mkdir -p /etc/server-nanny
mkdir -p /var/log/server-nanny
mkdir -p /var/lib/server-nanny

# Set proper permissions
chmod 755 /etc/server-nanny
chmod 755 /var/log/server-nanny
chmod 755 /var/lib/server-nanny

# Create configuration file
echo -e "${YELLOW}Creating configuration file...${NC}"
cat > /etc/server-nanny/config.toml <<EOF
# Server Nanny Configuration File

[monitoring]
url = "$MONITOR_URL"
check_interval_secs = 30

[thresholds]
memory_usage_percent = 95.0
cpu_usage_percent = 95.0
cpu_high_duration_secs = 300

[timeouts]
internet_loss_secs = 300
minimum_uptime_secs = 300

[logging]
log_dir = "/var/log/server-nanny"
log_level = "info"
EOF

chmod 600 /etc/server-nanny/config.toml
chown root:root /etc/server-nanny/config.toml

echo -e "${GREEN}Configuration created at /etc/server-nanny/config.toml${NC}"

# Copy binary
echo -e "${YELLOW}Installing binary...${NC}"
cp target/release/server-nanny /usr/local/bin/server-nanny
chmod 755 /usr/local/bin/server-nanny
chown root:root /usr/local/bin/server-nanny

echo ""
echo -e "${YELLOW}SUID Configuration:${NC}"
echo "The daemon needs root privileges to reboot the system."
echo "You have two options:"
echo "  1. Run as systemd service (root) - RECOMMENDED"
echo "  2. Set SUID bit on binary (NOT RECOMMENDED - security risk)"
echo ""
read -p "Do you want to set the SUID bit? (y/N): " -n 1 -r SUID_CHOICE
echo ""

if [[ $SUID_CHOICE =~ ^[Yy]$ ]]; then
    chmod u+s /usr/local/bin/server-nanny
    echo -e "${YELLOW}Warning: SUID bit set. This is a security risk!${NC}"
else
    echo -e "${GREEN}SUID bit not set. Will run as root via systemd.${NC}"
fi

# Install systemd service
echo ""
echo -e "${YELLOW}Installing systemd service...${NC}"
cp server-nanny.service /etc/systemd/system/
chmod 644 /etc/systemd/system/server-nanny.service

# Reload systemd
systemctl daemon-reload

echo -e "${GREEN}Service installed!${NC}"
echo ""

# Ask to enable and start service
read -p "Do you want to enable and start the service now? (y/N): " -n 1 -r START_CHOICE
echo ""

if [[ $START_CHOICE =~ ^[Yy]$ ]]; then
    systemctl enable server-nanny
    systemctl start server-nanny

    echo ""
    echo -e "${GREEN}Service enabled and started!${NC}"
    echo ""
    echo "Check status with: systemctl status server-nanny"
    echo "View logs with: journalctl -u server-nanny -f"
else
    echo ""
    echo -e "${YELLOW}Service not started.${NC}"
    echo "To start manually:"
    echo "  systemctl enable server-nanny"
    echo "  systemctl start server-nanny"
fi

echo ""
echo -e "${GREEN}========================================${NC}"
echo -e "${GREEN}  Installation Complete!${NC}"
echo -e "${GREEN}========================================${NC}"
echo ""
echo "Important files:"
echo "  Binary:        /usr/local/bin/server-nanny"
echo "  Config:        /etc/server-nanny/config.toml"
echo "  Service:       /etc/systemd/system/server-nanny.service"
echo "  Logs:          /var/log/server-nanny/"
echo "  State:         /var/lib/server-nanny/state"
echo "  Reboot log:    /var/log/server-nanny/reboots.log"
echo ""
echo "Useful commands:"
echo "  Test (dry-run):    /usr/local/bin/server-nanny --dry-run"
echo "  Test reboot:       /usr/local/bin/server-nanny --test-reboot --dry-run"
echo "  View status:       systemctl status server-nanny"
echo "  View logs:         journalctl -u server-nanny -f"
echo "  Stop service:      systemctl stop server-nanny"
echo "  Restart service:   systemctl restart server-nanny"
echo ""
echo -e "${YELLOW}Note: It's recommended to test in dry-run mode first!${NC}"
echo ""
