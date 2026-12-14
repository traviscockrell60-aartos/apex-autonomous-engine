#!/data/data/com.termux/files/usr/bin/bash

echo "========================================"
echo "       TERMUX WI-FI DIAGNOSTICS         "
echo "========================================"

# 1. Current Connection Details
echo -e "\n[+] Current Wi-Fi Connection:"
CONN_INFO=$(termux-wifi-connectioninfo)
IP_ADDR=$(echo "$CONN_INFO" | jq -r '.ip // empty')
echo "$CONN_INFO" | jq -r '"  SSID:       \(.ssid)\n  BSSID:      \(.bssid)\n  RSSI:       \(.rssi) dBm\n  Link Speed: \(.link_speed_mbps) Mbps\n  Frequency:  \(.frequency_mhz) MHz\n  IP Address: \(.ip)"'

# 2. Gateway & DNS (Fallback for Android 11+ / One UI)
GATEWAY=$(getprop dhcp.wlan0.gateway 2>/dev/null)
[ -z "$GATEWAY" ] && [ -n "$IP_ADDR" ] && GATEWAY="${IP_ADDR%.*}.1"
DNS1=$(nslookup google.com 2>/dev/null | awk '/^Server:/ {print $2; exit}')

echo -e "\n[+] Network Routing & DNS:"
echo "  Router Gateway (Est.): ${GATEWAY:-Not Found}"
echo "  Active DNS Server:     ${DNS1:-Not Found}"

# 3. Local Gateway Ping (Checks router stability)
if [ -n "$GATEWAY" ]; then
    echo -e "\n[+] Pinging Router ($GATEWAY)..."
    ping -c 4 -W 2 "$GATEWAY" | tail -n 2
fi

# 4. External Internet & Packet Loss Test
echo -e "\n[+] Testing Internet Connectivity (8.8.8.8)..."
ping -c 4 -W 2 8.8.8.8 | tail -n 2

# 5. DNS Resolution Check
echo -e "\n[+] Testing DNS Resolution (google.com)..."
if [ -n "$DNS1" ]; then
    echo "  DNS Status: OK"
else
    echo "  DNS Status: FAILED (Check DNS settings)"
fi

# 6. Nearby Networks (Channel Interference)
echo -e "\n[+] Nearby Access Points (Top 5 by Signal):"
SCAN_INFO=$(termux-wifi-scaninfo)
if echo "$SCAN_INFO" | jq -e 'type == "array"' >/dev/null 2>&1; then
    echo "$SCAN_INFO" | jq -r 'sort_by(-.rssi) | .[:5][] | "  \(.rssi) dBm | \(.frequency_mhz) MHz | \(.ssid) (\(.bssid))"'
else
    echo "  Scan unavailable (Turn on phone Location/GPS and grant Termux:API permission)"
fi

echo -e "\n========================================"

