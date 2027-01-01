package studio

private val timecode = Regex("""(\d{1,4}):([0-5]\d)""")

data class Cue(val seconds: Int, val title: String) {
    fun caption() = "$title · ${seconds}s"
}

/** Read a chapter mark such as 03:12 Overture. */
fun String.toCueOrNull(): Cue? {
    val stamp = substringBefore(' ')
    val title = substringAfter(' ', "").trim()
    if (title.isEmpty()) return null

    val match = timecode.matchEntire(stamp) ?: return null
    val (minutes, seconds) = match.destructured
    return Cue(minutes.toInt() * 60 + seconds.toInt(), title)
}
