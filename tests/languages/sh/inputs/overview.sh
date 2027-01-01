#!/bin/sh

# Count mbox envelopes, skipping locks and backup files.
report() {
    for box in "$@"; do
        case $box in
            *.lock|*~) continue ;;
        esac
        [ -f "$box" ] || continue
        count=$(grep -c '^From ' < "$box")
        printf '%s: %s\n' "${box##*/}" "$count"
    done
}

cat <<END
Mailbox counts for ${USER:-unknown}
END
report "${MAILDIR:-/var/mail}"/*
