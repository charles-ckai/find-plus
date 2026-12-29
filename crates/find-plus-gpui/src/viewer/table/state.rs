use std::cell::RefCell;
use std::collections::BTreeMap;

use find_plus_core::{DocumentId, DocumentPage, TableSelection};
use gpui_kit::{Context, IntoElement, Render, Window};

use super::geometry::{
    TableHit, TableHitGrid, TableSelectionAnchor, clamp_table_column_width, clamp_table_row_height,
    expand_table_selection_for_merges, table_hit_grid,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableResizeAxis {
    Column,
    Row,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TableResizeOrigin {
    page_number: u32,
    axis: TableResizeAxis,
    index: u32,
    start_position: f32,
    start_size: f32,
}

impl TableResizeOrigin {
    pub(crate) const fn new(
        page_number: u32,
        axis: TableResizeAxis,
        index: u32,
        start_position: f32,
        start_size: f32,
    ) -> Self {
        Self {
            page_number,
            axis,
            index,
            start_position,
            start_size,
        }
    }

    pub(crate) const fn page_number(self) -> u32 {
        self.page_number
    }

    pub(crate) const fn axis(self) -> TableResizeAxis {
        self.axis
    }

    pub(crate) const fn index(self) -> u32 {
        self.index
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TableResizeDrag {
    document_id: DocumentId,
    page_number: u32,
    axis: TableResizeAxis,
    index: u32,
}

impl TableResizeDrag {
    pub(crate) fn new(
        document_id: DocumentId,
        page_number: u32,
        axis: TableResizeAxis,
        index: u32,
    ) -> Self {
        Self {
            document_id,
            page_number,
            axis,
            index,
        }
    }

    pub(crate) fn document_id(&self) -> &DocumentId {
        &self.document_id
    }

    pub(crate) const fn axis(&self) -> TableResizeAxis {
        self.axis
    }
}

impl Render for TableResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::Empty
    }
}

#[derive(Clone, Default)]
pub(crate) struct TableSession {
    selection: Option<TableSelection>,
    anchor: Option<TableSelectionAnchor>,
    dragging: bool,
    column_widths: BTreeMap<(u32, u32), f32>,
    row_heights: BTreeMap<(u32, u32), f32>,
    layout_revision: u64,
    geometry_cache: RefCell<Option<(u32, u64, TableHitGrid)>>,
    resize_origin: Option<TableResizeOrigin>,
}

impl TableSession {
    pub(crate) fn selection(&self) -> Option<TableSelection> {
        self.selection
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub(crate) fn column_widths(&self) -> &BTreeMap<(u32, u32), f32> {
        &self.column_widths
    }

    pub(crate) fn row_heights(&self) -> &BTreeMap<(u32, u32), f32> {
        &self.row_heights
    }

    pub(crate) fn resize_origin(&self) -> Option<TableResizeOrigin> {
        self.resize_origin
    }

    pub(crate) fn geometry(&self, page: Option<&DocumentPage>) -> Option<TableHitGrid> {
        let page = page?;
        let revision = self.layout_revision;
        if let Some((cached_page, cached_revision, geometry)) =
            self.geometry_cache.borrow().as_ref()
            && (*cached_page, *cached_revision) == (page.page_number, revision)
        {
            return Some(geometry.clone());
        }

        let geometry = table_hit_grid(Some(page), &self.column_widths, &self.row_heights)?;
        *self.geometry_cache.borrow_mut() = Some((page.page_number, revision, geometry.clone()));
        Some(geometry)
    }

    pub(crate) fn prime_geometry(&mut self, page_number: u32, geometry: TableHitGrid) {
        self.geometry_cache = RefCell::new(Some((page_number, self.layout_revision, geometry)));
    }

    pub(crate) fn select_all(&mut self, selection: Option<TableSelection>) {
        self.selection = selection;
        self.anchor = selection.map(|_| TableSelectionAnchor::All);
    }

    pub(crate) fn begin_resize(&mut self, origin: TableResizeOrigin) {
        self.dragging = false;
        self.resize_origin = Some(origin);
    }

    pub(crate) fn update_resize(&mut self, drag: &TableResizeDrag, current: f32) -> bool {
        let Some(origin) = self.resize_origin else {
            return false;
        };
        if origin.page_number != drag.page_number
            || origin.axis != drag.axis
            || origin.index != drag.index
        {
            return false;
        }
        let size = match drag.axis {
            TableResizeAxis::Column => {
                clamp_table_column_width(origin.start_size + current - origin.start_position)
            }
            TableResizeAxis::Row => {
                clamp_table_row_height(origin.start_size + current - origin.start_position)
            }
        };
        let key = (drag.page_number, drag.index);
        let sizes = match drag.axis {
            TableResizeAxis::Column => &mut self.column_widths,
            TableResizeAxis::Row => &mut self.row_heights,
        };
        let changed = sizes.get(&key).copied() != Some(size);
        sizes.insert(key, size);
        if changed {
            self.invalidate_geometry();
        }
        changed
    }

    pub(crate) fn finish_resize(&mut self) -> bool {
        self.resize_origin.take().is_some()
    }

    pub(crate) fn pointer_down(
        &mut self,
        geometry: &TableHitGrid,
        hit: TableHit,
        additive: bool,
        page: Option<&DocumentPage>,
    ) {
        let selection = (if additive {
            if let Some(anchor) = self.anchor {
                geometry.extend_selection(anchor, hit)
            } else {
                self.anchor = Some(hit.into());
                geometry.select_hit(hit)
            }
        } else {
            self.anchor = Some(hit.into());
            geometry.select_hit(hit)
        })
        .map(|selection| expand_table_selection_for_merges(page, selection));
        self.selection = selection;
        self.dragging = true;
    }

    pub(crate) fn extend_pointer_selection(
        &mut self,
        geometry: &TableHitGrid,
        hit: TableHit,
        page: Option<&DocumentPage>,
    ) -> bool {
        if !self.dragging {
            return false;
        }
        let Some(anchor) = self.anchor else {
            return false;
        };
        let Some(selection) = geometry
            .extend_selection(anchor, hit)
            .map(|selection| expand_table_selection_for_merges(page, selection))
        else {
            return false;
        };
        self.selection = Some(selection);
        true
    }

    pub(crate) fn finish_pointer_selection(&mut self) {
        self.dragging = false;
    }

    pub(crate) fn clear_interaction(&mut self) {
        self.selection = None;
        self.anchor = None;
        self.dragging = false;
        self.resize_origin = None;
    }

    pub(crate) fn reset_for_loaded_document(&mut self) {
        self.clear_interaction();
        self.invalidate_geometry();
    }

    fn invalidate_geometry(&mut self) {
        self.layout_revision = self.layout_revision.wrapping_add(1);
        self.geometry_cache.get_mut().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use find_plus_core::{
        DocumentPage, PageSource, TableCell, TableCellKind, TableCellStyle, TableColumn, TablePage,
        TableRow,
    };

    fn page(width: f32, height: f32, table: Option<TablePage>) -> DocumentPage {
        DocumentPage {
            page_number: 1,
            width,
            height,
            text: String::new(),
            source: PageSource::Converted,
            table,
        }
    }

    #[test]
    fn selecting_all_and_clearing_interaction_drops_selection_state() {
        let mut session = TableSession::default();
        let selection = TableSelection::between(0, 0, 2, 3);

        session.select_all(Some(selection));
        assert_eq!(session.selection(), Some(selection));

        session.clear_interaction();
        assert_eq!(session.selection(), None);
        assert!(!session.is_dragging());
        assert_eq!(session.resize_origin(), None);
    }

    #[test]
    fn pointer_selection_tracks_drag_endpoints() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 80.0), TableColumn::new(1, 80.0)])
            .with_rows(vec![TableRow::new(0, 24.0), TableRow::new(1, 24.0)])
            .with_cells(Vec::new());
        let document_page = page(1200.0, 800.0, Some(table));
        let geometry = TableSession::default()
            .geometry(Some(&document_page))
            .expect("table geometry");
        let mut session = TableSession::default();

        session.pointer_down(
            &geometry,
            TableHit::Cell { row: 0, column: 0 },
            false,
            Some(&document_page),
        );
        assert_eq!(
            session.selection(),
            Some(TableSelection::between(0, 0, 0, 0))
        );
        assert!(session.is_dragging());

        assert!(session.extend_pointer_selection(
            &geometry,
            TableHit::Cell { row: 1, column: 1 },
            Some(&document_page),
        ));
        assert_eq!(
            session.selection(),
            Some(TableSelection::between(0, 0, 1, 1))
        );

        session.finish_pointer_selection();
        assert!(!session.is_dragging());
    }

    #[test]
    fn resizing_updates_dimensions_and_invalidates_cached_geometry() {
        let table = TablePage::new("Sheet")
            .with_columns(vec![TableColumn::new(0, 80.0)])
            .with_rows(vec![TableRow::new(0, 24.0)])
            .with_cells(vec![TableCell::new(
                0,
                0,
                "needle",
                TableCellKind::Text,
                TableCellStyle::default(),
            )]);
        let document_page = page(1200.0, 800.0, Some(table));
        let mut session = TableSession::default();

        let initial = session
            .geometry(Some(&document_page))
            .expect("initial geometry");
        assert!(initial.column_width_at(0).is_some());

        session.begin_resize(TableResizeOrigin::new(
            1,
            TableResizeAxis::Column,
            0,
            100.0,
            80.0,
        ));
        let drag =
            TableResizeDrag::new(DocumentId::new("table-test"), 1, TableResizeAxis::Column, 0);
        assert!(session.update_resize(&drag, 140.0));
        assert!(session.finish_resize());
        assert!(!session.finish_resize());

        let resized = session
            .geometry(Some(&document_page))
            .expect("resized geometry");
        assert!((resized.column_width_at(0).expect("column") - 120.0).abs() < 0.01);
    }
}
