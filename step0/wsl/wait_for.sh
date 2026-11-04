#!/bin/bash
# wait_for.sh IP FILE_ON_BOX PATTERN [MAX_MIN]: poll a log on the box until PATTERN appears (or 'STOP:'), print its tail.
ip=$1 f=$2 pat=$3 max=${4:-240}
for ((i = 0; i < max * 2; i++)); do
  out=$(ssh -i ~/.ssh/flashprove_gpu -o ConnectTimeout=20 ubuntu@"$ip" "tail -c 200000 $f 2>/dev/null" 2>/dev/null)
  if grep -qE "$pat|STOP:|\[session finished" <<<"$out"; then tail -40 <<<"$out"; exit 0; fi
  sleep 30
done
echo "timed out after $max min"; tail -20 <<<"$out"
