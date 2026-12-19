#!/usr/bin/env bash
# Universal interactive TUI installer for Linux Wallpaper Engine (Linux & macOS).
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/wqLouis/linux-wallpaperengine/master/packaging/install.sh | bash
#
# Compatible with Bash 3.2+ (macOS default) and BSD/GNU coreutils.

set -euo pipefail

REPO="wqLouis/linux-wallpaperengine"
RAW_BASE="https://raw.githubusercontent.com/${REPO}/master"
GNOME_UUID="linux-wallpaper-engine@wqLouis.github.io"

# ── Detected platform ────────────────────────────────────────────────
OS_KIND=""          # "linux" or "macos"
OS_LABEL=""         # human-readable OS + version
DISTRO_ID=""        # e.g. arch, ubuntu, debian, fedora, opensuse-tumbleweed
PKG_MGR=""          # pacman | apt-get | dnf | zypper | brew | ""
ARCH=""             # "x86_64" or "arm64"
HAS_DPKG=0
HAS_RPM=0

# ── Selection defaults ───────────────────────────────────────────────
INSTALL_CLI=1
INSTALL_GUI=1
INSTALL_GNOME=0
INSTALL_DEPS=1
SCOPE="user"        # "user" or "system"
FORMAT=""           # linux: native|deb|rpm|appimage ; macos: app|native
VERSION=""
NON_INTERACTIVE=0
EXPLICIT_COMPONENTS=0
EXPLICIT_FORMAT=0

# ── Colors ───────────────────────────────────────────────────────────
if [[ -t 1 || -w /dev/tty ]]; then
  C_RESET=$'\033[0m'
  C_BOLD=$'\033[1m'
  C_DIM=$'\033[2m'
  C_CYAN=$'\033[36m'
  C_GREEN=$'\033[32m'
  C_YELLOW=$'\033[33m'
  C_RED=$'\033[31m'
else
  C_RESET=""; C_BOLD=""; C_DIM=""; C_CYAN=""; C_GREEN=""; C_YELLOW=""; C_RED=""
fi

info() { printf "%s==>%s %s%s%s\n" "${C_CYAN}${C_BOLD}" "${C_RESET}" "${C_BOLD}" "$*" "${C_RESET}"; }
ok()   { printf "%s  +%s %s\n" "${C_GREEN}${C_BOLD}" "${C_RESET}" "$*"; }
warn() { printf "%s  !%s %s\n" "${C_YELLOW}${C_BOLD}" "${C_RESET}" "$*" >&2; }
die()  { printf "%serror:%s %s\n" "${C_RED}${C_BOLD}" "${C_RESET}" "$*" >&2; exit 1; }

lower() {
  printf '%s' "$1" | tr '[:upper:]' '[:lower:]'
}

require_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "Required command '$1' is not installed."
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{ print $1 }'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{ print $1 }'
  else
    printf ''
  fi
}

install_file() {
  local mode="$1" src="$2" dst="$3"
  local dst_dir
  dst_dir="$(dirname "${dst}")"
  if [[ "${#MAYBE_SUDO[@]}" -gt 0 ]]; then
    "${MAYBE_SUDO[@]}" mkdir -p "${dst_dir}"
    "${MAYBE_SUDO[@]}" cp "${src}" "${dst}"
    "${MAYBE_SUDO[@]}" chmod "${mode}" "${dst}"
  else
    mkdir -p "${dst_dir}"
    cp "${src}" "${dst}"
    chmod "${mode}" "${dst}"
  fi
}

usage() {
  cat <<EOF
Linux Wallpaper Engine — Universal Installer (Linux & macOS)

Usage:
  install.sh [options]

Options:
  --cli              Install lwe-cli only (unless --gui is also set)
  --gui              Install lwe-gui only (unless --cli is also set)
  --all              Install both lwe-cli and lwe-gui
  --format <fmt>     Linux: native | deb | rpm | appimage
                     macOS: app | native
  --gnome            Also install the GNOME Shell extension (Linux)
  --no-gnome         Skip the GNOME Shell extension
  --user             Install for current user (~/.local/bin, ~/Applications)
  --system           Install system-wide (/usr/local/bin, /Applications)
  --no-deps          Skip automatic runtime dependency installation
  --version <tag>    Install a specific release tag (default: latest)
  -y, --yes          Skip the interactive TUI and install with current flags
  -h, --help         Show this help message

Interactive curl one-liner:
  curl -fsSL ${RAW_BASE}/packaging/install.sh | bash
EOF
}

detect_platform() {
  local uname_s uname_m
  uname_s="$(uname -s)"
  uname_m="$(uname -m)"

  case "${uname_m}" in
    x86_64|amd64) ARCH="x86_64" ;;
    arm64|aarch64) ARCH="arm64" ;;
    *) die "Unsupported CPU architecture: ${uname_m}" ;;
  esac

  case "${uname_s}" in
    Linux)
      OS_KIND="linux"
      if [[ "${ARCH}" != "x86_64" ]]; then
        die "Pre-built Linux release binaries are currently available for x86_64 only (detected: ${ARCH})."
      fi

      if [[ -r /etc/os-release ]]; then
        local pretty="" id="" id_like="" ver=""
        pretty="$(awk -F= '/^PRETTY_NAME=/{print $2; exit}' /etc/os-release | tr -d '"')"
        id="$(awk -F= '/^ID=/{print $2; exit}' /etc/os-release | tr -d '"')"
        id_like="$(awk -F= '/^ID_LIKE=/{print $2; exit}' /etc/os-release | tr -d '"')"
        ver="$(awk -F= '/^VERSION_ID=/{print $2; exit}' /etc/os-release | tr -d '"')"
        DISTRO_ID="$(lower "${id}")"
        if [[ -n "${pretty}" ]]; then
          OS_LABEL="${pretty}"
        else
          OS_LABEL="Linux ${DISTRO_ID} ${ver}"
        fi
        case " ${DISTRO_ID} $(lower "${id_like}") " in
          *" arch "*|*" manjaro "*|*" endeavouros "*|*" cachyos "*) PKG_MGR="pacman" ;;
          *" debian "*|*" ubuntu "*|*" pop "*|*" linuxmint "*) PKG_MGR="apt-get" ;;
          *" fedora "*|*" rhel "*|*" centos "*|*" rocky "*|*" alma "*) PKG_MGR="dnf" ;;
          *" suse "*|*" opensuse "*) PKG_MGR="zypper" ;;
        esac
      else
        OS_LABEL="Linux"
      fi

      if [[ -z "${PKG_MGR}" ]]; then
        if command -v pacman >/dev/null 2>&1; then PKG_MGR="pacman"
        elif command -v apt-get >/dev/null 2>&1; then PKG_MGR="apt-get"
        elif command -v dnf >/dev/null 2>&1; then PKG_MGR="dnf"
        elif command -v zypper >/dev/null 2>&1; then PKG_MGR="zypper"
        fi
      fi

      command -v dpkg >/dev/null 2>&1 && HAS_DPKG=1 || HAS_DPKG=0
      command -v rpm >/dev/null 2>&1 && HAS_RPM=1 || HAS_RPM=0

      if [[ "${EXPLICIT_FORMAT}" -eq 0 ]]; then
        if [[ "${PKG_MGR}" == "apt-get" && "${HAS_DPKG}" -eq 1 ]]; then
          FORMAT="deb"
        elif [[ ( "${PKG_MGR}" == "dnf" || "${PKG_MGR}" == "zypper" ) && "${HAS_RPM}" -eq 1 ]]; then
          FORMAT="rpm"
        else
          FORMAT="native"
        fi
      fi

      if [[ "${XDG_CURRENT_DESKTOP:-}" == *GNOME* ]]; then
        INSTALL_GNOME=1
      fi
      ;;

    Darwin)
      OS_KIND="macos"
      local mac_ver
      mac_ver="$(sw_vers -productVersion 2>/dev/null || printf 'unknown')"
      OS_LABEL="macOS ${mac_ver}"
      if command -v brew >/dev/null 2>&1; then
        PKG_MGR="brew"
      fi
      if [[ "${EXPLICIT_FORMAT}" -eq 0 ]]; then
        FORMAT="app"
      fi
      INSTALL_GNOME=0
      ;;

    *)
      die "Unsupported operating system: ${uname_s} (supported: Linux, macOS)."
      ;;
  esac
}

parse_args() {
  local cli_set=0 gui_set=0 gnome_set="" deps_set="" scope_set="" fmt_set=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --cli)
        if [[ "${EXPLICIT_COMPONENTS}" -eq 0 ]]; then cli_set=0; gui_set=0; EXPLICIT_COMPONENTS=1; fi
        cli_set=1
        ;;
      --gui)
        if [[ "${EXPLICIT_COMPONENTS}" -eq 0 ]]; then cli_set=0; gui_set=0; EXPLICIT_COMPONENTS=1; fi
        gui_set=1
        ;;
      --all)
        cli_set=1; gui_set=1; EXPLICIT_COMPONENTS=1
        ;;
      --format)
        shift
        fmt_set="$(lower "${1:?--format requires an argument}")"
        EXPLICIT_FORMAT=1
        ;;
      --gnome) gnome_set=1 ;;
      --no-gnome) gnome_set=0 ;;
      --user) scope_set="user" ;;
      --system) scope_set="system" ;;
      --no-deps) deps_set=0 ;;
      --version)
        shift
        VERSION="${1:?--version requires a tag argument}"
        ;;
      -y|--yes) NON_INTERACTIVE=1 ;;
      -h|--help) usage; exit 0 ;;
      *)
        printf "%serror:%s unknown option: %s\n" "${C_RED}" "${C_RESET}" "$1" >&2
        usage >&2
        exit 1
        ;;
    esac
    shift
  done

  if [[ "${EXPLICIT_COMPONENTS}" -eq 1 ]]; then
    INSTALL_CLI="${cli_set}"
    INSTALL_GUI="${gui_set}"
  fi
  [[ -n "${gnome_set}" ]] && INSTALL_GNOME="${gnome_set}"
  [[ -n "${deps_set}" ]] && INSTALL_DEPS="${deps_set}"
  [[ -n "${scope_set}" ]] && SCOPE="${scope_set}"
  [[ -n "${fmt_set}" ]] && FORMAT="${fmt_set}"
}

validate_format() {
  if [[ "${OS_KIND}" == "linux" ]]; then
    case "${FORMAT}" in
      native|deb|rpm|appimage) ;;
      *) die "Invalid Linux format '${FORMAT}'. Use: native, deb, rpm, or appimage." ;;
    esac
    if [[ "${FORMAT}" == "deb" && "${HAS_DPKG}" -ne 1 ]]; then
      die "Format 'deb' requires dpkg to be installed."
    fi
    if [[ "${FORMAT}" == "rpm" && "${HAS_RPM}" -ne 1 ]]; then
      die "Format 'rpm' requires rpm to be installed."
    fi
  else
    case "${FORMAT}" in
      app|native) ;;
      *) die "Invalid macOS format '${FORMAT}'. Use: app or native." ;;
    esac
  fi
}

cycle_format() {
  if [[ "${OS_KIND}" == "linux" ]]; then
    case "${FORMAT}" in
      native)
        if [[ "${HAS_DPKG}" -eq 1 ]]; then FORMAT="deb"
        elif [[ "${HAS_RPM}" -eq 1 ]]; then FORMAT="rpm"
        else FORMAT="appimage"
        fi
        ;;
      deb)
        if [[ "${HAS_RPM}" -eq 1 ]]; then FORMAT="rpm"
        else FORMAT="appimage"
        fi
        ;;
      rpm) FORMAT="appimage" ;;
      appimage) FORMAT="native" ;;
    esac
  else
    if [[ "${FORMAT}" == "app" ]]; then
      FORMAT="native"
    else
      FORMAT="app"
    fi
  fi
}

resolve_latest_version() {
  if [[ -n "${VERSION}" ]]; then
    return 0
  fi
  local api_url="https://api.github.com/repos/${REPO}/releases/latest"
  local response
  response="$(curl -fsSL -H "Accept: application/vnd.github+json" "${api_url}" 2>/dev/null || true)"
  if [[ -z "${response}" ]]; then
    die "Could not fetch latest release from GitHub (${api_url}). Check https://github.com/${REPO}/releases"
  fi
  VERSION="$(printf '%s' "${response}" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n1)"
  if [[ -z "${VERSION}" ]]; then
    die "Could not parse tag_name from GitHub release API response."
  fi
}

cleanup_tui() {
  printf '\033[?25h' > /dev/tty 2>/dev/null || true
}

run_tui() {
  if [[ ! -r /dev/tty || ! -w /dev/tty ]]; then
    warn "No interactive TTY available; proceeding with detected defaults (use --yes or flags to customize)."
    return 0
  fi

  local cursor=0 count key rest
  if [[ "${OS_KIND}" == "linux" ]]; then
    count=6
  else
    count=5
  fi

  trap cleanup_tui EXIT INT TERM
  printf '\033[?25l' > /dev/tty

  while true; do
    {
      printf '\033[2J\033[H'
      printf '%s+--------------------------------------------------------------+%s\n' "${C_CYAN}" "${C_RESET}"
      printf '%s|%s  %sLinux Wallpaper Engine — Universal Installer%s                %s|%s\n' "${C_CYAN}" "${C_RESET}" "${C_BOLD}" "${C_RESET}" "${C_CYAN}" "${C_RESET}"
      printf '%s|%s  %sDetected:%s %-48s %s|%s\n' "${C_CYAN}" "${C_RESET}" "${C_DIM}" "${C_RESET}" "${OS_LABEL} (${ARCH})" "${C_CYAN}" "${C_RESET}"
      printf '%s|%s  %sRelease:%s  %-48s %s|%s\n' "${C_CYAN}" "${C_RESET}" "${C_DIM}" "${C_RESET}" "${VERSION}" "${C_CYAN}" "${C_RESET}"
      printf '%s+--------------------------------------------------------------+%s\n\n' "${C_CYAN}" "${C_RESET}"

      local cli_mark gui_mark gnome_mark deps_mark scope_label fmt_label deps_label
      [[ "${INSTALL_CLI}" -eq 1 ]] && cli_mark="${C_GREEN}[x]${C_RESET}" || cli_mark="[ ]"
      [[ "${INSTALL_GUI}" -eq 1 ]] && gui_mark="${C_GREEN}[x]${C_RESET}" || gui_mark="[ ]"
      [[ "${INSTALL_GNOME}" -eq 1 ]] && gnome_mark="${C_GREEN}[x]${C_RESET}" || gnome_mark="[ ]"
      [[ "${INSTALL_DEPS}" -eq 1 ]] && deps_mark="${C_GREEN}[x]${C_RESET}" || deps_mark="[ ]"

      case "${FORMAT}" in
        native)   fmt_label="Raw native binary" ;;
        deb)      fmt_label=".deb package (dpkg/apt)" ;;
        rpm)      fmt_label=".rpm package (rpm/dnf/zypper)" ;;
        appimage) fmt_label=".AppImage (portable)" ;;
        app)      fmt_label="macOS .app bundle (+ lwe-cli)" ;;
      esac

      if [[ "${OS_KIND}" == "linux" ]]; then
        if [[ "${FORMAT}" == "deb" || "${FORMAT}" == "rpm" ]]; then
          scope_label="${C_YELLOW}System${C_RESET} (/usr/bin via ${FORMAT})"
        elif [[ "${SCOPE}" == "user" ]]; then
          scope_label="${C_CYAN}User${C_RESET}   (~/.local/bin, no sudo)"
        else
          scope_label="${C_YELLOW}System${C_RESET} (/usr/local/bin, uses sudo)"
        fi
        deps_label="Install missing runtime deps (${PKG_MGR:-manual})"
      else
        if [[ "${SCOPE}" == "user" ]]; then
          scope_label="${C_CYAN}User${C_RESET}   (~/Applications, ~/.local/bin)"
        else
          scope_label="${C_YELLOW}System${C_RESET} (/Applications, /usr/local/bin)"
        fi
        deps_label="Install ffmpeg via Homebrew (${PKG_MGR:-not found})"
      fi

      local -a labels
      if [[ "${OS_KIND}" == "linux" ]]; then
        labels=(
          "1) ${cli_mark}  lwe-cli — command line renderer"
          "2) ${gui_mark}  lwe-gui — native system-tray GUI"
          "3) ${gnome_mark}  GNOME Shell extension"
          "4)      Format: ${C_CYAN}${fmt_label}${C_RESET}"
          "5)      Scope:  ${scope_label}"
          "6) ${deps_mark}  ${deps_label}"
        )
      else
        labels=(
          "1) ${cli_mark}  lwe-cli — command line renderer"
          "2) ${gui_mark}  Linux Wallpaper Engine.app (GUI)"
          "3)      Format: ${C_CYAN}${fmt_label}${C_RESET}"
          "4)      Scope:  ${scope_label}"
          "5) ${deps_mark}  ${deps_label}"
        )
      fi

      local i=0
      while [[ "${i}" -lt "${count}" ]]; do
        if [[ "${i}" -eq "${cursor}" ]]; then
          printf '  %s> %s%s\n' "${C_BOLD}${C_CYAN}" "${labels[${i}]}" "${C_RESET}"
        else
          printf '    %s\n' "${labels[${i}]}"
        fi
        i=$((i + 1))
      done

      printf '\n%s  Controls: Up/Down move | Space toggle | 1-%d quick | Enter install | q quit%s\n' "${C_DIM}" "${count}" "${C_RESET}"
      if [[ "${INSTALL_CLI}" -eq 0 && "${INSTALL_GUI}" -eq 0 && "${INSTALL_GNOME}" -eq 0 ]]; then
        printf '\n  %sSelect at least one component to install.%s\n' "${C_YELLOW}" "${C_RESET}"
      fi
    } > /dev/tty

    key=""
    rest=""
    IFS= read -rsn1 key < /dev/tty || true
    case "${key}" in
      $'\033')
        IFS= read -rsn2 -t 1 rest < /dev/tty || true
        case "${rest}" in
          "[A") cursor=$(( (cursor - 1 + count) % count )) ;;
          "[B") cursor=$(( (cursor + 1) % count )) ;;
        esac
        ;;
      k|K) cursor=$(( (cursor - 1 + count) % count )) ;;
      j|J) cursor=$(( (cursor + 1) % count )) ;;
      " ")
        toggle_item "${cursor}"
        ;;
      1) toggle_item 0; cursor=0 ;;
      2) toggle_item 1; cursor=1 ;;
      3) toggle_item 2; cursor=2 ;;
      4) toggle_item 3; cursor=3 ;;
      5) toggle_item 4; cursor=4 ;;
      6)
        if [[ "${OS_KIND}" == "linux" ]]; then
          toggle_item 5; cursor=5
        fi
        ;;
      ""|$'\n'|$'\r')
        if [[ "${INSTALL_CLI}" -eq 0 && "${INSTALL_GUI}" -eq 0 && "${INSTALL_GNOME}" -eq 0 ]]; then
          continue
        fi
        break
        ;;
      q|Q)
        cleanup_tui
        printf '\nCancelled.\n' > /dev/tty
        exit 0
        ;;
    esac
  done

  cleanup_tui
  printf '\n' > /dev/tty
}

toggle_item() {
  local idx="$1"
  if [[ "${OS_KIND}" == "linux" ]]; then
    case "${idx}" in
      0) INSTALL_CLI=$((1 - INSTALL_CLI)) ;;
      1) INSTALL_GUI=$((1 - INSTALL_GUI)) ;;
      2) INSTALL_GNOME=$((1 - INSTALL_GNOME)) ;;
      3) cycle_format ;;
      4) [[ "${SCOPE}" == "user" ]] && SCOPE="system" || SCOPE="user" ;;
      5) INSTALL_DEPS=$((1 - INSTALL_DEPS)) ;;
    esac
  else
    case "${idx}" in
      0) INSTALL_CLI=$((1 - INSTALL_CLI)) ;;
      1) INSTALL_GUI=$((1 - INSTALL_GUI)) ;;
      2) cycle_format ;;
      3) [[ "${SCOPE}" == "user" ]] && SCOPE="system" || SCOPE="user" ;;
      4) INSTALL_DEPS=$((1 - INSTALL_DEPS)) ;;
    esac
  fi
}

download_and_verify() {
  local asset="$1" dest="$2" sums_file="$3"
  local url="https://github.com/${REPO}/releases/download/${VERSION}/${asset}"

  info "Downloading ${asset} (${VERSION})..."
  curl -fL --progress-bar "${url}" -o "${dest}"

  if [[ -f "${sums_file}" ]]; then
    local expected actual
    expected="$(awk -v name="${asset}" '$2 == name || $2 == "./" name { print $1; exit }' "${sums_file}")"
    if [[ -n "${expected}" ]]; then
      actual="$(sha256_file "${dest}")"
      if [[ -n "${actual}" && "${actual}" != "${expected}" ]]; then
        die "SHA256 mismatch for ${asset} (expected ${expected}, got ${actual})"
      fi
      ok "Verified SHA256 checksum for ${asset}."
    else
      warn "No checksum entry found for ${asset} in SHA256SUMS.txt."
    fi
  fi
}

install_deps() {
  if [[ "${INSTALL_DEPS}" -ne 1 ]]; then
    return 0
  fi
  if [[ -z "${PKG_MGR}" ]]; then
    warn "No supported package manager detected; skipping automatic dependency installation."
    return 0
  fi

  local -a pkgs=()
  case "${PKG_MGR}" in
    pacman)
      pkgs=(alsa-lib vulkan-icd-loader)
      [[ "${INSTALL_GUI}" -eq 1 ]] && pkgs+=(fontconfig libxkbcommon)
      local -a missing=()
      local p
      for p in "${pkgs[@]}"; do
        pacman -Qi "${p}" >/dev/null 2>&1 || missing+=("${p}")
      done
      if [[ "${#missing[@]}" -gt 0 ]]; then
        info "Installing Arch runtime deps: ${missing[*]}"
        sudo pacman -S --needed --noconfirm "${missing[@]}"
      else
        ok "Arch runtime deps already installed."
      fi
      ;;
    apt-get)
      pkgs=(libasound2t64 libvulkan1)
      [[ "${INSTALL_GUI}" -eq 1 ]] && pkgs+=(libfontconfig1 libxkbcommon0)
      info "Installing Debian/Ubuntu runtime deps: ${pkgs[*]}"
      sudo apt-get update
      sudo apt-get install -y --no-install-recommends "${pkgs[@]}" || true
      ;;
    dnf)
      pkgs=(alsa-lib vulkan-loader)
      [[ "${INSTALL_GUI}" -eq 1 ]] && pkgs+=(fontconfig libxkbcommon)
      info "Installing Fedora runtime deps: ${pkgs[*]}"
      sudo dnf install -y "${pkgs[@]}"
      ;;
    zypper)
      pkgs=(libasound2 libvulkan1)
      [[ "${INSTALL_GUI}" -eq 1 ]] && pkgs+=(fontconfig libxkbcommon0)
      info "Installing openSUSE runtime deps: ${pkgs[*]}"
      sudo zypper install -y "${pkgs[@]}"
      ;;
    brew)
      if ! brew list ffmpeg >/dev/null 2>&1; then
        info "Installing ffmpeg via Homebrew..."
        brew install ffmpeg
      else
        ok "Homebrew ffmpeg already installed."
      fi
      ;;
  esac
}

install_gnome_extension() {
  local target_dir="${HOME}/.local/share/gnome-shell/extensions/${GNOME_UUID}"
  info "Installing GNOME Shell extension into ${target_dir}..."
  mkdir -p "${target_dir}"
  local f
  for f in extension.js metadata.json stylesheet.css; do
    curl -fsSL "${RAW_BASE}/gnome-extension/src/${f}" -o "${target_dir}/${f}"
  done
  if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions enable "${GNOME_UUID}" || true
  fi
  ok "GNOME Shell extension installed (log out and back in on Wayland to load)."
}

install_linux() {
  local tmp_dir="$1" sums_file="$2" ver_no_v rpm_ver
  ver_no_v="${VERSION#v}"
  rpm_ver="$(printf '%s' "${ver_no_v}" | tr '-' '~')"

  case "${FORMAT}" in
    native)
      if [[ "${INSTALL_CLI}" -eq 1 ]]; then
        download_and_verify "lwe-cli-linux-x86_64" "${tmp_dir}/lwe-cli" "${sums_file}"
        install_file 755 "${tmp_dir}/lwe-cli" "${BIN_DIR}/lwe-cli"
        ok "Installed lwe-cli -> ${BIN_DIR}/lwe-cli"
      fi
      if [[ "${INSTALL_GUI}" -eq 1 ]]; then
        download_and_verify "lwe-gui-linux-x86_64" "${tmp_dir}/lwe-gui" "${sums_file}"
        install_file 755 "${tmp_dir}/lwe-gui" "${BIN_DIR}/lwe-gui"
        curl -fsSL "${RAW_BASE}/packaging/linux/lwe-gui.desktop" -o "${tmp_dir}/lwe-gui.desktop"
        curl -fsSL "${RAW_BASE}/packaging/linux/lwe-gui.svg" -o "${tmp_dir}/lwe-gui.svg"
        install_file 644 "${tmp_dir}/lwe-gui.desktop" "${SHARE_DIR}/applications/lwe-gui.desktop"
        install_file 644 "${tmp_dir}/lwe-gui.svg" "${SHARE_DIR}/icons/hicolor/scalable/apps/lwe-gui.svg"
        ok "Installed lwe-gui -> ${BIN_DIR}/lwe-gui (+ desktop entry & icon)"
      fi
      ;;
    deb)
      if [[ "${INSTALL_CLI}" -eq 1 ]]; then
        local cli_deb="linux-wallpaper-engine-cli_${ver_no_v}_amd64.deb"
        download_and_verify "${cli_deb}" "${tmp_dir}/${cli_deb}" "${sums_file}"
        sudo dpkg -i "${tmp_dir}/${cli_deb}" || sudo apt-get install -f -y
        ok "Installed ${cli_deb}"
      fi
      if [[ "${INSTALL_GUI}" -eq 1 ]]; then
        local gui_deb="linux-wallpaper-engine-gui_${ver_no_v}_amd64.deb"
        download_and_verify "${gui_deb}" "${tmp_dir}/${gui_deb}" "${sums_file}"
        sudo dpkg -i "${tmp_dir}/${gui_deb}" || sudo apt-get install -f -y
        ok "Installed ${gui_deb}"
      fi
      ;;
    rpm)
      if [[ "${INSTALL_CLI}" -eq 1 ]]; then
        local cli_rpm="linux-wallpaper-engine-cli-${rpm_ver}-1.x86_64.rpm"
        download_and_verify "${cli_rpm}" "${tmp_dir}/${cli_rpm}" "${sums_file}"
        sudo rpm -Uvh --replacepkgs "${tmp_dir}/${cli_rpm}"
        ok "Installed ${cli_rpm}"
      fi
      if [[ "${INSTALL_GUI}" -eq 1 ]]; then
        local gui_rpm="linux-wallpaper-engine-gui-${rpm_ver}-1.x86_64.rpm"
        download_and_verify "${gui_rpm}" "${tmp_dir}/${gui_rpm}" "${sums_file}"
        sudo rpm -Uvh --replacepkgs "${tmp_dir}/${gui_rpm}"
        ok "Installed ${gui_rpm}"
      fi
      ;;
    appimage)
      if [[ "${INSTALL_CLI}" -eq 1 ]]; then
        local cli_ai="lwe-cli-${ver_no_v}-x86_64.AppImage"
        download_and_verify "${cli_ai}" "${tmp_dir}/${cli_ai}" "${sums_file}"
        install_file 755 "${tmp_dir}/${cli_ai}" "${BIN_DIR}/lwe-cli"
        ok "Installed ${cli_ai} -> ${BIN_DIR}/lwe-cli"
      fi
      if [[ "${INSTALL_GUI}" -eq 1 ]]; then
        local gui_ai="lwe-gui-${ver_no_v}-x86_64.AppImage"
        download_and_verify "${gui_ai}" "${tmp_dir}/${gui_ai}" "${sums_file}"
        install_file 755 "${tmp_dir}/${gui_ai}" "${BIN_DIR}/lwe-gui"
        ok "Installed ${gui_ai} -> ${BIN_DIR}/lwe-gui"
      fi
      ;;
  esac

  if [[ "${INSTALL_GNOME}" -eq 1 ]]; then
    install_gnome_extension
  fi
}

install_macos() {
  local tmp_dir="$1" sums_file="$2" ver_no_v
  ver_no_v="${VERSION#v}"

  if [[ "${FORMAT}" == "app" && "${INSTALL_GUI}" -eq 1 ]]; then
    local app_zip="Linux-Wallpaper-Engine-${ver_no_v}-macos-${ARCH}.app.zip"
    download_and_verify "${app_zip}" "${tmp_dir}/${app_zip}" "${sums_file}"
    ditto -x -k "${tmp_dir}/${app_zip}" "${tmp_dir}/extracted"
    local app_dst="${APP_DIR}/Linux Wallpaper Engine.app"
    if [[ "${#MAYBE_SUDO[@]}" -gt 0 ]]; then
      "${MAYBE_SUDO[@]}" mkdir -p "${APP_DIR}"
      "${MAYBE_SUDO[@]}" rm -rf "${app_dst}"
      "${MAYBE_SUDO[@]}" cp -R "${tmp_dir}/extracted/Linux Wallpaper Engine.app" "${app_dst}"
      "${MAYBE_SUDO[@]}" xattr -dr com.apple.quarantine "${app_dst}" 2>/dev/null || true
    else
      mkdir -p "${APP_DIR}"
      rm -rf "${app_dst}"
      cp -R "${tmp_dir}/extracted/Linux Wallpaper Engine.app" "${app_dst}"
      xattr -dr com.apple.quarantine "${app_dst}" 2>/dev/null || true
    fi
    ok "Installed Linux Wallpaper Engine.app -> ${app_dst}"
  elif [[ "${INSTALL_GUI}" -eq 1 ]]; then
    download_and_verify "lwe-gui-macos-${ARCH}" "${tmp_dir}/lwe-gui" "${sums_file}"
    install_file 755 "${tmp_dir}/lwe-gui" "${BIN_DIR}/lwe-gui"
    if [[ "${#MAYBE_SUDO[@]}" -gt 0 ]]; then
      "${MAYBE_SUDO[@]}" xattr -d com.apple.quarantine "${BIN_DIR}/lwe-gui" 2>/dev/null || true
    else
      xattr -d com.apple.quarantine "${BIN_DIR}/lwe-gui" 2>/dev/null || true
    fi
    ok "Installed lwe-gui -> ${BIN_DIR}/lwe-gui"
  fi

  if [[ "${INSTALL_CLI}" -eq 1 ]]; then
    download_and_verify "lwe-cli-macos-${ARCH}" "${tmp_dir}/lwe-cli" "${sums_file}"
    install_file 755 "${tmp_dir}/lwe-cli" "${BIN_DIR}/lwe-cli"
    if [[ "${#MAYBE_SUDO[@]}" -gt 0 ]]; then
      "${MAYBE_SUDO[@]}" xattr -d com.apple.quarantine "${BIN_DIR}/lwe-cli" 2>/dev/null || true
    else
      xattr -d com.apple.quarantine "${BIN_DIR}/lwe-cli" 2>/dev/null || true
    fi
    ok "Installed lwe-cli -> ${BIN_DIR}/lwe-cli"
  fi
}

main() {
  require_cmd curl
  detect_platform
  parse_args "$@"
  validate_format

  info "Detected ${OS_LABEL} (${ARCH}). Fetching latest release from ${REPO}..."
  resolve_latest_version

  if [[ "${NON_INTERACTIVE}" -eq 0 ]]; then
    run_tui
    validate_format
  fi

  if [[ "${INSTALL_CLI}" -eq 0 && "${INSTALL_GUI}" -eq 0 && "${INSTALL_GNOME}" -eq 0 ]]; then
    die "Nothing selected to install."
  fi

  MAYBE_SUDO=()
  if [[ "${SCOPE}" == "system" ]]; then
    BIN_DIR="/usr/local/bin"
    SHARE_DIR="/usr/share"
    APP_DIR="/Applications"
    if [[ "${EUID}" -ne 0 ]]; then
      MAYBE_SUDO=(sudo)
    fi
  else
    BIN_DIR="${HOME}/.local/bin"
    SHARE_DIR="${HOME}/.local/share"
    APP_DIR="${HOME}/Applications"
  fi

  install_deps

  local tmp_dir sums_file
  tmp_dir="$(mktemp -d)"
  trap 'rm -rf "${tmp_dir}"; cleanup_tui' EXIT INT TERM

  sums_file="${tmp_dir}/SHA256SUMS.txt"
  if [[ "${INSTALL_CLI}" -eq 1 || "${INSTALL_GUI}" -eq 1 ]]; then
    if ! curl -fsSL "https://github.com/${REPO}/releases/download/${VERSION}/SHA256SUMS.txt" -o "${sums_file}"; then
      warn "Could not download SHA256SUMS.txt; skipping checksum verification."
      rm -f "${sums_file}"
    fi
  fi

  if [[ "${OS_KIND}" == "linux" ]]; then
    install_linux "${tmp_dir}" "${sums_file}"
  else
    install_macos "${tmp_dir}" "${sums_file}"
  fi

  printf '\n%sInstallation complete!%s\n' "${C_GREEN}${C_BOLD}" "${C_RESET}"
  if [[ "${SCOPE}" == "user" && ( "${INSTALL_CLI}" -eq 1 || ( "${OS_KIND}" == "linux" && "${FORMAT}" != "deb" && "${FORMAT}" != "rpm" ) ) && ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
    warn "${BIN_DIR} is not in your PATH. Add this to your shell profile:"
    printf '    export PATH="%s:$PATH"\n' "${BIN_DIR}"
  fi
  if [[ "${INSTALL_CLI}" -eq 1 ]]; then
    printf '  Run CLI: %slwe-cli -p /path/to/wallpaper.pkg%s\n' "${C_CYAN}" "${C_RESET}"
  fi
  if [[ "${INSTALL_GUI}" -eq 1 ]]; then
    if [[ "${OS_KIND}" == "macos" && "${FORMAT}" == "app" ]]; then
      printf '  Run GUI: %sopen "%s/Linux Wallpaper Engine.app"%s\n' "${C_CYAN}" "${APP_DIR}" "${C_RESET}"
    else
      printf '  Run GUI: %slwe-gui%s\n' "${C_CYAN}" "${C_RESET}"
    fi
  fi
}

main "$@"
