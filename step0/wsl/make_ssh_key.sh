#!/bin/bash
# Make (once) the SSH key used to drive the rented GPU box from WSL. Prints only the PUBLIC key.
set -euo pipefail
mkdir -p ~/.ssh && chmod 700 ~/.ssh
[ -f ~/.ssh/flashprove_gpu ] || ssh-keygen -q -t ed25519 -N "" -C "flashprove-gpu-box" -f ~/.ssh/flashprove_gpu
cat ~/.ssh/flashprove_gpu.pub
