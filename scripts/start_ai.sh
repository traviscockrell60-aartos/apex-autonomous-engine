#!/data/data/com.termux/files/usr/bin/bash
pkill -x llama-server 2>/dev/null
sleep 1
nohup llama-server   -m "$HOME/.cache/huggingface/hub/models--bartowski--Qwen2.5-Coder-3B-Instruct-abliterated-GGUF/snapshots/d3030e6c3380c87316eeb6b35cdf5c94a68f1986/Qwen2.5-Coder-3B-Instruct-abliterated-Q4_K_M.gguf"   --alias qwen3-8b-abliterated   --host 127.0.0.1   --port 9931   -c 8192   -np 1   -t 4   -fa on   --jinja   > ~/llama_9931.log 2>&1 &
sleep 5
