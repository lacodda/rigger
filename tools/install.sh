#!/bin/sh
# rigger installer for macOS and Linux:
#   curl -fsSL https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.sh | sh
set -eu

REPO="lacodda/rigger"
# RIGGER_RELEASES names another place that answers as these pages do.
RELEASES="${RIGGER_RELEASES:-https://github.com/$REPO/releases}"

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) TARGET="x86_64-unknown-linux-musl" ;;
    Darwin-arm64) TARGET="aarch64-apple-darwin" ;;
    # Git Bash, MSYS2 and Cygwin run this script happily on Windows, where it
    # has no business being: the Windows build is installed by install.ps1.
    # Saying so beats the generic "no prebuilt binary" dead end, since a
    # Windows release does exist - just not for this installer.
    MINGW*|MSYS*|CYGWIN*)
        echo "This is the macOS/Linux installer, but you are on Windows ($(uname -s))." >&2
        echo "Install with PowerShell instead:" >&2
        echo "  irm https://raw.githubusercontent.com/$REPO/main/tools/install.ps1 | iex" >&2
        exit 1
        ;;
    *)
        echo "No prebuilt binary for $(uname -s)/$(uname -m); install with: cargo install rigger" >&2
        exit 1
        ;;
esac

# The tag comes from the /releases/latest redirect rather than the REST API:
# unauthenticated API calls are capped at 60 per hour per IP, and an installer
# that fails because someone else on the same address ran it is no installer.
# RIGGER_VERSION pins a specific release.
#
# RIGGER_FROM is a rigger that is here already, such as the one the window
# carries: it is put in place, and nothing is asked of the network.
FROM="${RIGGER_FROM:-}"
TAG="${RIGGER_VERSION:-}"
if [ -z "$TAG" ] && [ -z "$FROM" ]; then
    LOCATION=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$RELEASES/latest" || true)
    TAG="${LOCATION##*/}"
fi
case "$TAG$FROM" in
    v[0-9]* | /*) ;;
    *)
        echo "Cannot resolve the latest release of $REPO - set RIGGER_VERSION to a tag like vX.Y.Z" >&2
        exit 1
        ;;
esac

NAME="rigger-$TAG-$TARGET"
URL="$RELEASES/download/$TAG/$NAME.tar.gz"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

if [ -z "$FROM" ]; then
    echo "Downloading $URL"
    curl -fsSL "$URL" | tar xz -C "$TMP"
    FROM="$TMP/$NAME/rigger"
fi

BIN_DIR="${RIGGER_INSTALL_DIR:-$HOME/.local/bin}"
mkdir -p "$BIN_DIR"
# Started once before it takes the place of the one that is there. An install
# that ends well with a program that does not start is the worst first minute
# there is: the builds for Linux used to ask for a newer C library than Ubuntu
# 22.04 and Debian 12 have, and nobody was told. Started where it will live,
# because nothing may be run from a temporary directory on some machines.
install -m 755 "$FROM" "$BIN_DIR/rigger.new"
if ! "$BIN_DIR/rigger.new" --version >/dev/null; then
    rm -f "$BIN_DIR/rigger.new"
    echo "rigger $TAG does not start on this system, so nothing was changed; build it here instead: cargo install rigger" >&2
    exit 1
fi
mv -f "$BIN_DIR/rigger.new" "$BIN_DIR/rigger"
echo "Installed rigger $TAG to $BIN_DIR/rigger"

# Short alias `rgr`, unless something else in PATH already answers to that name
# (ours from a previous run does not count). RIGGER_NO_ALIAS=1 skips it.
# A symlink, never a second binary: one set of bytes answers to both names, so
# `rgr` can never fall behind the version `rigger` was updated to. The archive
# carries one binary and no `rgr` of its own.
#
# The name is `rgr` rather than `rr`, which would have matched the mark: `rr`
# is Mozilla's record-and-replay debugger, packaged in every distribution.
if [ -z "${RIGGER_NO_ALIAS:-}" ]; then
    EXISTING=$(command -v rgr 2>/dev/null || true)
    if [ -z "$EXISTING" ] || [ "$EXISTING" = "$BIN_DIR/rgr" ]; then
        ln -sf rigger "$BIN_DIR/rgr"
        echo "Alias rgr -> rigger"
    else
        echo "Note: 'rgr' already resolves to $EXISTING - alias skipped."
    fi
fi

# RIGGER_NO_PATH: an install into a scratch directory, such as `furca release
# verify --install`, has no PATH to talk about and registers with nothing.
if [ -n "${RIGGER_NO_PATH:-}" ]; then
    exit 0
fi

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *)
        echo "$BIN_DIR is not in your PATH. This adds it, now and in new terminals:"
        echo "  export PATH=\"$BIN_DIR:\$PATH\"; echo 'export PATH=\"$BIN_DIR:\$PATH\"' >> ~/.profile"
        ;;
esac

# Connect the assistant: the record, the MCP server it reads and writes it
# through, the skill that says how, and the hook that closes a sitting. The
# program does it, so that every way of installing has the same one step.
#
# Never fatal: an install that works is worth more than a connection that is
# tidy. RIGGER_NO_REGISTER=1 opts out.
if [ -n "${RIGGER_NO_REGISTER:-}" ]; then
    echo "Next: run 'rigger init', and 'rigger connect' for your coding assistant"
    exit 0
fi
echo
"$BIN_DIR/rigger" connect ||
    echo "Note: the assistant was not connected; run 'rigger init', then 'rigger connect'."
