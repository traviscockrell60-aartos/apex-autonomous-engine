#!/data/data/com.termux/files/usr/bin/bash
killall -9 llama-server python3 zerostack 2>/dev/null
sleep 1
termux-wake-lock 2>/dev/null
llama-server -m ~/models/qwen3-4b-abliterated.gguf -t 4 -np 1 -c 4096 -fa on --reasoning-budget 0 --port 8080 > ~/llama.log 2>&1 &
echo "Loading 4B model into RAM..."
H="127.0.0.1"
until curl -s "http://$H:8080/health" | grep -q "ok"; do sleep 1; done
cd ~/work && zerostack --provider local --model local-model --prompts-dir ~/.config/zerostack/prompts --no-tools
