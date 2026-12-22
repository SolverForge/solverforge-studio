# csemver emits either a plain version or a Markdown compare link.
$1 == "##" {
    heading = $2
    sub(/\]\(.*\)$/, "]", heading)
    active = (heading == version || heading == "[" version "]")
    if (active) matches++
    next
}
active {
    if (NF && $1 !~ /^#/) content = 1
    print
}
END {
    if (matches != 1 || !content) {
        print "Expected one nonempty changelog section for " version > "/dev/stderr"
        exit 1
    }
}
