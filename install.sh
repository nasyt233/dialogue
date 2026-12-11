#!/bin/sh
# dialogue one-click installer
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/nasyt233/dialogue/main/install.sh | sh
#   sh install.sh
#   DIALOGUE_VERSION=0.1.0 sh install.sh      # pin a version
#
# GitHub is tried first and is the default source. GitCode is used only as a
# fallback mirror. The installer downloads the raw release binary for the
# detected OS/architecture and installs it as `dialogue` (`dialogue.exe` on
# Windows).

set -e

# ============ project config ============
APP_NAME="dialogue"
GITHUB_REPO="nasyt233/dialogue"
GITCODE_REPO="nasyt/dialogue"
GITHUB_API="https://api.github.com/repos/${GITHUB_REPO}/releases/latest"
GITHUB_DL="https://github.com/${GITHUB_REPO}/releases/download"
GITCODE_API="https://api.gitcode.com/api/v5/repos/${GITCODE_REPO}/releases/latest"
GITCODE_DL="https://gitcode.com/${GITCODE_REPO}/releases/download"
# ========================================

RED=$(printf '\033[0;31m')
GREEN=$(printf '\033[0;32m')
YELLOW=$(printf '\033[1;33m')
CYAN=$(printf '\033[0;36m')
NC=$(printf '\033[0m')

info() { printf '%s[%s]%s %s\n' "$CYAN" "$APP_NAME" "$NC" "$*"; }
ok()   { printf '%s[%s]%s %s\n' "$GREEN" "$APP_NAME" "$NC" "$*"; }
warn() { printf '%s[%s]%s %s\n' "$YELLOW" "$APP_NAME" "$NC" "$*"; }
err()  { printf '%s[%s]%s %s\n' "$RED" "$APP_NAME" "$NC" "$*" >&2; }

command -v curl >/dev/null 2>&1 || { err "缺少 curl，请先安装 curl。"; exit 1; }

detect_platform() {
    os_raw=$(uname -s 2>/dev/null || echo unknown)
    arch_raw=$(uname -m 2>/dev/null || echo unknown)
    case "$os_raw" in
        Linux*)                 os=linux ;;
        Darwin*)                os=macos ;;
        MINGW*|MSYS*|CYGWIN*)   os=win ;;
        *) err "不支持的系统: $os_raw"; exit 1 ;;
    esac
    case "$arch_raw" in
        x86_64|amd64)   arch=amd64 ;;
        aarch64|arm64)  arch=arm64 ;;
        *) err "不支持的架构: $arch_raw"; exit 1 ;;
    esac
    if [ -n "${PREFIX:-}" ] && [ -d "$PREFIX" ]; then
        os=linux
        arch=arm64
    fi
    if [ "$os" = "win" ]; then
        ext=".exe"
        bin_file="${APP_NAME}.exe"
    else
        ext=""
        bin_file="$APP_NAME"
    fi
}

get_latest_tag() {
    # GitHub first; GitCode only as a fallback mirror.
    if [ -n "${DIALOGUE_VERSION:-}" ]; then
        case "$DIALOGUE_VERSION" in
            v*) printf '%s' "$DIALOGUE_VERSION" ;;
            *)  printf 'v%s' "$DIALOGUE_VERSION" ;;
        esac
        return 0
    fi
    for api in "$GITHUB_API" "$GITCODE_API"; do
        tag=$(curl -fsSL --max-time 20 -A "dialogue-installer" "$api" 2>/dev/null \
            | grep -o '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' \
            | head -n 1 \
            | sed 's/.*"\([^"]*\)"$/\1/')
        if [ -n "$tag" ]; then
            printf '%s' "$tag"
            return 0
        fi
    done
    return 1
}

choose_bin_dir() {
    if [ "$os" = "win" ]; then
        bin_dir="$HOME/.local/bin"
    elif [ -n "${PREFIX:-}" ] && [ -d "$PREFIX/bin" ]; then
        bin_dir="$PREFIX/bin"
    elif [ -w /usr/local/bin ] 2>/dev/null; then
        bin_dir="/usr/local/bin"
    elif command -v sudo >/dev/null 2>&1; then
        bin_dir="/usr/local/bin"
        need_sudo=1
    else
        bin_dir="$HOME/.local/bin"
    fi
    mkdir -p "$bin_dir" 2>/dev/null || true
    target="$bin_dir/$bin_file"
}

main() {
    detect_platform
    info "检测到平台: ${os}-${arch}${ext}"

    info "正在获取最新版本（默认 GitHub）..."
    tag_name=$(get_latest_tag) || { err "获取版本信息失败，请检查网络。"; exit 1; }
    info "最新版本: $tag_name"

    version="${tag_name#v}"
    asset="${APP_NAME}-${version}-${os}-${arch}${ext}"
    choose_bin_dir

    info "安装到: $target"
    tmp=$(mktemp 2>/dev/null || echo "/tmp/${APP_NAME}.$$")
    trap 'rm -f "$tmp" 2>/dev/null || true' EXIT INT TERM

    downloaded=0
    for url in \
        "${GITHUB_DL}/${tag_name}/${asset}" \
        "${GITCODE_DL}/${tag_name}/${asset}"
    do
        info "下载: $url"
        if curl --progress-bar -f -L --max-time 300 -o "$tmp" "$url"; then
            downloaded=1
            break
        fi
        warn "源失败，尝试下一个"
    done

    if [ "$downloaded" -ne 1 ]; then
        fallback_arch=""
        case "${os}-${arch}" in
            macos-arm64) fallback_arch=amd64 ;;
            win-arm64)   fallback_arch=amd64 ;;
        esac
        if [ -n "$fallback_arch" ]; then
            fallback_asset="${APP_NAME}-${version}-${os}-${fallback_arch}${ext}"
            warn "当前架构产物暂不可用，尝试兼容的 ${fallback_arch} 版本（macOS 需要 Rosetta）"
            for url in \
                "${GITHUB_DL}/${tag_name}/${fallback_asset}" \
                "${GITCODE_DL}/${tag_name}/${fallback_asset}"
            do
                info "下载: $url"
                if curl --progress-bar -f -L --max-time 300 -o "$tmp" "$url"; then
                    downloaded=1
                    break
                fi
                warn "源失败，尝试下一个"
            done
        fi
    fi

    if [ "$downloaded" -ne 1 ]; then
        err "所有下载源均失败。"
        err "请手动下载: https://github.com/${GITHUB_REPO}/releases"
        exit 1
    fi

    [ -s "$tmp" ] || { err "下载文件为空"; exit 1; }
    chmod +x "$tmp"

    if [ "${need_sudo:-0}" = "1" ] && [ ! -w "$bin_dir" ]; then
        sudo mv "$tmp" "$target"
    else
        mv "$tmp" "$target"
    fi
    chmod 755 "$target" 2>/dev/null || true

    ok "$APP_NAME 已安装: $target (v$version)"
    trap - EXIT INT TERM

    case ":${PATH}:" in
        *":$bin_dir:"*) ;;
        *) warn "$bin_dir 不在 PATH 中，请把它加入 PATH。" ;;
    esac
    info "运行 '$bin_file' 启动；运行 '$bin_file help' 打开交互式演示。"
}

main "$@"
