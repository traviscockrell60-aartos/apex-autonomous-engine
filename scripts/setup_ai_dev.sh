#!/data/data/com.termux/files/usr/bin/bash
set -e

echo "=== [1/4] Updating Termux & Installing proot-distro ==="
pkg update -y && pkg upgrade -y
pkg install -y proot-distro curl git

echo "=== [2/4] Installing Ubuntu Container ==="
if ! proot-distro list | grep -q "ubuntu.*installed"; then
  proot-distro install ubuntu
else
  echo "Ubuntu already installed, skipping download."
fi

echo "=== [3/4] Writing Internal Ubuntu Provisioning Script ==="
cat << 'UBUNTU_EOF' > /data/data/com.termux/files/usr/var/lib/proot-distro/installed-rootfs/ubuntu/root/provision.sh
#!/bin/bash
set -e

export DEBIAN_FRONTEND=noninteractive

echo "--- Fixing DNS & Updating Ubuntu Packages ---"
printf "nameserver 1.1.1.1\nnameserver 8.8.8.8\n" > /etc/resolv.conf
apt-get update -y && apt-get upgrade -y
apt-get install -y curl git build-essential python3 python3-pip python3-venv ca-certificates gnupg unzip

echo "--- Installing Node.js 22 LTS (Required by Claude Code / Gemini / Codex) ---"
mkdir -p /etc/apt/keyrings
curl -fsSL https://nodesource.com | gpg --dearmor --yes -o /etc/apt/keyrings/nodesource.gpg
echo "deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://nodesource.com nodistro main" > /etc/apt/sources.list.d/nodesource.list
apt-get update -y
apt-get install -y nodejs

echo "--- Configuring PATH & Environment Fixes ---"
mkdir -p "$HOME/.local/bin"
if ! grep -q '.local/bin' "$HOME/.bashrc"; then
  echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.bashrc"
fi
export PATH="$HOME/.local/bin:$PATH"

echo "--- Installing AI Coding CLIs (Claude Code, Gemini CLI, Codex CLI) ---"
npm install -g @anthropic-ai/claude-code@latest @google/gemini-cli@latest @openai/codex@latest

echo "--- Running Self-Check & Error Verification ---"
ERRORS=0
for cmd in node npm python3 git claude gemini codex; do
  if command -v "$cmd" >/dev/null 2>&1; then
    echo "[OK] $cmd -> $($cmd --version 2>&1 | head -n 1)"
  else
    echo "[FAIL] $cmd is missing or failed to execute!"
    ERRORS=$((ERRORS + 1))
  fi
done

if [ "$ERRORS" -gt 0 ]; then
  echo "Completed with $ERRORS error(s). Check output above."
  exit 1
else
  echo "ALL CHECKS PASSED WITH ZERO ERRORS!"
fi
UBUNTU_EOF

chmod +x /data/data/com.termux/files/usr/var/lib/proot-distro/installed-rootfs/ubuntu/root/provision.sh

echo "=== [4/4] Running Provisioning Inside Ubuntu ==="
proot-distro login ubuntu --shared-tmp -- bash /root/provision.sh

echo "=== Creating One-Word 'ubuntu' Shortcut in Termux ==="
if ! grep -q "alias ubuntu=" ~/.bashrc; then
  echo 'alias ubuntu="proot-distro login ubuntu --shared-tmp"' >> ~/.bashrc
fi
source ~/.bashrc
echo "Setup complete! Type 'ubuntu' anytime to enter your AI dev environment."
