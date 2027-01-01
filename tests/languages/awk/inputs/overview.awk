# Each file has a header, then station, time and wind speed in knots.
BEGIN { FS = "\t" }

function kmh(knots) {
    return knots * 1.852
}

FNR == 1 || /^#/ { next }
NF == 3 && $3 ~ /^[0-9]+([.][0-9]+)?$/ {
    site = toupper($1)
    total[site] += kmh($3)
    count[site]++
}

END {
    for (site in count) {
        mean = total[site] / count[site]
        printf "%s\t%.1f km/h%s\n", site, mean, (mean >= 62 ? " ⚠" : "")
    }
}
