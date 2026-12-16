# Workbench's own words, beside the kit's catalogue. Sample data (names, products,
# towns) is not here: it stays as the seed has it.

app-name = Workbench

## The domain

unit-piece = piece
unit-pieces = pieces
unit-pack = pack
unit-packs = packs

category-timber = Timber
category-sheet-goods = Sheet goods
category-hardware = Hardware
category-fixings = Fixings
category-finishes = Finishes
category-upholstery = Upholstery

status-draft = Draft
status-confirmed = Confirmed
status-in-progress = In progress
status-ready = Ready
status-delivered = Delivered

country-at = Austria
country-be = Belgium
country-de = Germany
country-gb = United Kingdom
country-ie = Ireland
country-nl = Netherlands

# What happened, in the activity log.
event-order-taken = Order { $number } taken for { $customer }.
event-order-moved = Order { $number } is now { $status ->
    [draft] a draft
    [confirmed] confirmed
    [in-progress] in progress
    [ready] ready
   *[delivered] delivered
}.
event-order-deleted = Order { $number } deleted.
event-order-restored = Order { $number } restored.
event-orders-deleted = { $count ->
    [one] One delivered order deleted.
   *[other] { $count } delivered orders deleted.
}
event-delivered = { $material } delivered.
event-stock-counted = Stock of { $material } counted.
event-stock-imported = Stock count imported for { $count } materials.
event-supplier-renamed = Supplier renamed to { $name }.
event-price-raised = { $supplier } raised { $material } by { $percent } %.
event-product-priced = Price of { $product } changed.
event-profile-saved = Workshop profile saved.

## The backend's areas and errors

area-overview = Overview
area-orders = Orders
area-materials = Materials
area-customers = Customers
area-suppliers = Suppliers
area-workshop = Workshop profile

error-offline = You are offline. Check the connection, then try again.
error-unavailable = The workshop server did not answer for { $area ->
    [overview] the overview
    [orders] orders
    [materials] materials
    [customers] customers
    [suppliers] suppliers
   *[workshop] the workshop profile
}. Try again in a moment.
error-denied = Your account may not open { $area ->
    [overview] the overview
    [orders] orders
    [materials] materials
    [customers] customers
    [suppliers] suppliers
   *[workshop] the workshop profile
}. Ask the workshop owner for access.
error-gone = { $kind ->
    [order] Order
    [customer] Customer
    [product] Product
    [material] Material
   *[supplier] Supplier
} { $id } no longer exists.
error-undo-expired = Order { $number } cannot be restored: the time to undo has passed.
refused-no-name = A name is needed.
refused-no-rate = The hourly rate must be more than zero.
refused-price = A price must be more than zero.
refused-no-lines = An order needs at least one line.
refused-due = Pick a due date after today.
# A missing permission, as a page says it, with Open settings beside it.
problem-denied = Your account needs access to { $area ->
    [overview] the overview
    [orders] orders
    [materials] materials
    [customers] customers
    [suppliers] suppliers
   *[workshop] the workshop profile
} to show this. Ask the workshop owner, or give it in settings.
# A failure's cause, inside the kit's sentence.
problem-unavailable = the workshop server did not answer for { $area ->
    [overview] the overview
    [orders] orders
    [materials] materials
    [customers] customers
    [suppliers] suppliers
   *[workshop] the workshop profile
}
not-saved = Not saved. { $reason }

## Work behind the bell

sync-source = Accounting
sync-title = Sync with the accounting system
sync-stage-reading = Reading delivered orders
sync-stage-sending = Sending invoices
sync-failed = Sync failed
sync-failed-body = { $sent ->
    [0] No invoice was sent.
    [one] One invoice was sent before it stopped.
   *[other] { $sent } invoices were sent before it stopped.
} { $reason }
sync-try-again = Try again
sync-done = Accounting synced
sync-done-body = { $count ->
    [one] One invoice sent.
   *[other] { $count } invoices sent.
}
price-raised-title = { $material } went up { $percent } %
price-raised-body = { $supplier } raised the price from today.
open-supplier = Open supplier
stock-imported-title = Stock count imported
stock-imported-body = { $count } materials counted by the scanner.

## Navigation

nav-overview = Overview
nav-orders = Orders
nav-materials = Materials
nav-customers = Customers
nav-suppliers = Suppliers
nav-settings = Settings
orders-all = All orders
orders-open = Open
orders-ready = Ready
orders-delivered = Delivered
order-name = Order { $number }
customer-name = Customer { $id }
supplier-name = Supplier { $id }

## Keyboard and palette

keys-group-go-to = Go to
keys-group-orders = Orders
keys-new-order = New order
keys-new-order-description = Take an order for a customer, in a sheet beside the list.
keys-delete-order = Delete the order
keys-delete-order-description = Delete the order selected in the table; Undo brings it back for a while.
keys-search = Search this page
keys-search-description = Put the cursor in the search of Orders, Customers or Suppliers.
keys-refresh = Refresh
keys-refresh-description = Load every page's data again.
keys-go-overview = Go to the overview
keys-go-orders = Go to the orders
keys-go-materials = Go to the materials
keys-go-customers = Go to the customers
keys-go-suppliers = Go to the suppliers
keys-open-settings = Open the settings
palette-orders = { $filter ->
    [open] Open orders
    [ready] Ready orders
    [delivered] Delivered orders
   *[all] Orders
}
palette-orders-keyword = orders
palette-stock-keyword = stock
palette-categories-keyword = categories
palette-late = Show late orders
palette-late-detail = Orders past their due date and not delivered.
palette-delete-stale = Delete delivered orders older than a year
palette-delete-stale-detail = Asks first, naming how many.
kind-order = Order
kind-customer = Customer
kind-supplier = Supplier
kind-material = Material

## Settings

settings-profile = Workshop profile
settings-profile-description = Name and address
settings-pricing = Pricing
settings-pricing-description = Rates and suggested prices
settings-shortcuts = Keyboard shortcuts
settings-shortcuts-description = Every command's keys
settings-appearance = Appearance
settings-appearance-description = Theme, density and language
settings-simulate = Simulate
settings-simulate-description = Latency, failures, events
appearance-theme = Theme
appearance-theme-hint = System follows the device's setting.
appearance-density = Density
appearance-density-hint = Compact shows more at once; Comfortable gives text and controls more room.
appearance-language = Language
appearance-language-hint = System follows the language Windows is set to.
appearance-light = Light
appearance-dark = Dark
appearance-system = System
appearance-compact = Compact
appearance-comfortable = Comfortable
simulate-latency = Latency
simulate-latency-hint = Normal answers in 300 to 800 ms, slow in 3 s.
simulate-latency-none = None
simulate-latency-normal = Normal
simulate-latency-slow = Slow
simulate-offline = Offline
simulate-offline-hint = No request reaches the server.
simulate-fail-next = Fail the next request
simulate-fail-next-hint = Whatever it asks for; then this turns itself off.
simulate-events = Events
simulate-events-hint = What the app reports behind the bell. A sync fails while orders fail, offline, or with Fail the next request on.
simulate-run = Run
simulate-sync = Run an accounting sync
simulate-sync-hint = Sends the delivered orders' invoices, with progress and Cancel.
simulate-price = A supplier changes a price
simulate-price-hint = The dearest material goes up 8 %.
simulate-stock = A stock count arrives
simulate-stock-hint = Logged quietly, without a toast.
simulate-fails = Fails
simulate-denied = No permission
simulate-by-area = By area
simulate-by-area-hint = Every request for the area fails, or the account may not open it.

## Pricing

pricing-rates = Rates
pricing-rate = Hourly rate
pricing-rate-unit = €/h
pricing-rate-hint = What an hour in the workshop costs; suggested prices follow it.
pricing-rate-expect = Enter what an hour costs, like 52.00
pricing-overhead = Overhead
pricing-overhead-hint = Rent, tools and power, on top of materials and work.
pricing-margin = Margin
pricing-margin-hint = Profit, on top of cost and overhead.
pricing-percent-expect = Enter a whole percent from 0 to 200, like { $example }
pricing-prices = Product prices
pricing-prices-hint = Each follows the price the rates suggest. Edit one to set your own; its reset goes back to the calculation.
pricing-price-expect = Enter a price in euros, like 1450

## Workshop profile

profile-name = Name
profile-name-expect = Enter the workshop's name, as customers know it
profile-name-hint = On quotes and invoices.
profile-address = Address
profile-address-hint = Where customers collect their furniture.
profile-email = Email
profile-email-expect = Enter an email address, like hello@example.com
profile-email-hint = Where customers write to.
profile-opened = Opening date
profile-country = Country
profile-notes = Notes
profile-notes-placeholder = Holidays, parking, the side door
profile-notes-hint = Only the workshop sees these.
profile-delete = Delete workshop
profile-delete-hint = Deletes every order, customer, material and supplier for good. This cannot be undone.
profile-deleted = Workshop deleted
profile-delete-consequence = Its { $what } go for good. This profile stays, to start again.
profile-delete-keep = Keep the workshop
profile-not-deleted = Not deleted. { $reason }

## Counted things

noun-order = order
noun-orders = orders
noun-customer = customer
noun-customers = customers
noun-material = material
noun-materials = materials
noun-supplier = supplier
noun-suppliers = suppliers
noun-delivered-order = delivered order
noun-delivered-orders = delivered orders
noun-working-day = working day
noun-working-days = working days

## New order

new-order = New order
new-order-customer = Customer
new-order-customer-expect = Pick the customer the order is for
new-order-due = Due
new-order-due-hint = When the customer collects it.
new-order-due-after-today = Pick a day after today
new-order-product = Product
new-order-product-expect = Pick a product for this line
new-order-quantity = Quantity
new-order-add-line = Add line
new-order-save = Take order
new-order-saved = Taken
new-order-taken = { $order } taken
new-order-no-customer = Pick a customer.
new-order-no-due = Pick a due date.
order-total = Total

## Orders

orders-heading = { $filter ->
    [open] Open orders
    [ready] Ready to deliver
    [delivered] Delivered orders
   *[all] All orders
}
orders-search = Search orders by number or customer
orders-status = Status
orders-due = Due
orders-due-date = Due date
orders-due-note = When the order is promised. Red once it is late and not yet delivered.
orders-days-late = { $count ->
    [one] 1 day late
   *[other] { $count } days late
}
due-earlier = Earlier
due-this-week = This week
due-next-week = Next week
due-later = Later
orders-total-under = Under { $amount }
orders-total-over = Over { $amount }
orders-late = Late
orders-on-time = On time
orders-number = Number
orders-order = Order
orders-last-change = Last change
orders-view = View
orders-show-last-change = Show last change
orders-reset-columns = Reset columns
orders-open-order = Open
orders-mark = { $status ->
    [confirmed] Confirm
    [in-progress] Start work
    [ready] Mark as ready
    [delivered] Mark as delivered
   *[draft] Back to draft
}
orders-open-customer = Open customer
orders-copy-number = Copy number
orders-number-copied = Order number { $number } copied
orders-delete = Delete
orders-delete-one = Delete { $order }
orders-deleted-one = { $order } deleted
orders-none-stale = No delivered orders are older than a year
orders-delete-stale = { $count ->
    [one] Delete 1 delivered order
   *[other] Delete { $count } delivered orders
}
orders-deleted-stale = { $count ->
    [one] 1 delivered order deleted
   *[other] { $count } delivered orders deleted
}
orders-delete-stale-consequence = Each was delivered more than a year ago. They go for good, with their lines, and stop counting in their customers' totals.
orders-keep-them = Keep them
orders-no-match = No orders match these filters
orders-no-match-body = Clear them to see all { $orders }.
orders-empty = { $filter ->
    [ready] No orders are ready
    [delivered] No orders delivered yet
   *[other] No orders yet
}
orders-empty-body = { $filter ->
    [ready] Orders show up here once they are made, ready to deliver.
    [delivered] Orders show up here once they are handed over.
   *[other] Orders you take show up here, the newest first.
}
orders-none-open = No order open
orders-none-open-body = Pick an order to see its lines and history here.
orders-lines = Lines
orders-line-detail = { $quantity } at { $price }
orders-history = History
orders-taken = Taken
orders-unknown-product = A product no longer sold

## Suppliers

suppliers-search = Search suppliers by name or town
suppliers-lead-time = Lead time
suppliers-within-a-week = Within a week
suppliers-one-to-two-weeks = One to two weeks
suppliers-longer = Longer
suppliers-name = Name
suppliers-low = { $count } running low
suppliers-no-match = No suppliers match
suppliers-empty = No suppliers yet
suppliers-empty-body = Suppliers show up here once materials name who delivers them.
suppliers-none-open = No supplier open
suppliers-none-open-body = Pick a supplier to see who to ask and what they deliver.
suppliers-change = Change
suppliers-apply = Apply
suppliers-copy-email = Copy email
suppliers-email-copied = Email address copied
suppliers-rename = Rename
suppliers-contact = Contact
suppliers-town = Town
suppliers-below-reorder = Below reorder level
suppliers-last-delivery = Last delivery
list-clear-search = Clear the search to see all { $things }.

## Customers

customers-search = Search customers by name or town
customers-since = Customer since
customers-view = { $view ->
    [orders] Orders
    [notes] Notes
   *[overview] Overview
}
customers-no-match = No customers match
customers-empty = No customers yet
customers-empty-body = Customers show up here with their first order.
customers-notes-placeholder = What to remember: how they like to be called, where to deliver
customers-notes-hint = Saved as you type, for everyone in the workshop.
customers-delivered-value = Delivered value
customers-last-order = Last order
customers-no-orders = No orders yet
customers-no-orders-body = { $name } has not ordered yet. Their orders show up here.
customers-due = Due { $date }
customers-new-order = New order for this customer
customers-show-orders = Show orders
customers-edit-notes = Edit notes
customers-none-open = No customer open
customers-none-open-body = Pick a customer to see their orders and notes here.

## Materials

noun-material-title = Material
noun-supplier-title = Supplier
materials-unit-price = Unit price
materials-stock = Stock
materials-shelves = Shelves
materials-stock-note = What is on the shelves, as last counted. Amber below the reorder level, red when none is left. Double click or press Enter to enter a count.
materials-stock-whole = Enter the stock as a whole number, 0 or more.
materials-stock-number = Enter the stock as a number, like 12.
materials-reorder = Reorder at
materials-reorder-note = The stock at which to order more. The warmer the cell, the closer the stock is to it; it sorts by that closeness.
materials-reorder-at = Reorder at { $quantity }
materials-value = Value
materials-value-note = Stock times unit price.
materials-trend = Last 12 weeks
materials-trend-note = Stock at the end of each of the last twelve weeks, oldest first.
materials-stock-saved = Stock of { $name } saved.
materials-stock-value = Stock value
materials-categories = Categories
materials-from-12-weeks = from 12 weeks ago

## Overview

overview-deliveries = Deliveries
overview-revenue = Revenue
overview-late-orders = Late orders
overview-activity = Recent activity
overview-open-orders = Open orders
overview-from-last-week = from last week
overview-none-due = No order is due this week.
overview-due-this-week = { $count ->
    [one] 1 order is due this week.
   *[other] { $count } orders are due this week.
}
overview-show-them = Show them
overview-delivered = Delivered
overview-no-revenue = No revenue yet
overview-no-revenue-body = Delivered orders count here, by month.
overview-no-stock = No stock counted yet
overview-no-stock-body = Count your stock once to start the line.
overview-caught-up = All caught up
overview-none-late = No order is late.
overview-none-low = Nothing is running low
overview-none-low-body = Every material is above its reorder level.
overview-no-activity = Nothing has happened yet
overview-no-activity-body = Orders taken, moved and delivered show here.
