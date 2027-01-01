# Look for sidecar subtitles in the requested language.
function missing_subs --argument-names lang
    test -n "$lang"; or set lang en
    for movie in *.{mkv,mp4}
        set -l track (path change-extension ".$lang.srt" "$movie")
        if not test -s "$track"
            printf '%s → %s\n' "$movie" "$track"
        end
    end
end

missing_subs $argv[1] | sort
