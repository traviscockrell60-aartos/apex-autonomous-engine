import concurrent.futures
import os
import re
import socket
import subprocess

COMMON_PORTS = {
    22: "SSH (Linux/Mac/Pi)",
    80: "Web / Router",
    443: "HTTPS",
    445: "Windows SMB",
    3389: "Windows RDP",
    5900: "VNC",
    8022: "Termux SSH",
    8080: "Alt Web",
    62078: "Apple Sync"
}

def get_local_subnet():
    """Detects local Wi-Fi IP without netlink/root permissions."""
    # Method 1: UDP socket routing check (works without root on all Android versions)
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.connect(("8.8.8.8", 80))
        local_ip = s.getsockname()[0]
        s.close()
        subnet = ".".join(local_ip.split(".")[:3])
        return local_ip, subnet
    except Exception:
        pass

    # Method 2: Fallback to ifconfig parsing
    try:
        out = subprocess.check_output(["ifconfig"], text=True, stderr=subprocess.DEVNULL)
        for ip in re.findall(r"inet (?:addr:)?(\d+\.\d+\.\d+\.\d+)", out):
            if not ip.startswith("127."):
                return ip, ".".join(ip.split(".")[:3])
    except Exception:
        pass

    return None, None

def ping_ip(ip):
    """Pings an IP once with a fast 1-second timeout."""
    result = subprocess.run(
        ["ping", "-c", "1", "-W", "1", ip],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL
    )
    return result.returncode == 0

def check_ports(ip):
    """Checks common ports and returns a list of open port numbers."""
    open_ports = []
    for port in COMMON_PORTS:
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.settimeout(0.3)
        if sock.connect_ex((ip, port)) == 0:
            open_ports.append(port)
        sock.close()
    return open_ports

def analyze_host(ip):
    """Scans a single IP for life, hostname, and open ports."""
    if not ping_ip(ip):
        return None
    
    try:
        raw_host = socket.gethostbyaddr(ip)[0]
        hostname = raw_host.split(".")[0]
    except Exception:
        hostname = "Unknown"

    open_ports = check_ports(ip)
    service_names = [f"{p}:{COMMON_PORTS[p]}" for p in open_ports]
    
    return {
        "ip": ip,
        "hostname": hostname[:18],
        "ports": open_ports,
        "services": ", ".join(service_names) if service_names else "-"
    }

def connect_ssh(device):
    """Configures and launches the SSH connection for the chosen device."""
    ip = device["ip"]
    ports = device["ports"]

    default_port = "8022" if (8022 in ports and 22 not in ports) else "22"

    print(f"\n--- Connecting to {device['hostname']} ({ip}) ---")
    user = input("SSH username (leave blank for none): ").strip()
    port = input(f"SSH port [default {default_port}]: ").strip() or default_port

    target = f"{user}@{ip}" if user else ip
    cmd = ["ssh", "-p", port, target]

    print(f"\n[*] Launching: {' '.join(cmd)}\n")
    os.execvp("ssh", cmd)

def main():
    local_ip, subnet = get_local_subnet()
    if not subnet:
        print("[!] Error: Could not detect Wi-Fi subnet. Make sure Wi-Fi is on.")
        return

    print(f"[*] Your IP : {local_ip}")
    print(f"[*] Scanning: {subnet}.1 - {subnet}.254 ...\n")

    ips = [f"{subnet}.{i}" for i in range(1, 255)]
    active_devices = []

    with concurrent.futures.ThreadPoolExecutor(max_workers=60) as executor:
        for res in executor.map(analyze_host, ips):
            if res:
                active_devices.append(res)

    if not active_devices:
        print("[!] No devices found.")
        return

    print(f"{'#':<3} {'IP ADDRESS':<14} {'DEVICE NAME':<19} {'PORTS'}")
    print("-" * 58)
    for idx, dev in enumerate(active_devices, start=1):
        tag = "*" if dev["ip"] == local_ip else ""
        print(f"{idx:<3} {dev['ip']:<14} {dev['hostname'] + tag:<19} {dev['services']}")

    print("-" * 58)
    print("(* = Your device)")
    
    while True:
        choice = input("\nEnter device # to SSH (or 'q' to quit): ").strip().lower()
        if choice == 'q':
            break
        if choice.isdigit():
            idx = int(choice) - 1
            if 0 <= idx < len(active_devices):
                connect_ssh(active_devices[idx])
                break
        print("[!] Invalid number. Try again or enter 'q'.")

if __name__ == "__main__":
    main()
