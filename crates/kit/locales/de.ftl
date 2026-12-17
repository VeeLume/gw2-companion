# Der eigene Text des Kits, Deutsch.
#
# Kurz und sachlich, formelles "Sie" oder gar keine Anrede, deutsche Wörter statt
# Anglizismen. Keine Trennzeichen zwischen Fakten, keine Geviertstriche, keine
# Auslassungspunkte.

kit-language-name = Deutsch

## Werte: Wörter von `format::Format`

kit-missing-not-started = Nicht begonnen
kit-missing-none-yet = Noch keine
kit-missing-unknown = Unbekannt
kit-missing-not-read-yet = Noch nicht gelesen
kit-missing-hidden-by-key = Vom Schlüssel verborgen
kit-missing-not-sold = Nicht im Handel
kit-missing-no-price = Kein Preis

kit-count-none = Keine { $things }
kit-list-none = Keine
kit-list-two = { $first } und { $second }
kit-list-three = { $first }, { $second } und { $third }
kit-list-more = { $first }, { $second } und { $count } weitere
kit-range = { $from } bis { $to }

kit-unit-points = Pp.
kit-compact-thousands = Tsd.
kit-compact-millions = Mio.
kit-compact-billions = Mrd.
kit-compact-trillions = Bio.
kit-unit-days = Tg.
kit-unit-hours = Std.
kit-unit-minutes = Min.
kit-unit-seconds = Sek.

kit-age-now = Gerade eben
kit-age-minutes = { $count ->
    [one] vor 1 Minute
   *[other] vor { $count } Minuten
}
kit-age-hours = { $count ->
    [one] vor 1 Stunde
   *[other] vor { $count } Stunden
}
kit-age-yesterday = Gestern
kit-date-time = { $date } um { $time }

kit-month-short = { $month ->
    [1] Jan.
    [2] Feb.
    [3] März
    [4] Apr.
    [5] Mai
    [6] Juni
    [7] Juli
    [8] Aug.
    [9] Sept.
    [10] Okt.
    [11] Nov.
   *[12] Dez.
}
kit-month-long = { $month ->
    [1] Januar
    [2] Februar
    [3] März
    [4] April
    [5] Mai
    [6] Juni
    [7] Juli
    [8] August
    [9] September
    [10] Oktober
    [11] November
   *[12] Dezember
}
kit-month-year = { $month } { $year }
kit-weekday-short = { $weekday ->
    [1] Mo.
    [2] Di.
    [3] Mi.
    [4] Do.
    [5] Fr.
    [6] Sa.
   *[7] So.
}
kit-weekday-narrow = { $weekday ->
    [1] Mo
    [2] Di
    [3] Mi
    [4] Do
    [5] Fr
    [6] Sa
   *[7] So
}
kit-weekday-long = { $weekday ->
    [1] Montag
    [2] Dienstag
    [3] Mittwoch
    [4] Donnerstag
    [5] Freitag
    [6] Samstag
   *[7] Sonntag
}

## Tasten, wie Tastenkürzel und Tastenkappen sie nennen

kit-key = { $key ->
    [enter] Eingabe
    [escape] Esc
    [space] Leertaste
    [tab] Tab
    [backspace] Rücktaste
    [delete] Entf
    [insert] Einfg
    [home] Pos1
    [end] Ende
    [pageup] Bild auf
    [pagedown] Bild ab
    [up] ↑
    [down] ↓
    [left] ←
    [right] →
    [menu] Menü
    [ctrl] Strg
    [alt] Alt
    [shift] Umschalt
    [win] Win
    [fn] Fn
   *[other] { $key }
}

## Übersicht

kit-dashboard-add-widget = Widget hinzufügen
kit-dashboard-all-shown = Alle Widgets werden angezeigt
kit-dashboard-reset = Standard wiederherstellen
kit-dashboard-options = Widget-Optionen
kit-dashboard-move-left = Nach links verschieben
kit-dashboard-move-right = Nach rechts verschieben
kit-dashboard-remove = Entfernen
kit-dashboard-remove-title = { $title } entfernen
kit-dashboard-removed = { $title } entfernt
kit-dashboard-show-all = Alle anzeigen
kit-dashboard-empty-title = Keine Widgets auf dieser Seite
kit-dashboard-empty-body = Fügen Sie mit Widget hinzufügen die gewünschten hinzu oder stellen Sie die Standardauswahl wieder her.
kit-dashboard-size-small = Klein
kit-dashboard-size-wide = Breit
kit-dashboard-size-tall = Hoch
kit-dashboard-size-large = Groß

## Zustände

kit-state-try-again = Erneut versuchen
kit-state-details = Details
kit-state-refreshing = Wird aktualisiert
kit-state-open-settings = Einstellungen öffnen
kit-state-offline-banner = Sie sind offline. Geladene Daten bleiben nutzbar, Änderungen werden gesendet, sobald Sie wieder online sind.
kit-state-offline-cause = Sie sind offline
kit-state-failed = Nicht geladen: { $cause }
kit-state-page-failed = Diese Seite wurde nicht geladen: { $cause }.
kit-state-offline-since = Offline, Stand { $since }
kit-state-refresh-failed-since = Nicht aktualisiert, Stand { $since }
kit-state-from = Stand { $age }

## Tastatur: die Tastenkürzel des Kits, die Befehlspalette und die Kürzelseite

kit-shortcut-palette = Alles durchsuchen
kit-shortcut-palette-description = Eine Seite, einen Eintrag oder eine Aktion finden und dorthin wechseln.
kit-shortcut-shortcuts = Tastenkürzel anzeigen
kit-shortcut-shortcuts-description = Alle Tastenkürzel nach Gruppen, mit Suche.
kit-shortcut-next-region = Nächster Bereich
kit-shortcut-next-region-description = Den Fokus in den nächsten Bereich des Fensters setzen.
kit-shortcut-previous-region = Vorheriger Bereich
kit-shortcut-previous-region-description = Den Fokus in den vorherigen Bereich des Fensters setzen.
kit-shortcuts-group-general = Allgemein
kit-shortcuts-group-navigation = Navigation
kit-shortcuts-title = Tastenkürzel
kit-shortcuts-description = Alle Tastenkürzel und wo sie gelten
kit-shortcuts-search = Tastenkürzel suchen
kit-shortcuts-none-title = Kein Tastenkürzel gefunden
kit-shortcuts-none-body = Versuchen Sie ein Wort aus dem Namen oder eine Taste wie Strg.
kit-palette-kind-page = Seite
kit-palette-kind-action = Aktion
kit-palette-placeholder = Seiten, Einträge und Aktionen suchen
kit-palette-nothing = Keine Treffer

## Überlagerungen

kit-shortcut-toast = Zur neuesten Meldung
kit-shortcut-toast-description = Den Fokus auf die neueste Meldung setzen; Eingabe führt ihre Aktion aus, Esc schließt sie.
kit-guard-keep = Behalten
kit-guard-undo = Rückgängig
# Einen Namen an Ort und Stelle bearbeiten: der Tooltip am Namen.
kit-rename = Umbenennen

## Leere Zustände und Fensterrahmen

kit-empty-clear-filters = Filter zurücksetzen
kit-crumb-search = Suchen
kit-sidebar-expand = Seitenleiste ausklappen
kit-sidebar-collapse = Seitenleiste einklappen
kit-pane-more-actions = Weitere Aktionen
kit-pane-back = Zurück
kit-pane-close = Schließen
kit-bottom-bar-more = Mehr

## Daten: Tabellen und Summen

kit-total = Gesamt
kit-total-sum = Summe
kit-total-average = Durchschnitt
kit-total-count = Anzahl
kit-table-columns = Spalten
kit-table-reset-columns = Standard wiederherstellen
kit-table-empty-title = Noch keine Einträge
kit-table-empty-body = Zeilen erscheinen hier, sobald es welche gibt.
kit-table-not-editable = Diese Spalte kann nicht bearbeitet werden.
kit-sort-smallest-first = kleinste zuerst
kit-sort-largest-first = größte zuerst
kit-sort-a-to-z = A bis Z
kit-sort-z-to-a = Z bis A
kit-table-header-sorted = { $column }, sortiert { $direction }
kit-table-sort-hint = Klicken, um nach { $column } zu sortieren. Umschalt+Klick fügt die Spalte der Sortierung hinzu.
kit-table-sorted = Sortiert nach { $column }, { $direction }.
kit-table-sorted-key = Sortiert nach { $column }, { $direction } (Sortierstufe { $position } von { $keys }).
kit-table-sort-ascending = Aufsteigend sortieren
kit-table-sort-descending = Absteigend sortieren

## Formulare

kit-form-fill-in = Pflichtfeld
kit-form-pick-one = Eine der Möglichkeiten auswählen
kit-form-tick = Zum Fortfahren ankreuzen
kit-form-enter-amount = Einen Betrag eingeben, etwa { $example }
kit-form-whole-number = Eine ganze Zahl eingeben, etwa { $example }
kit-form-decimal-number = { $places ->
    [one] Eine Zahl mit höchstens 1 Nachkommastelle eingeben, etwa { $example }
   *[other] Eine Zahl mit höchstens { $places } Nachkommastellen eingeben, etwa { $example }
}
kit-form-number-between = Eine Zahl von { $min } bis { $max } eingeben
kit-form-number-at-least = Eine Zahl ab { $min } eingeben
kit-form-number-at-most = Eine Zahl bis { $max } eingeben
kit-form-enter-date = Ein Datum wie { $example } eingeben oder auswählen
kit-form-enter-time = Eine Uhrzeit wie { $example } eingeben
kit-form-enter-date-time = Datum und Uhrzeit eingeben, etwa { $date } und { $time }
kit-form-select = Auswählen
kit-form-use-calculated = Berechneten Wert verwenden
kit-form-calculated = Berechnet
kit-form-set-by-you = Von Ihnen festgelegt
kit-form-set-value = Wert festlegen
kit-form-edit = Bearbeiten
kit-form-optional = Optional
kit-form-saved = Gespeichert
kit-form-saving = Wird gespeichert
kit-form-save = Speichern
kit-form-discard = Verwerfen
kit-form-hour = Stunde
kit-form-minute = Minute
kit-form-changes = { $count ->
    [one] 1 Änderung
   *[other] { $count } Änderungen
}
kit-form-leave-title = Ohne Speichern verlassen?
kit-form-leave-body = { $count ->
    [one] Beim Verlassen geht 1 Änderung verloren.
   *[other] Beim Verlassen gehen { $count } Änderungen verloren.
}
kit-form-keep-editing = Weiter bearbeiten
kit-form-discard-changes = Änderungen verwerfen

## Suche und Filter

kit-yes = Ja
kit-no = Nein
kit-search-from = Ab { $value }
kit-search-under = Unter { $value }
kit-search-any = Alle
kit-search-filters = Filter
kit-search-clear-all = Alle entfernen
kit-search-more-filters = { $count } weitere
kit-shortcut-search = Diese Seite durchsuchen
kit-shortcut-search-description = Den Cursor in das Suchfeld der Seite setzen.
kit-sort-option = { $field }, { $direction }
kit-sort-lowest-first = niedrigste zuerst
kit-sort-highest-first = höchste zuerst
kit-sort-soonest-first = früheste zuerst
kit-sort-latest-first = späteste zuerst
kit-sort-oldest-first = älteste zuerst
kit-sort-newest-first = neueste zuerst

## Der Monat der Datumsauswahl

kit-calendar-previous-month = Vorheriger Monat
kit-calendar-next-month = Nächster Monat

## Benachrichtigungen: die Glocke, die Übersicht und ihre Meldungen

kit-notify-title = Benachrichtigungen
kit-notify-now = Jetzt
kit-notify-earlier = Früher
kit-notify-today = Heute
kit-notify-clear-all = Alle entfernen
kit-notify-dismiss = Entfernen
kit-notify-close = Schließen
kit-notify-cancel = Abbrechen
kit-notify-cancelling = Wird abgebrochen
# Fortschritt einer laufenden Aufgabe: 12 von 40.
kit-notify-progress = { $done } von { $total }
kit-notify-empty-title = Keine Benachrichtigungen
kit-notify-empty-body = Hier erscheint, was die App von sich aus erledigt.
kit-notify-bell-unread = { $count ->
    [one] 1 ungelesene Benachrichtigung
   *[other] { $count } ungelesene Benachrichtigungen
}
kit-notify-bell-running = { $count ->
    [one] 1 Aufgabe läuft
   *[other] { $count } Aufgaben laufen
}
# Was läuft, für den Tooltip im Infobereich.
kit-notify-running-one = { $title } läuft
kit-notify-running-more = { $count ->
    [one] { $title } und 1 weitere laufen
   *[other] { $title } und { $count } weitere laufen
}
