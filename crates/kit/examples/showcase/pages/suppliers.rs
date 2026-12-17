//! Suppliers: who delivers what, under its search, and the open supplier's pane
//! beside the list: its name renamed in place in the pane's title, its lead time
//! changed in a small edit popover, and its materials, those running low first. What
//! each supplies comes with the materials: when those fail, the rows say so on their
//! own, and the names stay.

use veelume_kit::format::{Format, Formatted, Missing};
use veelume_kit::gpui::prelude::*;
use veelume_kit::gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, SharedString, Subscription, Task, WeakEntity,
    Window, div, px,
};
use veelume_kit::l10n::{self, Texts};
use veelume_kit::overlay::{Emphasis, OverlayAction, PopoverButton, Toast};
use veelume_kit::parts::{
    DataRow, EditableText, EditableTextEvent, EmptyState, Facet, Facets, Fact, FailedPage, Icon,
    ListDetailState, ListFoot, ListPage, ListRow, Load, LoadState, PaneAction, PaneHeader, Reveal,
    RowList, SearchBar, SearchEvent, Shown, SortValue, SortWords, Stepper, TextRole, Tone,
    TypeScale as _, facts, icon, scroll_area, section, section_header, skeleton_facts,
    skeleton_list,
};
use veelume_kit::{space, tokens};

use super::{count_of, load, local, open_settings};
use crate::app::{navigate, open_material};
use crate::backend::{MaterialRow, Revision, backend, changed};
use crate::model::{Supplier, SupplierId};
use crate::route::Route;

/// The suppliers' scope, in `t`'s words: words search the name and the town; the
/// facet is how long they take to deliver.
fn facets(t: Texts) -> Facets<Supplier> {
    Facets::new(
        tr!(t, "suppliers-search"),
        tr!(t, "noun-supplier"),
        tr!(t, "noun-suppliers"),
    )
    .text(|s: &Supplier| s.name.clone().into())
    .text(|s: &Supplier| s.town.clone().into())
    .facet(
        Facet::range("lead", tr!(t, "suppliers-lead-time"), |s: &Supplier| {
            Some(f64::from(s.lead_time_days))
        })
        .band(tr!(t, "suppliers-within-a-week"), None, Some(6.))
        .band(tr!(t, "suppliers-one-to-two-weeks"), Some(6.), Some(11.))
        .band(tr!(t, "suppliers-longer"), Some(11.), None)
        .format(|days, f| working_days(f, days.round() as u32)),
    )
    .sort_both(
        "name",
        tr!(t, "suppliers-name"),
        SortWords::Alphabet,
        |s: &Supplier| SortValue::Text(s.name.clone().into()),
    )
    .sort_both(
        "lead",
        tr!(t, "suppliers-lead-time"),
        SortWords::Amount,
        |s: &Supplier| SortValue::Number(f64::from(s.lead_time_days)),
    )
}

/// `days` working days, in the format's language.
fn working_days(f: &Format, days: u32) -> Formatted {
    count_of(
        f,
        days as usize,
        tr!(f, "noun-working-day"),
        tr!(f, "noun-working-days"),
    )
}

pub struct SuppliersPage {
    open: Option<SupplierId>,
    list: LoadState<Vec<Supplier>>,
    /// Every material, for what each supplier supplies.
    materials: LoadState<Vec<MaterialRow>>,
    search: Option<Entity<SearchBar<Supplier>>>,
    split: Entity<ListDetailState>,
    /// The supplier just picked in the list (not opened from elsewhere).
    picked: Option<SupplierId>,
    /// The open supplier's name, renamed in place.
    name: Option<(SupplierId, Entity<EditableText>, Subscription)>,
    /// The lead time being set in the edit popover.
    draft: i64,
    /// The language the words were made in.
    words: Texts,
    _loads: [Task<()>; 2],
    _subscriptions: Vec<Subscription>,
}

impl SuppliersPage {
    /// The list's search, once the suppliers are in.
    #[cfg(test)]
    pub fn search_entity(&self) -> Option<Entity<SearchBar<Supplier>>> {
        self.search.clone()
    }

    pub fn new(open: Option<SupplierId>, cx: &mut Context<'_, Self>) -> Self {
        let split = cx.new(|cx| {
            let mut state = ListDetailState::new(px(420.));
            // Opened from elsewhere: the supplier comes into view in the middle.
            state.select_revealing(
                open.map(|id| SharedString::from(id.to_string())),
                Reveal::Center,
                cx,
            );
            state
        });
        let subscriptions = vec![
            cx.observe(&split, |_, _, cx| cx.notify()),
            cx.observe_global::<Revision>(|this, cx| this.load(cx)),
            l10n::observe(cx, |_: &mut Self, cx| cx.notify()),
        ];
        let mut page = Self {
            words: Texts::of(cx),
            open,
            list: LoadState::new(),
            materials: LoadState::new(),
            search: None,
            split,
            picked: None,
            name: None,
            draft: 0,
            _loads: [Task::ready(()), Task::ready(())],
            _subscriptions: subscriptions,
        };
        page.load(cx);
        page
    }

    /// The language changed (drawn next, with the window at hand): the search's
    /// scope in the new words.
    fn reword(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let t = Texts::of(cx);
        if self.words.locale() == t.locale() {
            return;
        }
        self.words = t;
        if let Some(search) = self.search.clone() {
            search.update(cx, |s, cx| s.set_facets(facets(t), window, cx));
        }
    }

    pub fn show(&mut self, open: Option<SupplierId>, cx: &mut Context<'_, Self>) {
        self.open = open;
        // Opened from elsewhere (a link, the palette): in the middle of the list's
        // view; picked in the list: the least scroll.
        let reveal = if open.is_some() && open == self.picked.take() {
            Reveal::Nearest
        } else {
            Reveal::Center
        };
        self.split.update(cx, |s, cx| {
            s.select_revealing(
                open.map(|id| SharedString::from(id.to_string())),
                reveal,
                cx,
            )
        });
        cx.notify();
    }

    /// The suppliers the breadcrumb switches between, by name.
    pub fn crumb_suppliers(&self) -> Vec<(SupplierId, String)> {
        self.list
            .data()
            .map(|rows| rows.iter().map(|s| (s.id, s.name.clone())).collect())
            .unwrap_or_default()
    }

    pub fn name_of(&self, id: SupplierId) -> Option<String> {
        self.list
            .data()
            .and_then(|rows| rows.iter().find(|s| s.id == id).map(|s| s.name.clone()))
    }

    /// The supplier shows alone (a narrow window): its pane has Back.
    pub fn detail_alone(&self, cx: &App) -> bool {
        self.split.read(cx).detail_alone()
    }

    /// The open supplier's name editor, once its pane has drawn (tests).
    #[cfg(test)]
    pub fn open_name_editor(&self) -> Option<Entity<EditableText>> {
        self.name.as_ref().map(|(_, editor, _)| editor.clone())
    }

    /// Start renaming the open supplier, as its menu's Rename does (`--open rename`).
    pub fn rename(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some((_, editor, _)) = &self.name {
            editor.update(cx, |e, cx| e.edit(window, cx));
        }
    }

    fn load(&mut self, cx: &mut Context<'_, Self>) {
        self.load_list(cx);
        self.load_materials(cx);
    }

    fn load_list(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).suppliers();
        self._loads[0] = load(
            self,
            |p| &mut p.list,
            request,
            |this, cx| {
                if let (Some(search), Some(rows)) = (&this.search, this.list.data()) {
                    let rows = rows.clone();
                    search.update(cx, |s, cx| s.set_rows(rows, cx));
                }
                // The name as stored, unless it is being edited.
                if let (Some((id, editor, _)), Some(rows)) = (&this.name, this.list.data())
                    && let Some(supplier) = rows.iter().find(|s| s.id == *id)
                {
                    let name = supplier.name.clone();
                    editor.update(cx, |e, cx| {
                        if !e.is_editing() {
                            e.set_value(name, cx)
                        }
                    });
                }
            },
            cx,
        );
    }

    fn load_materials(&mut self, cx: &mut Context<'_, Self>) {
        let request = backend(cx).materials();
        self._loads[1] = load(self, |p| &mut p.materials, request, |_, _| {}, cx);
    }

    fn search_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SearchBar<Supplier>> {
        if let Some(search) = &self.search {
            return search.clone();
        }
        let rows = self.list.data().cloned();
        let t = Texts::of(cx);
        let search = cx.new(|cx| {
            let mut bar =
                SearchBar::new("suppliers-search", facets(t), Vec::new(), window, cx).in_list_bar();
            match rows {
                Some(rows) => bar.set_rows(rows, cx),
                None => bar.set_loading(true, cx),
            }
            bar
        });
        self._subscriptions
            .push(cx.subscribe(&search, |_, _, _: &SearchEvent, cx| cx.notify()));
        self.search = Some(search.clone());
        search
    }

    /// The open supplier's name editor: made for each supplier opened, saving through
    /// the backend; a refusal puts the stored name back and says why.
    fn name_editor(
        &mut self,
        supplier: &Supplier,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<EditableText> {
        if let Some((id, editor, _)) = &self.name
            && *id == supplier.id
        {
            return editor.clone();
        }
        let id = supplier.id;
        let stored = supplier.name.clone();
        let editor = cx.new(|cx| EditableText::new(stored, cx).role(TextRole::Heading));
        let subscription = cx.subscribe_in(
            &editor,
            window,
            move |this, editor, event: &EditableTextEvent, window, cx| {
                let EditableTextEvent::Saved(name) = event;
                let request = backend(cx).rename_supplier(id, name.to_string());
                let before = this.name_of(id).unwrap_or_default();
                let editor = editor.clone();
                cx.spawn_in(window, async move |_, cx| {
                    let result = request.await;
                    cx.update(|window, cx| match result {
                        Ok(_) => changed(cx),
                        Err(error) => {
                            editor.update(cx, |e, cx| e.set_value(before, cx));
                            Toast::new(error.message(Texts::of(cx))).show(window, cx);
                        }
                    })
                    .ok();
                })
                .detach();
            },
        );
        self.name = Some((id, editor.clone(), subscription));
        editor
    }

    fn list_pane(
        &mut self,
        search: &Entity<SearchBar<Supplier>>,
        cx: &mut Context<'_, Self>,
    ) -> (AnyElement, Option<AnyElement>) {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let (suppliers, narrowed, all): (Vec<Supplier>, bool, usize) = {
            let s = search.read(cx);
            (s.matching_rows(), s.state().is_narrowed(), s.rows().len())
        };
        let body: AnyElement = if suppliers.is_empty() && narrowed {
            let search = search.clone();
            let every = count_of(&f, all, tr!(t, "noun-supplier"), tr!(t, "noun-suppliers")).text;
            EmptyState::no_matches("suppliers-none", tr!(t, "suppliers-no-match"))
                .body(tr!(t, "list-clear-search", things = every))
                .on_clear(move |_, window, cx| search.update(cx, |s, cx| s.clear(window, cx)))
                .into_any_element()
        } else if suppliers.is_empty() {
            EmptyState::nothing_yet("suppliers-none", tr!(t, "suppliers-empty"))
                .icon(Icon::Company)
                .body(tr!(t, "suppliers-empty-body"))
                .into_any_element()
        } else {
            let selected = self
                .open
                .and_then(|id| suppliers.iter().position(|s| s.id == id));
            let ids: Vec<SupplierId> = suppliers.iter().map(|s| s.id).collect();
            let keys = ids.iter().map(|id| id.to_string().into()).collect();
            let titles = suppliers.iter().map(|s| s.name.clone().into()).collect();
            let page = cx.entity().downgrade();
            // Picked here: the list shows it already, so it only comes into view
            // with the least scroll.
            let open = std::rc::Rc::new(move |row: &usize, _: &mut Window, cx: &mut App| {
                if let Some(&id) = ids.get(*row) {
                    page.update(cx, |this, _| this.picked = Some(id)).ok();
                    navigate(Route::Suppliers(Some(id)), cx);
                }
            });
            let (select, enter) = (open.clone(), open);
            let (materials, page) = (self.materials.load().clone(), cx.entity().downgrade());
            let suppliers = std::rc::Rc::new(suppliers);
            RowList::keyed("suppliers-list", keys, titles, move |ix, _, cx| {
                supplier_row(&suppliers[ix], &materials, &page, cx)
            })
            .scroll(self.split.read(cx).scroll())
            .label(tr!(t, "nav-suppliers"))
            .selected(selected)
            .on_select(move |row, window, cx| select(row, window, cx))
            .on_open(move |row, window, cx| enter(row, window, cx))
            .into_any_element()
        };
        let page = cx.entity().downgrade();
        // What the list's state says goes in its foot, after the count.
        let parts = self
            .list
            .view("suppliers")
            .skeleton(|| skeleton_list(12, true, true))
            .on_retry(move |_, _, cx| {
                page.update(cx, |this, cx| this.load(cx)).ok();
            })
            .data(move |_| body)
            .render_parts(cx);
        // The list scrolls itself, filling the room.
        let list = div()
            .size_full()
            .overflow_hidden()
            .p(space::S4)
            .child(parts.body)
            .into_any_element();
        (list, parts.status)
    }

    /// The lead time and its edit popover: a stepper and Apply on one line.
    fn lead_time_row(&self, supplier: &Supplier, cx: &mut Context<'_, Self>) -> AnyElement {
        let f = Format::of(cx);
        let id = supplier.id;
        let days = i64::from(supplier.lead_time_days);
        let page = cx.entity().downgrade();
        let (shown, apply, cancel) = (page.clone(), page.clone(), page);
        let label = tr!(cx, "suppliers-lead-time");
        let change = PopoverButton::new("supplier-lead-time", tr!(cx, "suppliers-change"))
            .content(move |_, cx| {
                let draft = shown.upgrade().map_or(days, |p| p.read(cx).draft);
                let shown = shown.clone();
                Stepper::new("supplier-lead-stepper", draft)
                    .range(1, 60)
                    .label(tr!(cx, "suppliers-lead-time"))
                    .on_change(move |value, _, cx| {
                        shown
                            .update(cx, |p, cx| {
                                p.draft = *value;
                                cx.notify();
                            })
                            .ok();
                    })
            })
            .confirm(
                OverlayAction::new(tr!(cx, "suppliers-apply"), Emphasis::Primary).on_press(
                    move |window, cx| {
                        let Some(page) = apply.upgrade() else {
                            return;
                        };
                        let draft = page.read(cx).draft.clamp(1, 60) as u32;
                        let request = backend(cx).set_lead_time(id, draft);
                        window
                            .spawn(cx, async move |cx| {
                                let result = request.await;
                                cx.update(|window, cx| match result {
                                    Ok(_) => changed(cx),
                                    Err(error) => {
                                        Toast::new(error.message(Texts::of(cx))).show(window, cx)
                                    }
                                })
                                .ok();
                            })
                            .detach();
                    },
                ),
            )
            .on_cancel(move |_, cx| {
                cancel
                    .update(cx, |p, cx| {
                        p.draft = days;
                        cx.notify();
                    })
                    .ok();
            });
        let muted = tokens(cx).color.role.muted;
        div()
            .flex()
            .items_center()
            .gap(space::S12)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .type_body()
                    .text_color(muted)
                    .child(label),
            )
            .child(
                div()
                    .type_body()
                    .child(working_days(&f, supplier.lead_time_days).text),
            )
            .child(change)
            .into_any_element()
    }

    fn detail_pane(
        &mut self,
        id: SupplierId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let f = Format::of(cx);
        let t = Texts::of(cx);
        let supplier = self
            .list
            .data()
            .and_then(|rows| rows.iter().find(|s| s.id == id))
            .cloned();
        let name = supplier.as_ref().map_or_else(
            || tr!(t, "supplier-name", id = id.to_string()),
            |s| s.name.clone(),
        );
        let mut header = PaneHeader::new("supplier-pane", name);
        if let Some(supplier) = &supplier {
            if self.draft == 0 || self.name.as_ref().is_none_or(|(open, _, _)| *open != id) {
                self.draft = i64::from(supplier.lead_time_days);
            }
            let editor = self.name_editor(supplier, window, cx);
            let email = supplier.email.clone();
            let rename = editor.clone();
            header = header
                .title_editor(editor)
                .primary(
                    PaneAction::new(tr!(t, "suppliers-copy-email"), move |window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(email.clone()));
                        Toast::new(tr!(cx, "suppliers-email-copied")).show(window, cx);
                    })
                    .icon(Icon::Copy),
                )
                .action(PaneAction::new(
                    tr!(t, "suppliers-rename"),
                    move |window, cx| rename.update(cx, |e, cx| e.edit(window, cx)),
                ));
        }
        header = if self.detail_alone(cx) {
            header.on_back(|_, _, cx| navigate(Route::Suppliers(None), cx))
        } else {
            header.on_close(|_, _, cx| navigate(Route::Suppliers(None), cx))
        };
        let about = match &supplier {
            None => skeleton_facts(3).into_any_element(),
            Some(s) => div()
                .flex()
                .flex_col()
                .gap(space::S8)
                .child(facts(
                    [
                        Fact::new(tr!(t, "suppliers-contact"), s.contact.clone()),
                        Fact::new(tr!(t, "profile-email"), s.email.clone()),
                        Fact::new(tr!(t, "suppliers-town"), s.town.clone()),
                    ],
                    cx,
                ))
                .child(self.lead_time_row(s, cx))
                .into_any_element(),
        };
        let mut supplied: Vec<MaterialRow> = self
            .materials
            .data()
            .map(|all| {
                all.iter()
                    .filter(|m| m.material.supplier == id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        supplied.sort_by_key(|m| (!m.material.below_reorder(), m.material.name.clone()));
        let low = supplied
            .iter()
            .filter(|m| m.material.below_reorder())
            .count();
        let last = supplied.iter().map(|m| m.material.last_delivery).max();
        let page = cx.entity().downgrade();
        let count = self
            .materials
            .data()
            .map(|_| f.count(supplied.len()).text.into());
        let materials = self
            .materials
            .view("supplied")
            .skeleton(|| skeleton_list(4, true, false))
            .on_retry(move |_, _, cx| {
                page.update(cx, |this, cx| this.load_materials(cx)).ok();
            })
            .on_settings(open_settings)
            .data(|_| {
                let mut below = f.count(low);
                if low > 0 {
                    below.tone = Tone::Warn;
                }
                div()
                    .flex()
                    .flex_col()
                    .child(DataRow::new(tr!(t, "suppliers-below-reorder"), below))
                    .child(DataRow::new(
                        tr!(t, "suppliers-last-delivery"),
                        last.map_or_else(
                            || f.missing(&Missing::NoneYet),
                            |at| f.age(&local(&at)).text,
                        ),
                    ))
                    // The rows' own inset in the pane's padding: their names line
                    // up with the facts above.
                    .child(
                        div().mx(-space::S12).child(
                            RowList::new(
                                "supplied-list",
                                supplied
                                    .iter()
                                    .map(|m| {
                                        let m = &m.material;
                                        let mut stock = m.unit.quantity(&f, m.stock);
                                        if m.below_reorder() {
                                            stock.tone = Tone::Warn;
                                        }
                                        ListRow::new(("supplied", m.id as usize), m.name.clone())
                                            .detail(m.category.name(t))
                                            .value(stock)
                                            .sub_value(tr!(
                                                t,
                                                "materials-reorder-at",
                                                quantity = m.unit.quantity(&f, m.reorder_level)
                                            ))
                                            .chevron(true)
                                    })
                                    .collect(),
                            )
                            .label(tr!(t, "nav-materials"))
                            .on_open({
                                let ids: Vec<u32> =
                                    supplied.iter().map(|m| m.material.id).collect();
                                move |row: &usize, _, cx| {
                                    if let Some(&id) = ids.get(*row) {
                                        open_material(id, cx);
                                    }
                                }
                            }),
                        ),
                    )
            })
            .render_parts(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                scroll_area("supplier-detail").child(
                    div()
                        .p(tokens(cx).metrics.padding)
                        .flex()
                        .flex_col()
                        .child(about)
                        .child(
                            section(
                                section_header(tr!(t, "nav-materials"), count, cx)
                                    .children(materials.status),
                                cx,
                            )
                            .child(materials.body),
                        ),
                ),
            )
            .into_any_element()
    }
}

impl Render for SuppliersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.reword(window, cx);
        let search = self.search_bar(window, cx);
        let t = Texts::of(cx);
        if let Shown::Failed(problem) = self.list.shown(cx) {
            let page = cx.entity().downgrade();
            return div()
                .size_full()
                .child(
                    FailedPage::new("suppliers-failed", tr!(t, "nav-suppliers"), problem.clone())
                        .on_retry(move |_, _, cx| {
                            page.update(cx, |this, cx| this.load(cx)).ok();
                        })
                        .on_settings(open_settings),
                )
                .into_any_element();
        }
        let (list, status) = self.list_pane(&search, cx);
        let foot = ListFoot::new(search.read(cx).result_count(cx)).status(status);
        let detail = self.open.map(|id| self.detail_pane(id, window, cx));
        let page = div().size_full().child(
            ListPage::new("suppliers-split", list)
                .search(search.clone())
                .foot(foot)
                .detail(&self.split, detail),
        );
        SearchBar::scope(&search, page).into_any_element()
    }
}

/// A supplier's row: who they are, and what they supply where that loaded.
fn supplier_row(
    supplier: &Supplier,
    materials: &Load<Vec<MaterialRow>>,
    page: &WeakEntity<SuppliersPage>,
    cx: &App,
) -> ListRow {
    let f = &Format::of(cx);
    let muted = tokens(cx).color.role.muted;
    let row = ListRow::new(("supplier", supplier.id as usize), supplier.name.clone())
        .leading(icon(Icon::Company).color(muted))
        .detail(supplier.town.clone());
    let supplied = |row: ListRow, materials: &[MaterialRow]| {
        let mine = materials
            .iter()
            .filter(|m| m.material.supplier == supplier.id);
        let low = mine.clone().filter(|m| m.material.below_reorder()).count();
        let row = row.value(count_of(
            f,
            mine.count(),
            tr!(f, "noun-material"),
            tr!(f, "noun-materials"),
        ));
        if low > 0 {
            let mut low = Formatted::from(tr!(f, "suppliers-low", count = low));
            low.tone = Tone::Warn;
            row.sub_value(low)
        } else {
            row
        }
    };
    match materials {
        Load::Ready(data) | Load::Refreshing(data) => supplied(row, data),
        Load::RefreshFailed(data, problem, since) => {
            supplied(row, data).refresh_failed(problem, *since)
        }
        Load::Failed(problem) => {
            let page = page.clone();
            row.failed(problem, move |_, _, cx| {
                page.update(cx, |this, cx| this.load_materials(cx)).ok();
            })
        }
        Load::Loading => row,
    }
}
