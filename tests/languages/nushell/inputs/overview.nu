# Flag stations near freezing, coldest first.
def frost-risk [--limit (-l): int = 0, ...stations: string] {
    $in
    | where station in $stations
    | where low <= $limit
    | sort-by low
    | each {|site| $"($site.station) → ($site.low) °C" }
}

let forecast = [[station low];
    [Tromsø -4]
    [Voss 1]
    [Bergen 5]
]

$forecast
| append {station: "Røros", low: -8}
| frost-risk --limit 2 Tromsø Voss
