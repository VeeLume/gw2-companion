# Die Texte von Workbench neben denen des Kits. Beispieldaten (Namen, Produkte, Orte)
# stehen nicht hier: Sie bleiben, wie die Vorgabedaten sie haben.

app-name = Workbench

## Der Fachbereich

unit-piece = Stück
unit-pieces = Stück
unit-pack = Packung
unit-packs = Packungen

category-timber = Massivholz
category-sheet-goods = Plattenware
category-hardware = Beschläge
category-fixings = Befestigung
category-finishes = Oberflächen
category-upholstery = Polster

status-draft = Entwurf
status-confirmed = Bestätigt
status-in-progress = In Arbeit
status-ready = Fertig
status-delivered = Ausgeliefert

country-at = Österreich
country-be = Belgien
country-de = Deutschland
country-gb = Vereinigtes Königreich
country-ie = Irland
country-nl = Niederlande

event-order-taken = Auftrag { $number } für { $customer } angenommen.
event-order-moved = Auftrag { $number } ist jetzt { $status ->
    [draft] ein Entwurf
    [confirmed] bestätigt
    [in-progress] in Arbeit
    [ready] fertig
   *[delivered] ausgeliefert
}.
event-order-deleted = Auftrag { $number } gelöscht.
event-order-restored = Auftrag { $number } wiederhergestellt.
event-orders-deleted = { $count ->
    [one] Ein ausgelieferter Auftrag gelöscht.
   *[other] { $count } ausgelieferte Aufträge gelöscht.
}
event-delivered = { $material } geliefert.
event-stock-counted = Bestand von { $material } gezählt.
event-stock-imported = Inventur für { $count } Materialien eingelesen.
event-supplier-renamed = Lieferant umbenannt in { $name }.
event-price-raised = { $supplier } hat { $material } um { $percent } % verteuert.
event-product-priced = Preis von { $product } geändert.
event-profile-saved = Werkstattprofil gespeichert.

## Bereiche und Fehler des Servers

area-overview = Übersicht
area-orders = Aufträge
area-materials = Material
area-customers = Kunden
area-suppliers = Lieferanten
area-workshop = Werkstattprofil

error-offline = Keine Verbindung. Prüfen Sie die Verbindung und versuchen Sie es erneut.
error-unavailable = Der Werkstattserver hat für { $area ->
    [overview] die Übersicht
    [orders] die Aufträge
    [materials] das Material
    [customers] die Kunden
    [suppliers] die Lieferanten
   *[workshop] das Werkstattprofil
} nicht geantwortet. Versuchen Sie es gleich noch einmal.
error-denied = Ihr Konto darf { $area ->
    [overview] die Übersicht
    [orders] die Aufträge
    [materials] das Material
    [customers] die Kunden
    [suppliers] die Lieferanten
   *[workshop] das Werkstattprofil
} nicht öffnen. Fragen Sie die Werkstattleitung nach Zugriff.
error-gone = { $kind ->
    [order] Auftrag
    [customer] Kunde
    [product] Produkt
    [material] Material
   *[supplier] Lieferant
} { $id } gibt es nicht mehr.
error-undo-expired = Auftrag { $number } lässt sich nicht wiederherstellen: Die Zeit zum Rückgängigmachen ist abgelaufen.
refused-no-name = Ein Name fehlt.
refused-no-rate = Der Stundensatz muss über null liegen.
refused-price = Ein Preis muss über null liegen.
refused-no-lines = Ein Auftrag braucht mindestens eine Position.
refused-due = Wählen Sie ein Fälligkeitsdatum nach heute.
problem-denied = Ihr Konto braucht Zugriff auf { $area ->
    [overview] die Übersicht
    [orders] die Aufträge
    [materials] das Material
    [customers] die Kunden
    [suppliers] die Lieferanten
   *[workshop] das Werkstattprofil
}, um das anzuzeigen. Fragen Sie die Werkstattleitung oder geben Sie ihn in den Einstellungen frei.
problem-unavailable = Der Werkstattserver hat für { $area ->
    [overview] die Übersicht
    [orders] die Aufträge
    [materials] das Material
    [customers] die Kunden
    [suppliers] die Lieferanten
   *[workshop] das Werkstattprofil
} nicht geantwortet
not-saved = Nicht gespeichert. { $reason }

## Arbeit hinter der Glocke

sync-source = Buchhaltung
sync-title = Mit der Buchhaltung abgleichen
sync-stage-reading = Ausgelieferte Aufträge lesen
sync-stage-sending = Rechnungen senden
sync-failed = Abgleich fehlgeschlagen
sync-failed-body = { $sent ->
    [0] Keine Rechnung wurde gesendet.
    [one] Eine Rechnung wurde gesendet, dann brach er ab.
   *[other] { $sent } Rechnungen wurden gesendet, dann brach er ab.
} { $reason }
sync-try-again = Erneut versuchen
sync-done = Buchhaltung abgeglichen
sync-done-body = { $count ->
    [one] Eine Rechnung gesendet.
   *[other] { $count } Rechnungen gesendet.
}
price-raised-title = { $material } ist { $percent } % teurer
price-raised-body = { $supplier } hat den Preis ab heute erhöht.
open-supplier = Lieferant öffnen
stock-imported-title = Inventur eingelesen
stock-imported-body = { $count } Materialien vom Scanner gezählt.

## Navigation

nav-overview = Übersicht
nav-orders = Aufträge
nav-materials = Material
nav-customers = Kunden
nav-suppliers = Lieferanten
nav-settings = Einstellungen
orders-all = Alle Aufträge
orders-open = Offen
orders-ready = Fertig
orders-delivered = Ausgeliefert
order-name = Auftrag { $number }
customer-name = Kunde { $id }
supplier-name = Lieferant { $id }

## Tastatur und Befehlspalette

keys-group-go-to = Wechseln zu
keys-group-orders = Aufträge
keys-new-order = Neuer Auftrag
keys-new-order-description = Einen Auftrag für einen Kunden annehmen, in einem Bereich neben der Liste.
keys-delete-order = Auftrag löschen
keys-delete-order-description = Den in der Tabelle gewählten Auftrag löschen; Rückgängig holt ihn eine Weile zurück.
keys-search = Diese Seite durchsuchen
keys-search-description = Den Cursor in die Suche von Aufträgen, Kunden oder Lieferanten setzen.
keys-refresh = Aktualisieren
keys-refresh-description = Die Daten jeder Seite neu laden.
keys-go-overview = Zur Übersicht
keys-go-orders = Zu den Aufträgen
keys-go-materials = Zum Material
keys-go-customers = Zu den Kunden
keys-go-suppliers = Zu den Lieferanten
keys-open-settings = Einstellungen öffnen
palette-orders = { $filter ->
    [open] Offene Aufträge
    [ready] Fertige Aufträge
    [delivered] Ausgelieferte Aufträge
   *[all] Aufträge
}
palette-orders-keyword = aufträge
palette-stock-keyword = bestand
palette-categories-keyword = kategorien
palette-late = Verspätete Aufträge zeigen
palette-late-detail = Aufträge nach ihrem Fälligkeitsdatum, noch nicht ausgeliefert.
palette-delete-stale = Ausgelieferte Aufträge löschen, die älter als ein Jahr sind
palette-delete-stale-detail = Fragt vorher und nennt die Anzahl.
kind-order = Auftrag
kind-customer = Kunde
kind-supplier = Lieferant
kind-material = Material

## Einstellungen

settings-profile = Werkstattprofil
settings-profile-description = Name und Anschrift
settings-pricing = Preise
settings-pricing-description = Sätze und vorgeschlagene Preise
settings-shortcuts = Tastenkürzel
settings-shortcuts-description = Die Tasten jedes Befehls
settings-appearance = Darstellung
settings-appearance-description = Farbschema, Dichte und Sprache
settings-simulate = Simulieren
settings-simulate-description = Wartezeit, Fehler, Ereignisse
appearance-theme = Farbschema
appearance-theme-hint = System folgt der Einstellung des Geräts.
appearance-density = Dichte
appearance-density-hint = Kompakt zeigt mehr auf einmal; Großzügig gibt Text und Bedienelementen mehr Raum.
appearance-language = Sprache
appearance-language-hint = System folgt der Sprache, auf die Windows eingestellt ist.
appearance-light = Hell
appearance-dark = Dunkel
appearance-system = System
appearance-compact = Kompakt
appearance-comfortable = Großzügig
simulate-latency = Wartezeit
simulate-latency-hint = Normal antwortet in 300 bis 800 ms, langsam in 3 s.
simulate-latency-none = Keine
simulate-latency-normal = Normal
simulate-latency-slow = Langsam
simulate-offline = Offline
simulate-offline-hint = Keine Anfrage erreicht den Server.
simulate-fail-next = Nächste Anfrage scheitern lassen
simulate-fail-next-hint = Egal, wonach sie fragt; danach schaltet sich das selbst ab.
simulate-events = Ereignisse
simulate-events-hint = Was die App hinter der Glocke meldet. Ein Abgleich scheitert, solange Aufträge scheitern, offline oder mit „Nächste Anfrage scheitern lassen“.
simulate-run = Auslösen
simulate-sync = Buchhaltung abgleichen
simulate-sync-hint = Sendet die Rechnungen ausgelieferter Aufträge, mit Fortschritt und Abbrechen.
simulate-price = Ein Lieferant ändert einen Preis
simulate-price-hint = Das teuerste Material wird 8 % teurer.
simulate-stock = Eine Inventur trifft ein
simulate-stock-hint = Still protokolliert, ohne Hinweis.
simulate-fails = Scheitert
simulate-denied = Kein Zugriff
simulate-by-area = Nach Bereich
simulate-by-area-hint = Jede Anfrage für den Bereich scheitert, oder das Konto darf ihn nicht öffnen.

## Preise

pricing-rates = Sätze
pricing-rate = Stundensatz
pricing-rate-unit = €/h
pricing-rate-hint = Was eine Stunde in der Werkstatt kostet; die vorgeschlagenen Preise folgen ihm.
pricing-rate-expect = Geben Sie ein, was eine Stunde kostet, etwa 52,00
pricing-overhead = Gemeinkosten
pricing-overhead-hint = Miete, Werkzeug und Strom, zusätzlich zu Material und Arbeit.
pricing-margin = Marge
pricing-margin-hint = Gewinn, zusätzlich zu Kosten und Gemeinkosten.
pricing-percent-expect = Geben Sie ganze Prozent von 0 bis 200 ein, etwa { $example }
pricing-prices = Produktpreise
pricing-prices-hint = Jeder folgt dem Preis, den die Sätze vorschlagen. Bearbeiten Sie einen, um Ihren eigenen festzulegen; Zurücksetzen kehrt zur Berechnung zurück.
pricing-price-expect = Geben Sie einen Preis in Euro ein, etwa 1450

## Werkstattprofil

profile-name = Name
profile-name-expect = Geben Sie den Namen der Werkstatt ein, wie die Kunden sie kennen
profile-name-hint = Auf Angeboten und Rechnungen.
profile-address = Anschrift
profile-address-hint = Wo Kunden ihre Möbel abholen.
profile-email = E-Mail
profile-email-expect = Geben Sie eine E-Mail-Adresse ein, etwa hallo@example.com
profile-email-hint = Wohin Kunden schreiben.
profile-opened = Eröffnet am
profile-country = Land
profile-notes = Notizen
profile-notes-placeholder = Betriebsferien, Parken, der Seiteneingang
profile-notes-hint = Nur die Werkstatt sieht sie.
profile-delete = Werkstatt löschen
profile-delete-hint = Löscht alle Aufträge, Kunden, Materialien und Lieferanten endgültig. Das lässt sich nicht rückgängig machen.
profile-deleted = Werkstatt gelöscht
profile-delete-consequence = Ihre { $what } werden endgültig gelöscht. Dieses Profil bleibt, um neu anzufangen.
profile-delete-keep = Werkstatt behalten
profile-not-deleted = Nicht gelöscht. { $reason }

## Gezählte Dinge

noun-order = Auftrag
noun-orders = Aufträge
noun-customer = Kunde
noun-customers = Kunden
noun-material = Material
noun-materials = Materialien
noun-supplier = Lieferant
noun-suppliers = Lieferanten
noun-delivered-order = ausgelieferter Auftrag
noun-delivered-orders = ausgelieferte Aufträge
noun-working-day = Arbeitstag
noun-working-days = Arbeitstage

## Neuer Auftrag

new-order = Neuer Auftrag
new-order-customer = Kunde
new-order-customer-expect = Wählen Sie den Kunden, für den der Auftrag ist
new-order-due = Fällig
new-order-due-hint = Wann der Kunde ihn abholt.
new-order-due-after-today = Wählen Sie einen Tag nach heute
new-order-product = Produkt
new-order-product-expect = Wählen Sie ein Produkt für diese Position
new-order-quantity = Menge
new-order-add-line = Position hinzufügen
new-order-save = Auftrag annehmen
new-order-saved = Angenommen
new-order-taken = { $order } angenommen
new-order-no-customer = Wählen Sie einen Kunden.
new-order-no-due = Wählen Sie ein Fälligkeitsdatum.
order-total = Summe

## Aufträge

orders-heading = { $filter ->
    [open] Offene Aufträge
    [ready] Bereit zur Auslieferung
    [delivered] Ausgelieferte Aufträge
   *[all] Alle Aufträge
}
orders-search = Aufträge nach Nummer oder Kunde suchen
orders-status = Status
orders-due = Fällig
orders-due-date = Fälligkeit
orders-due-note = Wann der Auftrag zugesagt ist. Rot, sobald er überfällig und noch nicht ausgeliefert ist.
orders-days-late = { $count ->
    [one] 1 Tag überfällig
   *[other] { $count } Tage überfällig
}
due-earlier = Früher
due-this-week = Diese Woche
due-next-week = Nächste Woche
due-later = Später
orders-total-under = Unter { $amount }
orders-total-over = Über { $amount }
orders-late = Überfällig
orders-on-time = Pünktlich
orders-number = Nummer
orders-order = Auftrag
orders-last-change = Letzte Änderung
orders-view = Ansicht
orders-show-last-change = Letzte Änderung zeigen
orders-reset-columns = Spalten zurücksetzen
orders-open-order = Öffnen
orders-mark = { $status ->
    [confirmed] Bestätigen
    [in-progress] Arbeit beginnen
    [ready] Fertigmelden
    [delivered] Ausliefern
   *[draft] Zurück zum Entwurf
}
orders-open-customer = Kunde öffnen
orders-copy-number = Nummer kopieren
orders-number-copied = Auftragsnummer { $number } kopiert
orders-delete = Löschen
orders-delete-one = { $order } löschen
orders-deleted-one = { $order } gelöscht
orders-none-stale = Kein ausgelieferter Auftrag ist älter als ein Jahr
orders-delete-stale = { $count ->
    [one] 1 ausgelieferten Auftrag löschen
   *[other] { $count } ausgelieferte Aufträge löschen
}
orders-deleted-stale = { $count ->
    [one] 1 ausgelieferter Auftrag gelöscht
   *[other] { $count } ausgelieferte Aufträge gelöscht
}
orders-delete-stale-consequence = Jeder wurde vor mehr als einem Jahr ausgeliefert. Sie werden mit ihren Positionen endgültig gelöscht und zählen nicht mehr in den Summen ihrer Kunden.
orders-keep-them = Behalten
orders-no-match = Keine Aufträge passen zu diesen Filtern
orders-no-match-body = Entfernen Sie sie, um alle { $orders } zu sehen.
orders-empty = { $filter ->
    [ready] Keine Aufträge sind fertig
    [delivered] Noch keine Aufträge ausgeliefert
   *[other] Noch keine Aufträge
}
orders-empty-body = { $filter ->
    [ready] Aufträge erscheinen hier, sobald sie gefertigt und bereit zur Auslieferung sind.
    [delivered] Aufträge erscheinen hier, sobald sie übergeben sind.
   *[other] Angenommene Aufträge erscheinen hier, die neuesten zuerst.
}
orders-none-open = Kein Auftrag geöffnet
orders-none-open-body = Wählen Sie einen Auftrag, um hier seine Positionen und seinen Verlauf zu sehen.
orders-lines = Positionen
orders-line-detail = { $quantity } zu { $price }
orders-history = Verlauf
orders-taken = Angenommen
orders-unknown-product = Ein Produkt, das es nicht mehr gibt

## Lieferanten

suppliers-search = Lieferanten nach Name oder Ort suchen
suppliers-lead-time = Lieferzeit
suppliers-within-a-week = Innerhalb einer Woche
suppliers-one-to-two-weeks = Eine bis zwei Wochen
suppliers-longer = Länger
suppliers-name = Name
suppliers-low = { $count } werden knapp
suppliers-no-match = Keine Lieferanten passen
suppliers-empty = Noch keine Lieferanten
suppliers-empty-body = Lieferanten erscheinen hier, sobald Materialien nennen, wer sie liefert.
suppliers-none-open = Kein Lieferant geöffnet
suppliers-none-open-body = Wählen Sie einen Lieferanten, um zu sehen, wen Sie fragen und was er liefert.
suppliers-change = Ändern
suppliers-apply = Übernehmen
suppliers-copy-email = E-Mail kopieren
suppliers-email-copied = E-Mail-Adresse kopiert
suppliers-rename = Umbenennen
suppliers-contact = Ansprechpartner
suppliers-town = Ort
suppliers-below-reorder = Unter Meldebestand
suppliers-last-delivery = Letzte Lieferung
list-clear-search = Leeren Sie die Suche, um alle { $things } zu sehen.

## Kunden

customers-search = Kunden nach Name oder Ort suchen
customers-since = Kunde seit
customers-view = { $view ->
    [orders] Aufträge
    [notes] Notizen
   *[overview] Übersicht
}
customers-no-match = Keine Kunden passen
customers-empty = Noch keine Kunden
customers-empty-body = Kunden erscheinen hier mit ihrem ersten Auftrag.
customers-notes-placeholder = Was zu merken ist: wie sie angesprochen werden möchten, wohin geliefert wird
customers-notes-hint = Wird beim Tippen gespeichert, für alle in der Werkstatt.
customers-delivered-value = Ausgelieferter Wert
customers-last-order = Letzter Auftrag
customers-no-orders = Noch keine Aufträge
customers-no-orders-body = { $name } hat noch nichts bestellt. Die Aufträge erscheinen hier.
customers-due = Fällig { $date }
customers-new-order = Neuer Auftrag für diesen Kunden
customers-show-orders = Aufträge zeigen
customers-edit-notes = Notizen bearbeiten
customers-none-open = Kein Kunde geöffnet
customers-none-open-body = Wählen Sie einen Kunden, um hier seine Aufträge und Notizen zu sehen.

## Materialien

noun-material-title = Material
noun-supplier-title = Lieferant
materials-unit-price = Stückpreis
materials-stock = Bestand
materials-shelves = Regale
materials-stock-note = Was in den Regalen liegt, wie zuletzt gezählt. Gelb unter dem Meldebestand, rot, wenn nichts mehr da ist. Doppelklick oder Eingabetaste, um eine Zählung einzutragen.
materials-stock-whole = Geben Sie den Bestand als ganze Zahl ein, 0 oder mehr.
materials-stock-number = Geben Sie den Bestand als Zahl ein, etwa 12.
materials-reorder = Meldebestand
materials-reorder-note = Der Bestand, ab dem nachbestellt wird. Je wärmer die Zelle, desto näher ist der Bestand daran; danach wird sortiert.
materials-reorder-at = Meldebestand { $quantity }
materials-value = Wert
materials-value-note = Bestand mal Stückpreis.
materials-trend = Letzte 12 Wochen
materials-trend-note = Bestand am Ende jeder der letzten zwölf Wochen, die älteste zuerst.
materials-stock-saved = Bestand von { $name } gespeichert.
materials-stock-value = Lagerwert
materials-categories = Kategorien
materials-from-12-weeks = in 12 Wochen

## Übersicht

overview-deliveries = Auslieferungen
overview-revenue = Umsatz
overview-late-orders = Überfällige Aufträge
overview-activity = Letzte Ereignisse
overview-open-orders = Offene Aufträge
overview-from-last-week = seit letzter Woche
overview-none-due = Diese Woche ist kein Auftrag fällig.
overview-due-this-week = { $count ->
    [one] 1 Auftrag ist diese Woche fällig.
   *[other] { $count } Aufträge sind diese Woche fällig.
}
overview-show-them = Anzeigen
overview-delivered = Ausgeliefert
overview-no-revenue = Noch kein Umsatz
overview-no-revenue-body = Ausgelieferte Aufträge zählen hier, nach Monat.
overview-no-stock = Noch kein Bestand gezählt
overview-no-stock-body = Zählen Sie Ihren Bestand einmal, um die Linie zu beginnen.
overview-caught-up = Alles erledigt
overview-none-late = Kein Auftrag ist überfällig.
overview-none-low = Nichts wird knapp
overview-none-low-body = Jedes Material liegt über seinem Meldebestand.
overview-no-activity = Noch nichts geschehen
overview-no-activity-body = Angenommene, weitergeführte und ausgelieferte Aufträge erscheinen hier.
