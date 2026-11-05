#!/bin/bash
# cp_verify for a Windows agent, through WSL: copies config, ivk, request, y and proof to the Linux disk
# (cp_verify wants a local file system and files no one else can write), then runs it there.
#   cp_verify_wsl.sh CP_VERIFY CONFIG_DIR IVK_DIR REQUEST Y PROOF [cp_verify options...]
set -uo pipefail
bin=$1; shift
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cp -r "$1" "$T/config" && cp -r "$2" "$T/ivk" && cp "$3" "$T/req" && cp "$4" "$T/y" && cp "$5" "$T/proof" || exit 2
shift 5
chmod -R go-w "$T"
"$bin" "$T/config" "$T/ivk" "$T/req" "$T/y" "$T/proof" "$@"
