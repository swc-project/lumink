#n Turn timestamped dialogue into a Markdown transcript.
1i\
## Café rehearsal
/^BEGIN SCENE$/,/^END SCENE$/ {
    /^@[0-9]/!d
    s/^@[0-9:]*[[:blank:]]*//
    :fold
    s/  / /g
    t fold
    s|^\([^:]*\): |**\1** — |
    s/^.*$/- &/p
}
