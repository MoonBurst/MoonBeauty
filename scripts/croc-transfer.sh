#!/usr/bin/env bash
# Terminal interface for the Croc buttons in the unified panel.
set -u
mode="${1:-}"
shift || true
cd "$HOME" || exit 1

trim() {
    printf '%s' "$1" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//'
}

expand_path() {
    local p="$1"
    case "$p" in
        \"*\") p="${p:1:${#p}-2}" ;;
        \'*\') p="${p:1:${#p}-2}" ;;
    esac
    case "$p" in
        "~") p="$HOME" ;;
        "~/"*) p="$HOME/${p#\~/}" ;;
    esac
    printf '%s' "$p"
}

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

case "$mode" in
    send)
        paths=()
        if [ "$#" -gt 0 ]; then
            # Paths given directly (CLI or drag/drop onto a launcher).
            for arg in "$@"; do
                paths+=("$(expand_path "$(trim "$arg")")")
            done
        elif [ "${MBS_CROC_TERMINAL:-0}" != "1" ] && command -v python3 >/dev/null 2>&1; then
            # Native file picker through the desktop portal.
            printf 'Send [f]iles or [d]irectory? [f]: '
            IFS= read -r -n 1 choice || choice=""
            printf '\n'
            pick_mode=files
            case "${choice,,}" in
                d|dir|directory) pick_mode=folder ;;
            esac
            picked="$(python3 "$script_dir/portal-pick.py" "$pick_mode")"
            pick_status=$?
            if [ "$pick_status" -eq 1 ]; then
                printf 'Cancelled.\n'
                exit 0
            elif [ "$pick_status" -eq 0 ] && [ -n "$picked" ]; then
                while IFS= read -r line; do
                    [ -n "$line" ] && paths+=("$line")
                done <<<"$picked"
            fi
        fi

        if [ "${#paths[@]}" -eq 0 ]; then
            # Fallback: type the path in the terminal.
            while true; do
                printf 'Send file or folder: '
                IFS= read -r -e input || exit 0
                path="$(expand_path "$(trim "$input")")"
                [ -z "$path" ] && exit 0
                [ -e "$path" ] && break
                printf 'Not found: %s\n' "$path"
            done
            paths=("$path")
        fi

        for path in "${paths[@]}"; do
            if [ ! -e "$path" ]; then
                printf 'Not found: %s\n' "$path"
                exit 1
            fi
        done
        printf 'Starting croc send: %s\n\n' "${paths[*]}"
        if command -v python3 >/dev/null 2>&1; then
            python3 "$script_dir/croc-run.py" --no-update-check send "${paths[@]}"
        else
            croc --no-update-check send "${paths[@]}"
        fi
        status=$?
        printf '\nCroc finished (exit %d). Press Enter to close...' "$status"
        read -r _ || true
        exit "$status"
        ;;
    receive)
        while true; do
            printf 'Croc code: '
            IFS= read -r -e input || exit 0
            code="$(trim "$input")"
            [ -n "$code" ] && break
        done
        out="$HOME/Downloads"
        [ -d "$out" ] || out="$HOME"
        printf 'Starting croc receive into %s\n\n' "$out"
        if command -v python3 >/dev/null 2>&1; then
            python3 "$script_dir/croc-run.py" --no-update-check --out "$out" "$code"
        else
            croc --no-update-check --out "$out" "$code"
        fi
        status=$?
        printf '\nCroc finished (exit %d). Press Enter to close...' "$status"
        read -r _ || true
        exit "$status"
        ;;
    *)
        printf 'Usage: %s send|receive\n' "$0" >&2
        exit 2
        ;;
esac
