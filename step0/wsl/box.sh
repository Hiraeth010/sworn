#!/bin/bash
# Drive the rented GPU box from WSL (Ubuntu-24.04, user dev), with the key from make_ssh_key.sh.
#
#   box.sh push   IP     copy step0/box, vault_prompts.json and the calibration set to ~/fpv on the box
#   box.sh start  IP NAME 'COMMAND'   run COMMAND in a detached tmux session NAME on the box
#   box.sh tail   IP NAME [LINES]     show the last lines of that session
#   box.sh ssh    IP     interactive shell
#   box.sh run    IP FILE   run a local bash script on the box (stdin), print its output
#   box.sh pull   IP     copy ~/fp/results.tgz to step0/results/ on the PC and unpack it
#   box.sh tunnel IP     forward 127.0.0.1:8787 to the box's prover service (serve.sh); Ctrl-C to close
#
# The login user is "ubuntu" (Lambda's default); set BOX_USER to change it.
set -euo pipefail
cmd=${1:-} ip=${2:-}
[ -n "$cmd" ] && [ -n "$ip" ] || { sed -n '2,11p' "$0"; exit 2; }
U=${BOX_USER:-ubuntu}
REPO=/mnt/d/flashprove-vault
KEY=$HOME/.ssh/flashprove_gpu
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=30 "$U@$ip")

case $cmd in
push)
  [ -f "$REPO/step0/data/calibration_set.npy" ] || { echo "no calibration set on the PC"; exit 1; }
  tar -C "$REPO/step0" -cf - box vault_prompts.json data/calibration_set.npy | "${SSH[@]}" 'mkdir -p ~/fpv && tar -C ~/fpv -xf - && find ~/fpv -name "*.sh" -exec sed -i "s/\r$//" {} + && ls -la ~/fpv ~/fpv/box ~/fpv/data'
  ;;
start)
  name=${3:?session name} run=${4:?command}
  "${SSH[@]}" "tmux new-session -d -s $(printf %q "$name") $(printf %q "$run; echo; echo '[session finished: exit '\$?']'; exec bash")"
  echo "started tmux session $name on $ip"
  ;;
tail)
  name=${3:?session name}
  "${SSH[@]}" "tmux capture-pane -p -J -S -${4:-40} -t $(printf %q "$name")"
  ;;
ssh)
  "${SSH[@]}"
  ;;
run)
  "${SSH[@]}" 'bash -s' < "${3:?script file}"
  ;;
tunnel)
  echo "prover service on 127.0.0.1:8787 (also from Windows); Ctrl-C to close"
  exec "${SSH[@]}" -N -L 8787:127.0.0.1:8787
  ;;
pull)
  mkdir -p "$REPO/step0/results"
  scp -i "$KEY" "$U@$ip:fp/results.tgz" "$REPO/step0/results/results.tgz"
  tar -C "$REPO/step0/results" -xzf "$REPO/step0/results/results.tgz"
  ls -la "$REPO/step0/results/results"
  ;;
*) sed -n '2,10p' "$0"; exit 2 ;;
esac
