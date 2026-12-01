package dev.psytify.app.ui

/** The phone's tabs; the bar draws Home, Libreria, Profilo and the search button (`ui/m3/BottomBar.kt`). */
enum class Tab(val label: String) {
    HOME("Home"),
    SEARCH("Cerca"),
    LIBRARY("Libreria"),
    PROFILE("Profilo"),
    NEWS("Novità"),
}
