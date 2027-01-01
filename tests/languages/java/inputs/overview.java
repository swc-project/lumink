package forecast;

import java.util.List;

/** Peak gust recorded during the last hour. */
record Gust(String station, int kmh) {
    private static final int WARNING = 80;

    Gust {
        if (kmh < 0) throw new IllegalArgumentException("Negative wind speed");
    }

    static List<String> warnings(List<Gust> reports) {
        return reports.stream()
                .filter(g -> g.kmh >= WARNING)
                .map(Gust::toString)
                .toList();
    }

    @Override
    public String toString() {
        if (station == null)
            return "Unknown station — " + kmh + " km/h";
        return "%s — %d km/h".formatted(station, kmh);
    }
}
