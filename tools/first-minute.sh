#!/bin/sh
# The first minute of a new person on Linux, as the README tells it. Run by
# first-minute.yml in a container that has nothing but its distribution.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)

# What a person has already, and a bare image does not.
if command -v apt-get >/dev/null; then
    apt-get update -qq >/dev/null && apt-get install -y -qq curl ca-certificates git >/dev/null 2>&1
elif command -v dnf >/dev/null; then
    dnf install -y -q curl git tar >/dev/null
else
    apk add -q curl git
fi

# Types the line of the README that begins so.
typed() {
    line=$(grep -m1 "^$1" "$here/README.md")
    printf '\n$ %s\n' "$line"
    sh -c "$line"
}
# GitHub answers 503 now and then, and that is not what is looked at here.
for try in 1 2 3; do
    typed 'curl .*install.sh' && [ -x "$HOME/.local/bin/rigger" ] && break
    sleep 20
done

# What the installer says to do, when it is not in the PATH yet.
export PATH="$HOME/.local/bin:$PATH"
say() { printf '\n$ %s\n' "$*"; "$@"; }
say rigger --version
mkdir -p "$HOME/dev/sample"
cd "$HOME/dev/sample"
git init -q
typed 'rigger project add'
typed 'rigger version add'
say rigger plan
say rigger
rigger context | grep -q 'read a sheet'
say rigger doctor
