#![cfg(feature = "test-support")]

use std::path::Path;
use std::time::Duration;

use find_plus_gpui::{Workspace, actions::register_keybindings};
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Bounds, ScrollDelta, TestAppContext, WindowBounds, WindowOptions, point, px,
    size,
};
use tempfile::tempdir;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn stored_zip(entries: &[(&str, String)]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut central = Vec::new();
    for (name, content) in entries {
        let offset = u32::try_from(output.len()).expect("zip offset");
        let name_bytes = name.as_bytes();
        let data = content.as_bytes();
        let crc = crc32(data);
        let name_len = u16::try_from(name_bytes.len()).expect("zip name length");
        let data_len = u32::try_from(data.len()).expect("zip data length");

        output.extend_from_slice(&0x0403_4B50_u32.to_le_bytes());
        output.extend_from_slice(&20_u16.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(&crc.to_le_bytes());
        output.extend_from_slice(&data_len.to_le_bytes());
        output.extend_from_slice(&data_len.to_le_bytes());
        output.extend_from_slice(&name_len.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
        output.extend_from_slice(name_bytes);
        output.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4B50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let central_offset = u32::try_from(output.len()).expect("central directory offset");
    let central_size = u32::try_from(central.len()).expect("central directory size");
    let entry_count = u16::try_from(entries.len()).expect("zip entry count");
    output.extend_from_slice(&central);
    output.extend_from_slice(&0x0605_4B50_u32.to_le_bytes());
    output.extend_from_slice(&0_u16.to_le_bytes());
    output.extend_from_slice(&0_u16.to_le_bytes());
    output.extend_from_slice(&entry_count.to_le_bytes());
    output.extend_from_slice(&entry_count.to_le_bytes());
    output.extend_from_slice(&central_size.to_le_bytes());
    output.extend_from_slice(&central_offset.to_le_bytes());
    output.extend_from_slice(&0_u16.to_le_bytes());
    output
}

fn column_name(mut column: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(
            0,
            char::from(b'A' + u8::try_from(column % 26).expect("column digit")),
        );
        if column < 26 {
            return name;
        }
        column = column / 26 - 1;
    }
}

fn write_large_workbook(path: &Path) {
    let mut rows = String::new();
    for row in 0..60 {
        rows.push_str(&format!("<row r=\"{}\">", row + 1));
        for column in 0..24 {
            let text = match (row, column) {
                (0, 0) => "UNIQUEMARK early".to_owned(),
                (1, 0) => "wrapped line 1\nwrapped line 2\nwrapped line 3".to_owned(),
                (45, 20) => "UNIQUEMARK late target".to_owned(),
                _ => format!("R{}C{}", row + 1, column + 1),
            };
            rows.push_str(&format!(
                "<c r=\"{}{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                column_name(column),
                row + 1,
                text
            ));
        }
        rows.push_str("</row>");
    }
    let sheet = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<dimension ref=\"A1:X60\"/>\
<cols><col min=\"1\" max=\"24\" width=\"10\" customWidth=\"1\"/></cols>\
<sheetData>{rows}</sheetData></worksheet>"
    );
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
</Types>"
        .to_owned();
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>"
        .to_owned();
    let workbook = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
</workbook>"
        .to_owned();
    let workbook_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
</Relationships>"
        .to_owned();
    let entries = [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", workbook_rels),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    std::fs::write(path, stored_zip(&entries)).expect("write workbook");
}

#[gpui_kit::test]
async fn search_result_reveals_far_table_cell_and_table_scrolls_both_axes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let workspace_directory = tempdir().expect("workspace");
    write_large_workbook(&workspace_directory.path().join("workbook.xlsx"));

    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(1200.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open window")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("UNIQUEMARK", cx);
        window.press("enter", cx);
    })
    .expect("search workbook");

    // Row 45 starts at line 48 because row 1 contains two embedded newlines.
    cx.wait_for(handle, Duration::from_secs(10), |window, _| {
        window
            .try_find("result-match-workbook.xlsx-office-1-1")
            .is_some()
            && window
                .try_find("result-match-workbook.xlsx-office-1-48")
                .is_some()
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.double_click("result-match-workbook.xlsx-office-1-48", cx);
        window.render_frame(cx);
    })
    .expect("open spreadsheet search result");
    cx.wait_for(handle, Duration::from_secs(10), |window, _| {
        window
            .try_find("table-cell-workbook.xlsx-45-20")
            .is_some_and(|cell| {
                let area = window.find("table-scroll-area-workbook.xlsx-1").bounds();
                let bounds = cell.bounds();
                bounds.left() >= area.left()
                    && bounds.right() <= area.right()
                    && bounds.top() >= area.top()
                    && bounds.bottom() <= area.bottom()
            })
    })
    .await;

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let area = window.find("table-scroll-area-workbook.xlsx-1").bounds();
        let target = window.find("table-cell-workbook.xlsx-45-20").bounds();
        let origin = window.find("table-cell-workbook.xlsx-0-0").bounds();
        assert!(
            origin.right() <= area.left() && origin.bottom() <= area.top(),
            "revealing the late repeated match should scroll away from the first match: origin={origin:?}, area={area:?}"
        );

        window.scroll(
            "table-scroll-area-workbook.xlsx-1",
            ScrollDelta::Pixels(point(px(140.), px(0.))),
            cx,
        );
        window.render_frame(cx);
        let after_horizontal = window.find("table-cell-workbook.xlsx-45-20").bounds();
        assert!(
            after_horizontal.left() > target.left() + px(40.),
            "horizontal wheel scroll should move table content right: before={target:?}, after={after_horizontal:?}"
        );

        window.scroll(
            "table-scroll-area-workbook.xlsx-1",
            ScrollDelta::Pixels(point(px(0.), px(140.))),
            cx,
        );
        window.render_frame(cx);
        let after_vertical = window.find("table-cell-workbook.xlsx-45-20").bounds();
        assert!(
            after_vertical.top() > after_horizontal.top() + px(40.),
            "vertical wheel scroll should move table content down: before={after_horizontal:?}, after={after_vertical:?}"
        );
    })
    .expect("verify table scrolling behavior");
}
