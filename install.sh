#!/usr/bin/env sh
# Single-curl installer for tt-top (https://github.com/danindiana/tt-top)
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/danindiana/tt-top/main/install.sh | sh
# Optional environment variables:
#   TT_TOP_VERSION      Release tag to install (default: latest)
#   TT_TOP_INSTALL_DIR  Destination directory (default: /usr/local/bin if writable, else ~/.local/bin)

set -eu

REPO="danindiana/tt-top"
BIN_NAME="tt-top"
VERSION="${TT_TOP_VERSION:-latest}"

log() {
    printf '[tt-top] %s\n' "$*"
}

err() {
    printf '[tt-top] ERROR: %s\n' "$*" >&2
    exit 1
}

need_cmd() {
    command -v "$1" >/dev/null 2>&1 || err "Required command '$1' not found in PATH."
}

detect_os() {
    os="$(uname -s 2>/dev/null || echo unknown)"
    case "$os" in
        Linux) echo "linux" ;;
        *) err "Unsupported OS '$os'. tt-top monitors Linux sysfs/hwmon/procfs (or build from source with Cargo for --demo mode)." ;;
    esac
}

detect_arch() {
    arch="$(uname -m 2>/dev/null || echo unknown)"
    case "$arch" in
        x86_64|amd64) echo "x86_64" ;;
        aarch64|arm64) echo "aarch64" ;;
        *) echo "$arch" ;;
    esac
}

choose_install_dir() {
    if [ -n "${TT_TOP_INSTALL_DIR:-}" ]; then
        echo "$TT_TOP_INSTALL_DIR"
        return
    fi
    if [ "$(id -u)" -eq 0 ] || [ -w /usr/local/bin ]; then
        echo "/usr/local/bin"
    else
        echo "${HOME}/.local/bin"
    fi
}

verify_checksum() {
    tarball_path="$1"
    tarball_name="$2"
    sums_path="$3"

    expected="$(grep " ${tarball_name}\$" "$sums_path" 2>/dev/null | awk '{print $1}' | head -n 1 || true)"
    if [ -z "$expected" ]; then
        log "Checksum entry for ${tarball_name} not found in SHA256SUMS; skipping verification."
        return 0
    fi

    if command -v sha256sum >/dev/null 2>&1; then
        actual="$(sha256sum "$tarball_path" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
        actual="$(shasum -a 256 "$tarball_path" | awk '{print $1}')"
    else
        log "Neither sha256sum nor shasum found; skipping SHA256 verification."
        return 0
    fi

    if [ "$expected" != "$actual" ]; then
        err "SHA256 mismatch for ${tarball_name}! Expected ${expected}, got ${actual}."
    fi
    log "SHA256 checksum verified (${actual})."
}

main() {
    need_cmd curl
    need_cmd tar

    os="$(detect_os)"
    arch="$(detect_arch)"
    install_dir="$(choose_install_dir)"
    tarball="${BIN_NAME}-${os}-${arch}.tar.gz"

    if [ "$VERSION" = "latest" ]; then
        base_url="https://github.com/${REPO}/releases/latest/download"
    else
        base_url="https://github.com/${REPO}/releases/download/${VERSION}"
    fi

    tmpdir="$(mktemp -d)"
    trap 'rm -rf "$tmpdir"' EXIT INT TERM

    log "Installing ${BIN_NAME} (${VERSION}) for ${os}/${arch}..."

    if curl -fsSL "${base_url}/${tarball}" -o "${tmpdir}/${tarball}" 2>/dev/null; then
        if curl -fsSL "${base_url}/SHA256SUMS" -o "${tmpdir}/SHA256SUMS" 2>/dev/null; then
            verify_checksum "${tmpdir}/${tarball}" "$tarball" "${tmpdir}/SHA256SUMS"
        fi
        tar -xzf "${tmpdir}/${tarball}" -C "$tmpdir"
        bin_src="${tmpdir}/${BIN_NAME}"
        [ -f "$bin_src" ] || err "Archive ${tarball} did not contain '${BIN_NAME}'."

        mkdir -p "$install_dir"
        cp "$bin_src" "${install_dir}/${BIN_NAME}.tmp.$$"
        chmod 0755 "${install_dir}/${BIN_NAME}.tmp.$$"
        mv "${install_dir}/${BIN_NAME}.tmp.$$" "${install_dir}/${BIN_NAME}"

        log "Installed to ${install_dir}/${BIN_NAME}"
        "${install_dir}/${BIN_NAME}" --version || true
    elif command -v cargo >/dev/null 2>&1; then
        log "Prebuilt archive '${tarball}' not found for ${os}/${arch}; falling back to 'cargo install'..."
        cargo install --git "https://github.com/${REPO}.git" --locked --force
        log "Installed via Cargo."
    else
        err "No prebuilt release found at ${base_url}/${tarball} and 'cargo' is not installed. Install Rust via https://rustup.rs and run: cargo install --git https://github.com/${REPO}.git"
    fi

    case ":${PATH}:" in
        *":${install_dir}:"*) ;;
        *)
            printf '\nNote: %s is not in your PATH. Add this to your shell profile:\n' "$install_dir"
            printf '  export PATH="%s:$PATH"\n' "$install_dir"
            ;;
    esac

    printf '\nRun `tt-top` for live Tenstorrent monitoring (or `tt-top --demo` to preview all 8 views & themes).\n'
}

main "$@"
