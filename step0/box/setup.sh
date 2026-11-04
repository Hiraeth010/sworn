#!/bin/bash
# Phase B, part 1: set up a freshly rented GPU box (Ubuntu 24.04, 2x H100 SXM, >= 330 GB RAM).
#
# Run as the box's normal login user (Lambda: "ubuntu"), never as root, inside tmux:
#   bash ~/fpv/box/setup.sh 2>&1 | tee ~/fpv/setup.log
# step0/wsl/box.sh push copies this folder, the calibration set and the vault prompts to ~/fpv first.
#
# What it does, following FlashProve 0.16's own docs (examples/maverick/README.md, prover/docs/build.md):
#   1. checks the machine (H100, driver >= 580, SHA extensions, RAM, local disk, Ubuntu 24.04)
#   2. installs g++ 13 and friends (the one sudo step)
#   3. Python 3.13.15 venv with FlashProve's pinned requirements
#   4. CUDA 13.2 Update 2 compiler from NVIDIA's pip packages (build.md's ten lines)
#   5. FlashProve at the commit we verified on the PC
#   6. weights directory: the five "weights are public" declarations + the calibration set
#   7. run.sh needs
# Safe to run again: each step skips what is already there.
set -euo pipefail
trap 'echo "STOP: line $LINENO failed: $BASH_COMMAND" >&2' ERR
umask 022   # FlashProve refuses directories that group or others can write (Lambda's default umask is 002)

FP_COMMIT=9e2bdd8f
CAL_SHA=a2ce04bd55b1b6fa2b9148744e087f5a2a484c1b3d525ea9fb2fc1ab8c6c2c02
PY=3.13.15
UV_VERSION=0.12.3
FPV=$HOME/fpv            # what box.sh push copied
BASE=$HOME/fp            # everything this script makes
FP=$BASE/FlashProve
W=$BASE/maverick M=$BASE/maverick/work F=$BASE/maverick/weights

log() { printf '\n== %s\n' "$*"; }
die() { printf '\nSTOP: %s\n' "$*" >&2; exit 1; }
[ "$(id -u)" != 0 ] || die "run as the normal user, not root (FlashProve refuses root)"

log "1. machine checks"
. /etc/os-release
echo "OS: $PRETTY_NAME"
[ "$VERSION_ID" = 24.04 ] || die "Ubuntu 24.04 needed (g++ 13, tested by FlashProve); this is $VERSION_ID. Relaunch with the 24.04 image."
nvidia-smi --query-gpu=index,name,memory.total,driver_version --format=csv,noheader
drv=$(nvidia-smi --query-gpu=driver_version --format=csv,noheader | head -1)
[ "${drv%%.*}" -ge 580 ] || die "NVIDIA driver $drv is older than 580, which CUDA 13 needs. See docs/phase-b-runbook.md, 'Driver too old'."
nvidia-smi --query-gpu=name --format=csv,noheader | head -1 | grep -q H100 || die "GPU 0 is not an H100"
used=$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits -i 0)
[ "$used" -lt 2048 ] || die "GPU 0 already has $used MiB in use; cp_commit/cp_prove need it free"
grep -m1 -qow sha_ni /proc/cpuinfo || die "CPU has no SHA extensions"
lscpu | grep -E '^(Model name|CPU\(s\)|NUMA node)' || true
avail=$(awk '/MemAvailable/ { print int($2 * 1024 / 1e9) }' /proc/meminfo)
echo "available RAM: $avail GB"
[ "$avail" -ge 330 ] || die "only $avail GB of RAM available; commit needs 330 GB"
mkdir -p "$BASE"
fs=$(df --output=fstype "$BASE" | tail -1 | tr -d ' ')
free_gb=$(df -B1000000000 --output=avail "$BASE" | tail -1 | tr -d ' ')
echo "disk at $BASE: $free_gb GB free, file system $fs"
[ "$free_gb" -ge 300 ] || die "need 300 GB free on a local disk at $BASE"
case $fs in nfs* | cifs | fuse* | 9p | virtiofs) die "$BASE is on $fs, not a local disk" ;; esac
if systemctl list-unit-files 2>/dev/null | grep -q nvidia-fabricmanager; then
  echo "fabric manager: $(systemctl is-active nvidia-fabricmanager || true)"
fi
nvidia-smi topo -m 2>/dev/null | head -4 || true

log "2. system packages (sudo)"
if ! command -v g++-13 >/dev/null || ! command -v tmux >/dev/null || ! command -v numactl >/dev/null; then
  sudo apt-get update -qq
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
    g++ make python3-pip unzip curl git tmux numactl util-linux coreutils findutils binutils >/dev/null
fi
g++ --version | head -1
[ "$(g++ -dumpversion | cut -d. -f1)" = 13 ] || die "g++ 13 must be first on PATH"

log "3. Python $PY"
export PATH=$HOME/.local/bin:$PATH
if ! command -v uv >/dev/null; then
  curl -LsSf "https://astral.sh/uv/$UV_VERSION/install.sh" | env UV_NO_MODIFY_PATH=1 sh
fi
[ -x "$BASE/venv/bin/python" ] || uv venv -q --seed --python "$PY" "$BASE/venv"
"$BASE/venv/bin/python" --version

log "5. FlashProve at $FP_COMMIT"   # before 3b and 4: needs requirements.txt
if [ ! -d "$FP/.git" ]; then
  git clone -q https://github.com/anthropics/FlashProve.git "$FP"
fi
git -C "$FP" checkout -q "$FP_COMMIT"
git -C "$FP" log --oneline -1
[ -z "$(git -C "$FP" status --porcelain --untracked-files=no)" ] || die "the FlashProve checkout has changed tracked files"

log "3b. FlashProve's pinned Python packages"
"$BASE/venv/bin/pip" install -q --require-hashes -r "$FP/requirements.txt"
"$BASE/venv/bin/python" -c 'import importlib.metadata as m, torch, numpy, gguf, pyarrow, tokenizers; print(*(f"{n} {m.version(n)}" for n in ("torch", "numpy", "gguf", "pyarrow", "tokenizers")))'

log "4. CUDA 13.2 Update 2 (nvcc 13.2.86) from NVIDIA's pip packages"
cuda=$HOME/cuda-13.2.86
if [ ! -x "$cuda/nvidia/cu13/bin/nvcc" ]; then
  rm -rf "$cuda"   # a half-finished earlier attempt
  mkdir "$cuda"
  "$BASE/venv/bin/python" -m pip install -q --target "$cuda" "cuda-toolkit[nvcc,cublas,cccl,crt,nvvm,cudart]==13.2.2"
  lib="$cuda/nvidia/cu13/lib"
  for n in cublasLt cublas cudart; do ln -s "lib$n.so.13" "$lib/lib$n.so"; done
  mkdir "$lib/stubs"
  ln -s "$(/sbin/ldconfig -p | awk '/libcuda\.so\.1 .*x86-64/ { print $NF; exit }')" "$lib/stubs/libcuda.so"
  chmod -R go-w "$cuda"
fi
export PATH="$cuda/nvidia/cu13/bin:$PATH"
nvcc --version | tail -2 | head -1
nvcc --version | grep -q 'V13.2.86' || die "nvcc is not 13.2.86"
/sbin/ldconfig -p | grep -q 'libcuda.so.1' || die "the loader cannot find libcuda.so.1 (driver library)"

log "env file"
cat >"$BASE/env.sh" <<EOF
# source ~/fp/env.sh in every new shell
umask 022
export PATH="$cuda/nvidia/cu13/bin:$BASE/venv/bin:\$HOME/.local/bin:\$PATH"
export BASE="$BASE" FP="$FP" W="$W" M="$M" F="$F" FPV="$FPV"
export CUDA_VISIBLE_DEVICES=0
cd "$FP"
EOF
echo "wrote $BASE/env.sh"

log "6. weights directory: declarations and calibration set"
if [ ! -d "$F" ]; then
  (umask 022; mkdir -p "$W" && mkdir "$F")
fi
cd "$FP"
while read -r sum name; do
  decl="$F/$name.weights-are-public"
  [ -f "$decl" ] || "$BASE/venv/bin/python" -I -c 'import os, sys; sys.tracebacklimit = 0; os.write(os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o644), (sys.argv[2] + "\n").encode())' "$decl" "$sum  $name"
done < <(tr -d '\r' < examples/maverick/weights.sha256)
find "$F" -maxdepth 1 -name "*.weights-are-public" | wc -l
if [ ! -f "$F/calibration_set.npy" ]; then
  [ -f "$FPV/data/calibration_set.npy" ] || die "no $FPV/data/calibration_set.npy: run 'step0/wsl/box.sh push' from the PC"
  cp "$FPV/data/calibration_set.npy" "$F/calibration_set.npy"
fi
echo "$CAL_SHA  $F/calibration_set.npy" | sha256sum -c --quiet || die "calibration set has the wrong SHA-256"
echo "calibration set: as expected"

log "7. run.sh needs"
export PATH="$BASE/venv/bin:$PATH"
examples/maverick/run.sh needs "$M" --weights "$F"

log "SETUP DONE. Next: bash ~/fpv/box/phase_b.sh b1   (in tmux; 2-3 hours)"
