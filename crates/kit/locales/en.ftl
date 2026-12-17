# The kit's own text, English: the language every kit message exists in.
#
# Every id starts with `kit-`; an app overrides one by defining it in its own
# catalogue. Variables use underscores. Plain sentences: no separators joining facts,
# no em dashes, no ellipses (`cargo xtask tropes` reads this file too).

kit-language-name = English

## Values: words of `format::Format`

kit-missing-not-started = Not started
kit-missing-none-yet = None yet
kit-missing-unknown = Unknown
kit-missing-not-read-yet = Not read yet
kit-missing-hidden-by-key = Hidden by your key
kit-missing-not-sold = Not sold
kit-missing-no-price = No price

# A count of zero, before the app's plural noun: No currencies.
kit-count-none = No { $things }
kit-list-none = None
kit-list-two = { $first } and { $second }
kit-list-three = { $first }, { $second } and { $third }
kit-list-more = { $first }, { $second } and { $count } more
kit-range = { $from } to { $to }

kit-unit-points = pp
kit-compact-thousands = k
kit-compact-millions = M
kit-compact-billions = B
kit-compact-trillions = T
kit-unit-days = d
kit-unit-hours = h
kit-unit-minutes = min
kit-unit-seconds = s

kit-age-now = Just now
kit-age-minutes = { $count ->
    [one] 1 minute ago
   *[other] { $count } minutes ago
}
kit-age-hours = { $count ->
    [one] 1 hour ago
   *[other] { $count } hours ago
}
kit-age-yesterday = Yesterday
kit-date-time = { $date } at { $time }

kit-month-short = { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
}
kit-month-long = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
}
kit-month-year = { $month } { $year }
kit-weekday-short = { $weekday ->
    [1] Mon
    [2] Tue
    [3] Wed
    [4] Thu
    [5] Fri
    [6] Sat
   *[7] Sun
}
kit-weekday-narrow = { $weekday ->
    [1] Mo
    [2] Tu
    [3] We
    [4] Th
    [5] Fr
    [6] Sa
   *[7] Su
}
kit-weekday-long = { $weekday ->
    [1] Monday
    [2] Tuesday
    [3] Wednesday
    [4] Thursday
    [5] Friday
    [6] Saturday
   *[7] Sunday
}

## Keys, as shortcuts and key caps name them (GPUI's key names)

kit-key = { $key ->
    [enter] Enter
    [escape] Esc
    [space] Space
    [tab] Tab
    [backspace] Backspace
    [delete] Delete
    [insert] Insert
    [home] Home
    [end] End
    [pageup] Page Up
    [pagedown] Page Down
    [up] ↑
    [down] ↓
    [left] ←
    [right] →
    [menu] Menu
    [ctrl] Ctrl
    [alt] Alt
    [shift] Shift
    [win] Win
    [fn] Fn
   *[other] { $key }
}

## Dashboard

kit-dashboard-add-widget = Add widget
kit-dashboard-all-shown = Every widget is shown
kit-dashboard-reset = Reset to default
kit-dashboard-options = Widget options
# Move a widget one place in the reading direction (Alt+Left, Alt+Right).
kit-dashboard-move-left = Move left
kit-dashboard-move-right = Move right
kit-dashboard-remove = Remove
kit-dashboard-remove-title = Remove { $title }
kit-dashboard-removed = { $title } removed
kit-dashboard-show-all = Show all
kit-dashboard-empty-title = No widgets on this page
kit-dashboard-empty-body = Add the ones you want with Add widget, or bring back the default set.
kit-dashboard-size-small = Small
kit-dashboard-size-wide = Wide
kit-dashboard-size-tall = Tall
kit-dashboard-size-large = Large

## States

kit-state-try-again = Try again
kit-state-details = Details
kit-state-refreshing = Refreshing
kit-state-open-settings = Open settings
kit-state-offline-banner = You are offline. Loaded data stays usable; changes wait until you are back.
# Why something did not load, after kit-state-failed or kit-state-page-failed.
kit-state-offline-cause = you are offline
# A part's problem in place of its data; the cause is a clause: the server did not answer.
kit-state-failed = Could not load, { $cause }
kit-state-page-failed = Could not load this page, { $cause }.
# A failed refresh and when the data kept is from: a time today or a date.
kit-state-offline-since = Offline, from { $since }
kit-state-refresh-failed-since = Could not refresh, from { $since }
# The data's age: from 2 hours ago, from yesterday.
kit-state-from = from { $age }

## Keyboard: the kit's shortcuts, the palette and the shortcuts page

kit-shortcut-palette = Search everything
kit-shortcut-palette-description = Find a page, a record or an action and go to it.
kit-shortcut-shortcuts = Show keyboard shortcuts
kit-shortcut-shortcuts-description = List every shortcut, grouped, with a search.
kit-shortcut-next-region = Next region
kit-shortcut-next-region-description = Move focus to the next part of the window.
kit-shortcut-previous-region = Previous region
kit-shortcut-previous-region-description = Move focus to the part of the window before.
kit-shortcuts-group-general = General
kit-shortcuts-group-navigation = Navigation
kit-shortcuts-title = Keyboard shortcuts
kit-shortcuts-description = Every shortcut and where it works
kit-shortcuts-search = Search shortcuts
kit-shortcuts-none-title = No shortcut matches
kit-shortcuts-none-body = Try a word from its name or a key such as Ctrl.
kit-palette-kind-page = Page
kit-palette-kind-action = Action
kit-palette-placeholder = Search pages, records and actions
kit-palette-nothing = Nothing matches

## Overlays

kit-shortcut-toast = Go to the latest message
kit-shortcut-toast-description = Move focus to the newest toast; Enter runs its action, Esc closes it.
kit-guard-keep = Keep
kit-guard-undo = Undo
# Editing a name in place: the tooltip on the name.
kit-rename = Rename

## Empty states and chrome

kit-empty-clear-filters = Clear filters
kit-crumb-search = Search
kit-sidebar-expand = Expand the sidebar
kit-sidebar-collapse = Collapse the sidebar
# A record's pane: its header's overflow menu, Back and Close.
kit-pane-more-actions = More actions
kit-pane-back = Back
kit-pane-close = Close
kit-bottom-bar-more = More

## Data: tables and totals

kit-total = Total
kit-total-sum = Sum
kit-total-average = Average
kit-total-count = Count
kit-table-columns = Columns
kit-table-reset-columns = Reset to default
kit-table-empty-title = Nothing here yet
kit-table-empty-body = Rows appear here once there are any.
kit-table-not-editable = This column cannot be edited.
kit-sort-smallest-first = smallest first
kit-sort-largest-first = largest first
kit-sort-a-to-z = A to Z
kit-sort-z-to-a = Z to A
# A sorted column's header, for screen readers: Total, sorted largest first.
kit-table-header-sorted = { $column }, sorted { $direction }
# A column header's tooltip; the column's name is lower case inside the sentence.
kit-table-sort-hint = Click to sort by { $column }. Shift-click adds it to the sort.
kit-table-sorted = Sorted by { $column }, { $direction }.
kit-table-sorted-key = Sorted by { $column }, { $direction } (sort key { $position } of { $keys }).
# What a click on a sorted column's header does: the second line of its tooltip.
kit-table-sort-ascending = Sort ascending
kit-table-sort-descending = Sort descending

## Forms

kit-form-fill-in = Fill in this field
kit-form-pick-one = Pick one of the options
kit-form-tick = Tick this box
kit-form-enter-amount = Enter an amount, like { $example }
kit-form-whole-number = Enter a whole number, like { $example }
kit-form-decimal-number = { $places ->
    [one] Enter a number with up to 1 decimal place, like { $example }
   *[other] Enter a number with up to { $places } decimal places, like { $example }
}
kit-form-number-between = Enter a number from { $min } to { $max }
kit-form-number-at-least = Enter a number of at least { $min }
kit-form-number-at-most = Enter a number of at most { $max }
kit-form-enter-date = Enter a date like { $example }, or pick one
kit-form-enter-time = Enter a time like { $example }
kit-form-enter-date-time = Enter a date and a time, like { $date } and { $time }
# A select's text before anything is chosen.
kit-form-select = Choose one
kit-form-use-calculated = Use calculated
kit-form-calculated = Calculated
# A calculated value the user set by hand instead.
kit-form-set-by-you = Set by you
# Edit a calculated value: set one by hand.
kit-form-set-value = Set a value
# Edit a value shown as text in a list of values.
kit-form-edit = Edit
kit-form-optional = Optional
kit-form-saved = Saved
kit-form-saving = Saving
kit-form-save = Save
kit-form-discard = Discard
kit-form-hour = Hour
kit-form-minute = Minute
kit-form-changes = { $count ->
    [one] 1 change
   *[other] { $count } changes
}
kit-form-leave-title = Leave without saving?
kit-form-leave-body = { $count ->
    [one] Leaving discards 1 change.
   *[other] Leaving discards { $count } changes.
}
kit-form-keep-editing = Keep editing
kit-form-discard-changes = Discard changes

## Search and facets

kit-yes = Yes
kit-no = No
kit-search-from = From { $value }
kit-search-under = Under { $value }
kit-search-any = Any
kit-search-filters = Filters
kit-search-clear-all = Clear all
# Filters whose tokens do not fit the search field, as a count.
kit-search-more-filters = { $count } more
kit-shortcut-search = Search this page
kit-shortcut-search-description = Put the cursor in the page's search field.
# A Sort menu entry: what it sorts by and the direction. Due date, soonest first.
kit-sort-option = { $field }, { $direction }
kit-sort-lowest-first = lowest first
kit-sort-highest-first = highest first
kit-sort-soonest-first = soonest first
kit-sort-latest-first = latest first
kit-sort-oldest-first = oldest first
kit-sort-newest-first = newest first

## The date picker's month

kit-calendar-previous-month = Previous month
kit-calendar-next-month = Next month

## Notifications: the bell, the center and their toasts

kit-notify-title = Notifications
kit-notify-now = Now
kit-notify-earlier = Earlier
kit-notify-today = Today
kit-notify-clear-all = Clear all
kit-notify-dismiss = Dismiss
kit-notify-close = Close
kit-notify-cancel = Cancel
kit-notify-cancelling = Cancelling
# Progress of a running task: 12 of 40.
kit-notify-progress = { $done } of { $total }
kit-notify-empty-title = No notifications
kit-notify-empty-body = News about work the app does on its own shows up here.
kit-notify-bell-unread = { $count ->
    [one] 1 unread notification
   *[other] { $count } unread notifications
}
kit-notify-bell-running = { $count ->
    [one] 1 task is running
   *[other] { $count } tasks are running
}
# What runs, for the tray's tooltip.
kit-notify-running-one = { $title } is running
kit-notify-running-more = { $count ->
    [one] { $title } and 1 more are running
   *[other] { $title } and { $count } more are running
}
