#![cfg(feature = "test-support")]

//! Real offscreen screenshots for the end-to-end UI test suite.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use find_plus_core::{QueryMedia, ThemePreference};
use find_plus_gpui::{Workspace, actions::register_keybindings};
use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Bounds, Entity, HeadlessAppContext, MouseButton, ScrollDelta, WindowBounds,
    WindowOptions, assets::Assets, point, px, size,
};
use tempfile::TempDir;

const WINDOW_WIDTH: f32 = 1440.;
const WINDOW_HEIGHT: f32 = 900.;

fn screenshot_context() -> HeadlessAppContext {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(Assets),
        gpui_kit::platform::current_headless_renderer,
    );
    let font_path = std::env::var_os("FIND_PLUS_OFFICE_FONT")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../runtime/linux-x64/fonts/NotoSansSC-Regular.otf");
            path.is_file().then_some(path)
        });
    if let Some(font_path) = font_path {
        let bytes = std::fs::read(font_path).expect("read screenshot CJK font");
        cx.text_system()
            .add_fonts(vec![Cow::Owned(bytes)])
            .expect("register screenshot CJK font");
    }
    cx.update(|cx| {
        gpui_kit::init(cx);
        register_keybindings(cx);
    });
    cx.allow_parking();
    cx
}

fn open_workspace(cx: &mut HeadlessAppContext) -> (gpui_kit::AnyWindowHandle, Entity<Workspace>) {
    let (handle, workspace) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
                ))),
                focus: false,
                show: false,
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Workspace::new(window, cx)),
        )
        .expect("open headless workspace")
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_theme_preference_for_test(ThemePreference::Dark, cx);
        });
    });
    (handle, workspace)
}

fn screenshot_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../screenshots/final-v2")
        .canonicalize()
        .unwrap_or_else(|_| {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../screenshots/final-v2");
            std::fs::create_dir_all(&path).expect("create screenshot directory");
            path
        })
}

fn capture(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, name: &str) -> PathBuf {
    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .expect("render frame");
        cx.run_until_parked();
    }
    let image = cx
        .capture_screenshot(handle)
        .expect("capture headless screenshot");
    assert!(image.width() > 0 && image.height() > 0);
    let path = screenshot_directory().join(name);
    image.save(&path).expect("save screenshot");
    eprintln!("SCREENSHOT {}", path.display());
    path
}

fn settle(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, duration: Duration) {
    let started = Instant::now();
    while started.elapsed() < duration {
        std::thread::sleep(Duration::from_millis(50));
        cx.advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .expect("settle rendered frame");
    }
}

fn wait_until(
    cx: &mut HeadlessAppContext,
    handle: gpui_kit::AnyWindowHandle,
    timeout: Duration,
    mut predicate: impl FnMut(&gpui_kit::Window) -> bool,
) {
    let started = Instant::now();
    loop {
        cx.run_until_parked();
        let (ready, summary) = cx
            .update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let summary = window
                    .try_find("search-summary")
                    .and_then(|element| element.label().map(str::to_owned))
                    .unwrap_or_else(|| "<no search summary>".to_owned());
                (predicate(window), summary)
            })
            .expect("inspect waiting workspace");
        if ready {
            return;
        }
        if started.elapsed() >= timeout {
            let diagnostic = capture(cx, handle, "diagnostic-timeout.png");
            panic!(
                "timed out after {timeout:?} waiting for UI state; summary={summary:?}; screenshot={}",
                diagnostic.display()
            );
        }
        cx.advance_clock(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn write_syntax_fixture(root: &Path) {
    std::fs::write(
        root.join("sample.rs"),
        r#"//! Syntax sample
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub path: String,
    pub line: usize,
}

pub fn locate(query: &str, hits: &[SearchHit]) -> Option<SearchHit> {
    let normalized = query.trim().to_ascii_lowercase();
    hits.iter()
        .find(|hit| hit.path.to_ascii_lowercase().contains(&normalized))
        .cloned()
}

fn main() {
    let mut paths = HashMap::new();
    paths.insert("src/main.rs", 42usize);
    println!("{:?}", locate("main", &[]));
}
"#,
    )
    .expect("write rust sample");
    std::fs::write(
        root.join("sample.md"),
        r#"# find+ 设计说明

## 搜索体验

- **快速**打开匹配结果
- 自动定位到命中行
- 使用 `current_match` 高亮关键字

> 所有内容都在本地索引，不上传查询正文。

| 能力 | 状态 |
| --- | --- |
| PDF | 已支持 |
| Office | 已支持 |
| OCR | 已支持 |

[返回目录](#find-设计说明)
"#,
    )
    .expect("write markdown sample");
    std::fs::write(
        root.join("sample.coffee"),
        r#"class SearchWorkspace
  constructor: (@root, @options = {}) ->
    @query = ""
    @results = []

  search: (query) =>
    @query = query.trim()
    return [] unless @query.length > 0
    @results = (item for item in @load() when item.text.includes(@query))
    @results

workspace = new SearchWorkspace "/tmp/find-plus"
workspace.search "needle"
"#,
    )
    .expect("write coffee sample");
    std::fs::write(
        root.join("sample.asm"),
        r#"; x86-64 assembly sample
section .data
message db "find+ keyword", 0

section .text
global _start

_start:
    mov rax, 1
    mov rdi, 1
    lea rsi, [rel message]
    mov rdx, 14
    syscall

    mov rax, 60
    xor rdi, rdi
    syscall
"#,
    )
    .expect("write assembly sample");
    std::fs::write(
        root.join("sample.lisp"),
        r#"; Common Lisp search example
(defun find-hits (query files)
  (let ((needle (string-downcase query))
        (hits '()))
    (dolist (file files hits)
      (with-open-file (stream file :direction :input)
        (loop for line = (read-line stream nil)
              for number from 1
              while line
              when (search needle (string-downcase line))
                do (push (list file number line) hits))))))

(format t "~S~%" (find-hits "needle" '("notes.txt")))
"#,
    )
    .expect("write lisp sample");
    std::fs::write(
        root.join("sample.json"),
        r#"{
  "name": "find-plus",
  "version": "1.0.0",
  "local": true,
  "capabilities": ["text", "pdf", "office", "ocr", "media"],
  "engine": {
    "index": "tantivy",
    "ui": "gpui"
  }
}
"#,
    )
    .expect("write json sample");
    std::fs::write(
        root.join("sample.toml"),
        r#"[workspace]
name = "find-plus"
edition = "2024"

[search]
local_first = true
persist_index = true
extensions = ["rs", "pdf", "docx", "pptx", "mp4"]

[player]
audio_sink = "pulse"
video_fps = 15
"#,
    )
    .expect("write toml sample");
    std::fs::write(
        root.join("sample.sln"),
        r#"Microsoft Visual Studio Solution File, Format Version 12.00
# Visual Studio Version 17
VisualStudioVersion = 17.0.31903.59
MinimumVisualStudioVersion = 10.0.40219.1
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "FindPlus", "src\FindPlus.csproj", "{A1B2C3D4}"
EndProject
Global
    GlobalSection(SolutionConfigurationPlatforms) = preSolution
        Debug|Any CPU = Debug|Any CPU
        Release|Any CPU = Release|Any CPU
    EndGlobalSection
EndGlobal
"#,
    )
    .expect("write solution sample");
    std::fs::write(
        root.join("sample.vbproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>WinExe</OutputType>
    <TargetFramework>net10.0</TargetFramework>
    <UseWindowsForms>true</UseWindowsForms>
    <RootNamespace>FindPlus</RootNamespace>
  </PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Gpui" Version="0.12.0" />
    <Compile Update="Workspace.vb" />
  </ItemGroup>
</Project>
"#,
    )
    .expect("write vbproj sample");
}

fn syntax_fixture() -> TempDir {
    let directory = tempfile::tempdir().expect("syntax workspace");
    write_syntax_fixture(directory.path());
    directory
}

fn open_explorer(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-explorer", cx);
        window.render_frame(cx);
    })
    .expect("open explorer");
}

fn open_explorer_file(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, name: &str) {
    let explorer_id = format!("explorer-{name}");
    let wait_id = explorer_id.clone();
    wait_until(cx, handle, Duration::from_secs(5), move |window| {
        window.try_find(wait_id.clone()).is_some()
    });
    cx.update_window(handle, move |_, window, cx| {
        window.click(explorer_id, cx);
        window.render_frame(cx);
        assert!(window.try_find(format!("document-tab-{name}")).is_some());
    })
    .expect("open explorer file");
    let tab_id = format!("document-tab-{name}");
    let loading_id = format!("document-loading-{name}");
    wait_until(cx, handle, Duration::from_secs(20), move |window| {
        window.try_find(tab_id.clone()).is_some() && window.try_find(loading_id.clone()).is_none()
    });
}

fn runtime_tool(variable: &str, fallback: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| fallback.to_owned())
}

fn run_tool(command: &mut std::process::Command, action: &str) {
    let output = command.output().unwrap_or_else(|error| {
        panic!("could not {action}: {error}");
    });
    assert!(
        output.status.success(),
        "{action} failed with {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_minimal_text_pdf(path: &Path, text: &str) {
    let stream = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref_offset = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    bytes.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).expect("write PDF");
}

fn write_jpeg_pdf(path: &Path, jpeg_path: &Path) {
    let jpeg = std::fs::read(jpeg_path).expect("read JPEG page");
    let (width, height) = image::image_dimensions(jpeg_path).expect("JPEG dimensions");
    let content = format!("q {width} 0 0 {height} 0 0 cm /Im0 Do Q");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        ),
        format!(
            "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpeg.len()
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\n", index + 1).as_bytes());
        if index == 3 {
            bytes.extend_from_slice(&jpeg);
            bytes.extend_from_slice(b"\nendstream\nendobj\n");
        } else {
            bytes.extend_from_slice(b"endobj\n");
        }
    }
    let xref_offset = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    bytes.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).expect("write image PDF");
}

fn generate_document_fixtures(root: &Path) {
    write_minimal_text_pdf(&root.join("text-layer.pdf"), "TEXTPDFNEEDLE local PDF text");

    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(fixtures.join("word-source.docx"), root.join("word.docx"))
        .expect("copy Word fixture");
    std::fs::copy(fixtures.join("slides.pptx"), root.join("deck.pptx"))
        .expect("copy presentation fixture");
}

fn generate_ocr_image(root: &Path, file_name: &str, text: &str) -> PathBuf {
    let ffmpeg = runtime_tool("FIND_PLUS_FFMPEG", "ffmpeg");
    let runtime = PathBuf::from(
        std::env::var("FIND_PLUS_RUNTIME_DIR").expect("source runtime/linux-x64/env.sh first"),
    );
    let font = runtime.join("fonts/NotoSansSC-Regular.otf");
    let image = root.join(file_name);
    run_tool(
        std::process::Command::new(ffmpeg)
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("color=c=0xEAF2FF:s=1400x500")
            .arg("-vf")
            .arg(format!(
                "drawtext=fontfile='{}':text='{text}':fontcolor=black:fontsize=76:x=70:y=190",
                font.display(),
            ))
            .arg("-frames:v")
            .arg("1")
            .arg(&image),
        "draw OCR fixture",
    );
    image
}

fn generate_media_fixtures(root: &Path) -> (PathBuf, PathBuf) {
    let ffmpeg = runtime_tool("FIND_PLUS_FFMPEG", "ffmpeg");
    let audio = root.join("audio.wav");
    run_tool(
        std::process::Command::new(&ffmpeg)
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("sine=frequency=440:duration=12")
            .arg("-c:a")
            .arg("pcm_s16le")
            .arg(&audio),
        "generate audio fixture",
    );
    std::fs::write(
        root.join("audio.srt"),
        "1\n00:00:05,000 --> 00:00:07,500\nAUDIONEEDLE spoken local content\n",
    )
    .expect("write audio sidecar");

    let video = root.join("video.mp4");
    run_tool(
        std::process::Command::new(ffmpeg)
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("testsrc2=size=640x360:rate=15:duration=12")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("sine=frequency=660:duration=12")
            .arg("-c:v")
            .arg("mpeg4")
            .arg("-q:v")
            .arg("4")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg("-c:a")
            .arg("aac")
            .arg("-shortest")
            .arg(&video),
        "generate video fixture",
    );
    std::fs::write(
        root.join("video.srt"),
        "1\n00:00:05,000 --> 00:00:07,500\nVIDEONEEDLE video subtitle\n",
    )
    .expect("write video sidecar");
    (audio, video)
}

fn write_sine_wav(path: &Path, frequency: f32) {
    let sample_rate = 8_000_u32;
    let sample_count = sample_rate * 2;
    let data_size = sample_count * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    for index in 0..sample_count {
        let time = index as f32 / sample_rate as f32;
        let sample = ((time * frequency * std::f32::consts::TAU).sin() * 16_000.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes).expect("write sine WAV");
}

fn write_image_formats(root: &Path) {
    let image = image::RgbImage::from_fn(640, 360, |x, y| {
        let r = ((x * 255) / 639) as u8;
        let g = ((y * 255) / 359) as u8;
        let b = ((x + y) % 256) as u8;
        image::Rgb([r, g, b])
    });
    for name in [
        "photo.png",
        "photo.jpg",
        "photo.bmp",
        "photo.gif",
        "photo.tiff",
    ] {
        image.save(root.join(name)).expect("save standard image");
    }

    let png = root.join("photo.png");
    run_tool(
        std::process::Command::new(runtime_tool("FIND_PLUS_FFMPEG", "ffmpeg"))
            .arg("-y")
            .arg("-i")
            .arg(&png)
            .arg("-frames:v")
            .arg("1")
            .arg(root.join("photo.webp")),
        "generate WebP fixture",
    );

    let icon = image::RgbaImage::from_fn(64, 64, |x, y| {
        let r = ((x * 255) / 63) as u8;
        let g = ((y * 255) / 63) as u8;
        image::Rgba([r, g, 230, 255])
    });
    image::save_buffer_with_format(
        root.join("photo.ico"),
        icon.as_raw(),
        icon.width(),
        icon.height(),
        image::ColorType::Rgba8,
        image::ImageFormat::Ico,
    )
    .expect("write ICO image");
    image::open(root.join("photo.ico")).expect("decode generated ICO image");

    std::fs::write(
        root.join("photo.ppm"),
        "P3\n4 3\n255\n255 0 0  0 255 0  0 0 255  255 255 0\n255 0 255  0 255 255  32 32 32  255 255 255\n0 0 0  64 64 64  128 128 128  192 192 192\n",
    )
    .expect("write PNM image");
    std::fs::write(
        root.join("diagram.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540" viewBox="0 0 960 540">
  <rect width="960" height="540" fill="#0d1117"/>
  <rect x="70" y="70" width="820" height="400" rx="28" fill="#161b22" stroke="#58a6ff" stroke-width="4"/>
  <text x="120" y="190" fill="#58a6ff" font-family="Noto Sans SC" font-size="52">find+ image preview</text>
  <text x="120" y="280" fill="#c9d1d9" font-family="Noto Sans SC" font-size="34">SVG renders directly in GPUI</text>
  <text x="120" y="360" fill="#3fb950" font-family="DejaVu Sans Mono" font-size="30">PNG JPEG WEBP BMP GIF TIFF ICO PNM</text>
</svg>
"##,
    )
    .expect("write SVG image");
}

fn open_search_result(
    cx: &mut HeadlessAppContext,
    handle: gpui_kit::AnyWindowHandle,
    query: &str,
    result_id: &str,
    tab_id: &str,
) {
    let query = query.to_owned();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.press("secondary-a", cx);
        window.input(&query, cx);
        window.press("enter", cx);
    })
    .expect("start fixture search");
    let result_id = result_id.to_owned();
    let result_for_wait = result_id.clone();
    let document_marker = tab_id
        .strip_prefix("document-tab-")
        .unwrap_or(tab_id)
        .to_owned();
    let result_prefix = format!("result-match-{document_marker}-");
    let result_prefix_for_wait = result_prefix.clone();
    wait_until(cx, handle, Duration::from_secs(30), move |window| {
        window.try_find(result_for_wait.clone()).is_some()
            || observed_id_containing(window, &result_prefix_for_wait).is_some()
    });
    let actual_result_id = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            if window.try_find(result_id.clone()).is_some() {
                Some(result_id.clone())
            } else {
                observed_id_containing(window, &result_prefix)
            }
        })
        .expect("resolve result element id")
        .expect("search result id should exist");
    let tab_id = tab_id.to_owned();
    cx.update_window(handle, |_, window, cx| {
        window.double_click(actual_result_id, cx);
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.find(tab_id).visible());
    })
    .expect("open fixture result");
}

fn observed_id_containing(window: &gpui_kit::Window, marker: &str) -> Option<String> {
    for element in window.elements() {
        let debug = format!("{:?}", element.path());
        let Some(start) = debug.find(marker) else {
            continue;
        };
        let remainder = &debug[start..];
        let end = remainder.find('"')?;
        return Some(remainder[..end].to_owned());
    }
    None
}

#[test]
fn titlebar_controls_and_sidebar_collapse_are_visible() {
    let mut cx = screenshot_context();
    let (handle, _workspace) = open_workspace(&mut cx);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("sidebar-panel").visible());
        assert!(window.find("main-content").visible());
        assert!(window.try_find("activity-search").is_some());
        assert!(window.try_find("activity-explorer").is_some());
        assert!(window.try_find("activity-settings").is_some());
        #[cfg(not(target_os = "macos"))]
        {
            let minimize = window.find("window-minimize");
            let maximize = window.find("window-maximize");
            let close = window.find("window-close");
            assert!(minimize.visible());
            assert!(maximize.visible());
            assert!(close.visible());
            assert!(minimize.bounds().top() < px(40.));
            assert!(maximize.bounds().top() < px(40.));
            assert!(close.bounds().top() < px(40.));
            assert!(close.bounds().right() > px(WINDOW_WIDTH - 48.));
        }
        #[cfg(target_os = "macos")]
        assert!(window.try_find("custom-title-bar").is_none());
    })
    .expect("inspect workspace");

    capture(&mut cx, handle, "01-titlebar-controls-and-sidebar.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("activity-search", cx);
        window.render_frame(cx);
        assert!(window.try_find("sidebar-panel").is_none());
        assert!(window.find("main-content").bounds().size.width > px(1300.));
    })
    .expect("collapse sidebar");
    capture(&mut cx, handle, "02-sidebar-collapsed-content-fills.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("activity-search", cx);
        window.render_frame(cx);
        assert!(window.find("sidebar-panel").visible());
    })
    .expect("expand sidebar");
    capture(&mut cx, handle, "03-sidebar-expanded-again.png");
}

#[test]
fn text_result_opens_at_the_match_and_highlights_the_keyword() {
    let workspace_directory = tempfile::tempdir().expect("text workspace");
    let mut text = (1..=40)
        .map(|line| format!("fixture line {line:02}"))
        .collect::<Vec<_>>();
    text[23] = "localized needle appears on line 24".to_owned();
    std::fs::write(
        workspace_directory.path().join("notes.txt"),
        text.join("\n"),
    )
    .expect("write text fixture");

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("needle", cx);
        window.press("enter", cx);
    })
    .expect("search text");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window
            .try_find("result-match-notes.txt-line-24-11")
            .is_some()
    });
    capture(&mut cx, handle, "04-search-results.png");

    cx.update_window(handle, |_, window, cx| {
        window.double_click("result-match-notes.txt-line-24-11", cx);
        window.render_frame(cx);
        assert!(window.find("document-tab-notes.txt").visible());
    })
    .expect("open match");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window
            .try_find("text-viewer-content-notes.txt")
            .is_some_and(|viewer| viewer.visible())
    });
    capture(&mut cx, handle, "05-text-result-located-and-selected.png");
}

#[test]
fn text_formats_use_distinct_syntax_highlighting() {
    let workspace_directory = syntax_fixture();
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    open_explorer(&mut cx, handle);

    let samples = [
        ("sample.rs", "06-syntax-rust.png"),
        ("sample.md", "07-syntax-markdown.png"),
        ("sample.coffee", "08-syntax-coffeescript.png"),
        ("sample.asm", "09-syntax-assembly.png"),
        ("sample.lisp", "10-syntax-lisp.png"),
        ("sample.json", "11-syntax-json.png"),
        ("sample.toml", "12-syntax-toml.png"),
        ("sample.sln", "13-syntax-visual-studio-solution.png"),
        ("sample.vbproj", "14-syntax-visual-studio-project.png"),
    ];
    for (name, screenshot) in samples {
        open_explorer_file(&mut cx, handle, name);
        capture(&mut cx, handle, screenshot);
    }
}

#[test]
fn long_text_viewer_has_one_editor_background() {
    let workspace_directory = tempfile::tempdir().expect("long text workspace");
    let source = (0..130)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(workspace_directory.path().join("long-notes.txt"), source)
        .expect("write long text");

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_theme_preference_for_test(ThemePreference::Light, cx);
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    open_explorer(&mut cx, handle);
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.try_find("explorer-long-notes.txt").is_some()
    });
    open_explorer_file(&mut cx, handle, "long-notes.txt");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window
            .try_find("text-viewer-content-long-notes.txt")
            .is_some_and(|viewer| viewer.visible())
    });

    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .expect("render long text viewer");
        cx.run_until_parked();
    }
    let bounds = cx
        .update_window(handle, |_, window, _| {
            window.find("text-viewer-content-long-notes.txt").bounds()
        })
        .expect("read long text viewer bounds");
    let captured = cx
        .capture_screenshot(handle)
        .expect("capture long text viewer");
    let scale = captured.width() as f32 / WINDOW_WIDTH;
    let x = ((f32::from(bounds.right()) - 24.0) * scale)
        .round()
        .clamp(0.0, captured.width().saturating_sub(1) as f32) as u32;
    let y = ((f32::from(bounds.top()) + 24.0) * scale)
        .round()
        .clamp(0.0, captured.height().saturating_sub(1) as f32) as u32;
    let pixel = captured.get_pixel(x, y).0;

    assert_eq!(
        &pixel[..3],
        &[255, 255, 255],
        "long text viewer should not show a muted strip below its path bar: {pixel:?}"
    );
}

#[test]
fn pdf_office_and_ocr_results_open_layout_and_location() {
    let workspace_directory = tempfile::tempdir().expect("document workspace");
    generate_document_fixtures(workspace_directory.path());
    generate_ocr_image(
        workspace_directory.path(),
        "ocr-image.png",
        "IMAGENEEDLE local OCR",
    );
    generate_ocr_image(
        workspace_directory.path(),
        "scanned-source.jpg",
        "SCANNEDPDFNEEDLE photo PDF",
    );
    write_jpeg_pdf(
        &workspace_directory.path().join("scanned.pdf"),
        &workspace_directory.path().join("scanned-source.jpg"),
    );

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    open_search_result(
        &mut cx,
        handle,
        "TEXTPDFNEEDLE",
        "result-match-text-layer.pdf-pdf-1-1",
        "document-tab-text-layer.pdf",
    );
    let page_image_id = "rendered-page-image-text-layer.pdf-1".to_owned();
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window
            .try_find(page_image_id.clone())
            .is_some_and(|image| image.visible())
    });
    settle(&mut cx, handle, Duration::from_millis(800));
    capture(&mut cx, handle, "20-pdf-text-page-rendered.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("switch to light theme for PDF");
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window
            .try_find("rendered-page-image-text-layer.pdf-1")
            .is_some_and(|image| image.visible())
    });
    capture(&mut cx, handle, "65-pdf-light-theme.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("restore dark theme after PDF");

    open_search_result(
        &mut cx,
        handle,
        "SCANNEDPDFNEEDLE",
        "result-match-scanned.pdf-pdf-1-1",
        "document-tab-scanned.pdf",
    );
    cx.update_window(handle, |_, window, cx| {
        for _ in 0..5 {
            window.click("zoom-out", cx);
        }
        window.render_frame(cx);
    })
    .expect("zoom scanned PDF out");
    let page_image_id = "rendered-page-image-scanned.pdf-1".to_owned();
    wait_until(&mut cx, handle, Duration::from_secs(40), |window| {
        window
            .try_find(page_image_id.clone())
            .is_some_and(|image| image.visible())
    });
    settle(&mut cx, handle, Duration::from_millis(800));
    capture(&mut cx, handle, "21-photo-pdf-ocr-location.png");

    open_search_result(
        &mut cx,
        handle,
        "WORDNEEDLE",
        "result-match-word.docx-office-1-1",
        "document-tab-word.docx",
    );
    let page_image_id = "rendered-page-image-word.docx-1".to_owned();
    wait_until(&mut cx, handle, Duration::from_secs(40), |window| {
        window
            .try_find(page_image_id.clone())
            .is_some_and(|image| image.visible())
    });
    let (word_bounds, paper_bounds) = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            (
                window.find(page_image_id.clone()).bounds(),
                window.find("page-paper-word.docx").bounds(),
            )
        })
        .expect("read Word page bounds");
    assert!((f32::from(paper_bounds.size.width) - f32::from(word_bounds.size.width)).abs() <= 2.0);
    assert!(
        (f32::from(paper_bounds.size.height) - f32::from(word_bounds.size.height)).abs() <= 2.0
    );
    let word_ratio = f32::from(word_bounds.size.width) / f32::from(word_bounds.size.height);
    assert!(
        (word_ratio - 11_906.0 / 16_838.0).abs() < 0.03,
        "Word page ratio should stay A4 portrait, got {word_ratio}"
    );
    settle(&mut cx, handle, Duration::from_millis(800));
    capture(&mut cx, handle, "22-word-rich-layout.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("switch to light theme for Word");
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window
            .try_find("rendered-page-image-word.docx-1")
            .is_some_and(|image| image.visible())
    });
    capture(&mut cx, handle, "64-word-light-theme.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("restore dark theme after Word");
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window
            .try_find("rendered-page-image-word.docx-1")
            .is_some_and(|image| image.visible())
    });
    let word_page_top = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.find("page-paper-word.docx").bounds().origin.y
        })
        .expect("read Word paper top before scroll");
    cx.update_window(handle, |_, window, cx| {
        window.scroll(
            "page-paper-word.docx",
            ScrollDelta::Pixels(point(px(0.), px(-240.))),
            cx,
        );
        window.render_frame(cx);
    })
    .expect("scroll Word page");
    let word_page_top_after_scroll = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.find("page-paper-word.docx").bounds().origin.y
        })
        .expect("read Word paper top after scroll");
    assert!(
        word_page_top_after_scroll < word_page_top - px(100.),
        "Word page should scroll vertically: before={word_page_top:?}, after={word_page_top_after_scroll:?}"
    );
    cx.update_window(handle, |_, window, cx| {
        window.double_click("result-match-word.docx-office-1-1", cx);
        window.render_frame(cx);
        assert!(
            window.try_find("document-loading-word.docx").is_none(),
            "an already-open Word document must not reload"
        );
        assert!(window.find("rendered-page-image-word.docx-1").visible());
    })
    .expect("reveal the existing Word tab");
    wait_until(&mut cx, handle, Duration::from_secs(5), move |window| {
        window.find("page-paper-word.docx").bounds().origin.y > word_page_top_after_scroll + px(40.)
    });

    open_search_result(
        &mut cx,
        handle,
        "SLIDENEEDLE",
        "result-match-deck.pptx-office-1-1",
        "document-tab-deck.pptx",
    );
    let page_image_id = "rendered-page-image-deck.pptx-1".to_owned();
    wait_until(&mut cx, handle, Duration::from_secs(40), |window| {
        window
            .try_find(page_image_id.clone())
            .is_some_and(|image| image.visible())
    });
    let (slide_bounds, paper_bounds) = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            (
                window.find(page_image_id.clone()).bounds(),
                window.find("page-paper-deck.pptx").bounds(),
            )
        })
        .expect("read slide bounds");
    assert!((f32::from(paper_bounds.size.width) - f32::from(slide_bounds.size.width)).abs() <= 2.0);
    assert!(
        (f32::from(paper_bounds.size.height) - f32::from(slide_bounds.size.height)).abs() <= 2.0
    );
    let slide_ratio = f32::from(slide_bounds.size.width) / f32::from(slide_bounds.size.height);
    assert!(
        (slide_ratio - 16.0 / 9.0).abs() < 0.03,
        "PowerPoint page ratio should stay 16:9, got {slide_ratio}"
    );
    settle(&mut cx, handle, Duration::from_millis(800));
    capture(&mut cx, handle, "23-powerpoint-slide-layout.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("switch to light theme for PowerPoint");
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window
            .try_find("rendered-page-image-deck.pptx-1")
            .is_some_and(|image| image.visible())
    });
    capture(&mut cx, handle, "66-powerpoint-light-theme.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("activity-theme", cx);
    })
    .expect("restore dark theme after PowerPoint");

    open_search_result(
        &mut cx,
        handle,
        "IMAGENEEDLE",
        "result-match-ocr-image.png-image-1",
        "document-tab-ocr-image.png",
    );
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window
            .try_find("image-viewer-image")
            .is_some_and(|image| image.visible())
    });
    capture(&mut cx, handle, "24-image-ocr-result-opened.png");
}

#[test]
fn common_and_gpui_image_formats_open_in_the_viewer() {
    let workspace_directory = tempfile::tempdir().expect("image workspace");
    write_image_formats(workspace_directory.path());

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    open_explorer(&mut cx, handle);

    for (name, screenshot) in [
        ("photo.png", "25-image-png.png"),
        ("photo.jpg", "26-image-jpeg.png"),
        ("photo.webp", "27-image-webp.png"),
        ("photo.bmp", "28-image-bmp.png"),
        ("photo.gif", "29-image-gif.png"),
        ("photo.tiff", "30-image-tiff.png"),
        ("photo.ico", "31-image-ico.png"),
        ("photo.ppm", "32-image-pnm.png"),
        ("diagram.svg", "33-image-svg.png"),
    ] {
        open_explorer_file(&mut cx, handle, name);
        cx.update_window(handle, |_, window, _| {
            assert!(window.find("image-viewer-image").visible());
        })
        .expect("verify image viewer");
        let captured = capture(&mut cx, handle, screenshot);
        if name == "photo.png" {
            let center = cx
                .update_window(handle, |_, window, cx| {
                    window.render_frame(cx);
                    window.find("image-viewer-image").bounds().center()
                })
                .expect("read image viewer center");
            let captured_image = image::open(&captured).expect("open captured PNG viewer");
            let scale = captured_image.width() as f32 / WINDOW_WIDTH;
            let x = (f32::from(center.x) * scale)
                .round()
                .clamp(0.0, captured_image.width().saturating_sub(1) as f32)
                as u32;
            let y = (f32::from(center.y) * scale)
                .round()
                .clamp(0.0, captured_image.height().saturating_sub(1) as f32)
                as u32;
            let pixel = captured_image.to_rgba8().get_pixel(x, y).0;
            assert!(
                u16::from(pixel[2]) > u16::from(pixel[0]) + 40,
                "PNG preview should keep the blue center pixel, got {pixel:?}"
            );
        }
    }
}

#[test]
fn similar_image_and_similar_audio_search_render_ranked_results() {
    let workspace_directory = tempfile::tempdir().expect("similarity workspace");
    let query_image = workspace_directory.path().join("query-image.png");
    image::RgbImage::from_pixel(32, 32, image::Rgb([230, 20, 20]))
        .save(&query_image)
        .expect("query image");
    image::RgbImage::from_pixel(32, 32, image::Rgb([200, 30, 30]))
        .save(workspace_directory.path().join("matching-image.png"))
        .expect("matching image");
    image::RgbImage::from_pixel(32, 32, image::Rgb([20, 20, 230]))
        .save(workspace_directory.path().join("different-image.png"))
        .expect("different image");

    let query_audio = workspace_directory.path().join("query-audio.wav");
    write_sine_wav(&query_audio, 440.0);
    write_sine_wav(
        &workspace_directory.path().join("matching-audio.wav"),
        440.0,
    );
    write_sine_wav(
        &workspace_directory.path().join("different-audio.wav"),
        110.0,
    );

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
            workspace.set_query_media(QueryMedia::Image(query_image.clone()), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("run-search", cx);
    })
    .expect("search similar images");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window.try_find("result-file-matching-image.png").is_some()
    });
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("result-file-different-image.png").is_none());
    })
    .expect("verify image ranking");
    capture(&mut cx, handle, "49-similar-image-search.png");

    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_query_media(QueryMedia::Audio(query_audio), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("run-search", cx);
    })
    .expect("search similar audio");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window.try_find("result-file-matching-audio.wav").is_some()
    });
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("result-file-different-audio.wav").is_none());
    })
    .expect("verify audio ranking");
    capture(&mut cx, handle, "50-similar-audio-search.png");
}

#[test]
fn chinese_dog_query_finds_images_and_video_frames() {
    let Some(dog_image) = std::env::var_os("FIND_PLUS_DOG_IMAGE").map(PathBuf::from) else {
        return;
    };
    let workspace_directory = tempfile::tempdir().expect("semantic workspace");
    let dog_path = workspace_directory.path().join("dog.jpg");
    std::fs::copy(dog_image, &dog_path).expect("copy dog image");
    image::RgbImage::from_pixel(224, 224, image::Rgb([20, 40, 220]))
        .save(workspace_directory.path().join("blue.png"))
        .expect("blue image");
    run_tool(
        std::process::Command::new(runtime_tool("FIND_PLUS_FFMPEG", "ffmpeg"))
            .arg("-y")
            .arg("-loop")
            .arg("1")
            .arg("-i")
            .arg(&dog_path)
            .arg("-t")
            .arg("4")
            .arg("-r")
            .arg("5")
            .arg("-vf")
            .arg(
                "scale=640:480:force_original_aspect_ratio=decrease,\
                 pad=640:480:(ow-iw)/2:(oh-ih)/2",
            )
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg(workspace_directory.path().join("dog.mp4")),
        "create semantic dog video",
    );

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-kind-ImageDescription", cx);
        window.click("query-input", cx);
        window.input("狗", cx);
        window.click("run-search", cx);
    })
    .expect("search semantic dog images");
    wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
        window.try_find("result-file-dog.jpg").is_some()
    });
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("result-file-blue.png").is_none());
    })
    .expect("verify dog image semantic search");
    capture(&mut cx, handle, "57-semantic-search-dog-image.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("search-kind-VideoDescription", cx);
        window.click("run-search", cx);
    })
    .expect("search semantic dog video");
    wait_until(&mut cx, handle, Duration::from_secs(60), |window| {
        window.try_find("result-file-dog.mp4").is_some()
    });
    capture(&mut cx, handle, "58-semantic-search-dog-video.png");
}

#[test]
fn speech_transcription_finds_spoken_words_in_audio() {
    let Some(audio_fixture) =
        std::env::var_os("FIND_PLUS_TRANSCRIPTION_TEST_AUDIO").map(PathBuf::from)
    else {
        return;
    };
    let workspace_directory = tempfile::tempdir().expect("speech workspace");
    std::fs::copy(audio_fixture, workspace_directory.path().join("speech.wav"))
        .expect("copy speech fixture");

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("search-kind-AudioDescription", cx);
        window.click("query-input", cx);
        window.input("country", cx);
        window.click("run-search", cx);
    })
    .expect("search spoken audio");
    wait_until(&mut cx, handle, Duration::from_secs(60), |window| {
        window.try_find("result-file-speech.wav").is_some()
    });
    capture(&mut cx, handle, "59-speech-transcription-audio.png");
}

#[test]
fn media_results_jump_to_timecode_and_video_playback_draws_frames() {
    let workspace_directory = tempfile::tempdir().expect("media workspace");
    generate_media_fixtures(workspace_directory.path());

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    open_search_result(
        &mut cx,
        handle,
        "AUDIONEEDLE",
        "result-match-audio.wav-media-5000",
        "document-tab-audio.wav",
    );
    let audio_position = cx
        .update_window(handle, |_, window, _| {
            window
                .find("media-position")
                .label()
                .unwrap_or_default()
                .to_owned()
        })
        .expect("read audio position");
    assert!(
        audio_position.starts_with("00:05"),
        "audio position was {audio_position:?}"
    );
    capture(&mut cx, handle, "34-audio-result-timecode-jump.png");
    let dragged_audio_position = drag_media_progress(&mut cx, handle, "audio.wav", 0.8);
    assert!(
        dragged_audio_position.starts_with("00:09"),
        "dragged audio position was {dragged_audio_position:?}"
    );
    capture(&mut cx, handle, "51-audio-progress-dragged.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("media-surface-audio.wav", cx);
        window.render_frame(cx);
    })
    .expect("click audio surface to play");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.find("media-toggle").label() == Some("暂停")
    });
    settle(&mut cx, handle, Duration::from_millis(700));
    capture(&mut cx, handle, "52-audio-surface-click-play.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("media-surface-audio.wav", cx);
        window.render_frame(cx);
    })
    .expect("click audio surface to pause");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.find("media-toggle").label() == Some("播放")
    });
    capture(&mut cx, handle, "53-audio-surface-click-pause.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("media-toggle", cx);
        window.render_frame(cx);
    })
    .expect("start audio playback");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window
            .try_find("media-error")
            .is_some_and(|error| error.visible())
            || window.find("media-toggle").label() == Some("暂停")
    });
    settle(&mut cx, handle, Duration::from_millis(1_200));
    capture(&mut cx, handle, "35-audio-playback-state.png");

    open_search_result(
        &mut cx,
        handle,
        "VIDEONEEDLE",
        "result-match-video.mp4-media-5000",
        "document-tab-video.mp4",
    );
    let video_position = cx
        .update_window(handle, |_, window, _| {
            window
                .find("media-position")
                .label()
                .unwrap_or_default()
                .to_owned()
        })
        .expect("read video position");
    assert!(
        video_position.starts_with("00:05"),
        "video position was {video_position:?}"
    );
    capture(&mut cx, handle, "36-video-result-timecode-jump.png");
    let dragged_video_position = drag_media_progress(&mut cx, handle, "video.mp4", 0.5);
    assert!(
        dragged_video_position.starts_with("00:06"),
        "dragged video position was {dragged_video_position:?}"
    );
    capture(&mut cx, handle, "54-video-progress-dragged.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("media-surface-video.mp4", cx);
        window.render_frame(cx);
    })
    .expect("click video surface to play");
    wait_until(&mut cx, handle, Duration::from_secs(20), |window| {
        window
            .try_find("video-frame")
            .and_then(|frame| frame.label().map(str::to_owned))
            .as_deref()
            == Some("frame ready")
    });
    capture(&mut cx, handle, "55-video-surface-click-play.png");
    cx.update_window(handle, |_, window, cx| {
        window.click("media-surface-video.mp4", cx);
        window.render_frame(cx);
    })
    .expect("click video surface to pause");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.find("media-toggle").label() == Some("播放")
    });
    capture(&mut cx, handle, "56-video-surface-click-pause.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("media-toggle", cx);
        window.render_frame(cx);
    })
    .expect("start video playback");
    wait_until(&mut cx, handle, Duration::from_secs(20), |window| {
        window
            .try_find("video-frame")
            .and_then(|frame| frame.label().map(str::to_owned))
            .as_deref()
            == Some("frame ready")
    });
    capture(&mut cx, handle, "37-video-playback-frame.png");
}

#[test]
fn persistent_full_text_index_survives_a_workspace_reopen() {
    let workspace_directory = tempfile::tempdir().expect("index workspace");
    std::fs::write(
        workspace_directory.path().join("indexed.txt"),
        "PERSISTENTINDEXNEEDLE local full text index\n",
    )
    .expect("write indexed file");

    {
        let mut cx = screenshot_context();
        let (handle, workspace) = open_workspace(&mut cx);
        cx.update(|cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
            });
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("activity-settings", cx);
            window.render_frame(cx);
            window.click("settings-section-Index", cx);
            window.render_frame(cx);
            window.click("settings-build-index", cx);
        })
        .expect("start full text index build");
        wait_until(&mut cx, handle, Duration::from_secs(60), |window| {
            window
                .try_find("settings-build-index")
                .and_then(|button| button.label().map(str::to_owned))
                .as_deref()
                == Some("重建索引")
        });
        capture(&mut cx, handle, "38-persistent-index-ready.png");
    }

    let mut reopened_cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut reopened_cx);
    reopened_cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    reopened_cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("activity-settings", cx);
            window.render_frame(cx);
            window.click("settings-section-Index", cx);
            window.render_frame(cx);
        })
        .expect("open persisted index settings");
    wait_until(
        &mut reopened_cx,
        handle,
        Duration::from_secs(30),
        |window| {
            window
                .try_find("settings-build-index")
                .and_then(|button| button.label().map(str::to_owned))
                .as_deref()
                == Some("重建索引")
        },
    );
    capture(&mut reopened_cx, handle, "39-persistent-index-reopened.png");
}

#[test]
fn settings_pages_render_in_dark_and_light_themes() {
    let mut cx = screenshot_context();
    let (handle, _workspace) = open_workspace(&mut cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);
        window.click("theme-preference-Dark", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-page-title").label(), Some("外观"));
    })
    .expect("open appearance settings");
    capture(&mut cx, handle, "40-settings-appearance-dark.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("theme-preference-Light", cx);
        window.render_frame(cx);
    })
    .expect("switch settings to light theme");
    capture(&mut cx, handle, "41-settings-appearance-light.png");

    for (section, expected_title, screenshot) in [
        ("Search", "搜索", "42-settings-search.png"),
        ("Index", "索引", "43-settings-index.png"),
        ("Recognition", "内容识别", "44-settings-recognition.png"),
        ("Engines", "文档引擎", "45-settings-engines.png"),
        ("Privacy", "隐私", "46-settings-privacy.png"),
    ] {
        cx.update_window(handle, |_, window, cx| {
            window.click(format!("settings-section-{section}"), cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("settings-page-title").label(),
                Some(expected_title)
            );
        })
        .expect("switch settings section");
        capture(&mut cx, handle, screenshot);
    }
}

#[test]
fn model_download_list_shows_each_progress_and_resume_controls() {
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, _| {
            workspace.set_model_download_progress_for_test("image", 0.42);
            workspace.set_model_download_progress_for_test("audio", 1.0);
            workspace.set_model_download_progress_for_test("speech", 0.0);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("activity-settings", cx);
        window.render_frame(cx);
        window.click("settings-section-Engines", cx);
        window.render_frame(cx);
        assert_eq!(window.find("model-download-image").label(), Some("下载中"));
        assert_eq!(window.find("model-download-audio").label(), Some("已安装"));
        assert_eq!(window.find("model-download-speech").label(), Some("下载"));
        assert_eq!(
            window.find("model-progress-image").label(),
            Some("图像理解模型 42%")
        );
    })
    .expect("inspect model download list");
    capture(&mut cx, handle, "60-model-download-list.png");
}

#[test]
fn excel_access_and_project_use_lightweight_table_viewers() {
    let workspace_directory = tempfile::tempdir().expect("table workspace");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(
        fixtures.join("excel-source.xlsx"),
        workspace_directory.path().join("workbook.xlsx"),
    )
    .expect("copy Excel fixture");
    if let Some(path) = std::env::var_os("FIND_PLUS_ACCESS_TEST_FILE") {
        std::fs::copy(path, workspace_directory.path().join("database.accdb"))
            .expect("copy Access fixture");
    }
    if let Some(path) = std::env::var_os("FIND_PLUS_PROJECT_TEST_FILE") {
        std::fs::copy(path, workspace_directory.path().join("plan.mpp"))
            .expect("copy Project fixture");
    }

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });

    open_search_result(
        &mut cx,
        handle,
        "EXCELNEEDLE",
        "result-match-workbook.xlsx-office-1-2",
        "document-tab-workbook.xlsx",
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("table-viewer-workbook.xlsx").visible());
        assert_eq!(
            window.find("table-cell-workbook.xlsx-0-0").label(),
            Some("Category")
        );
        assert_eq!(
            window.find("table-cell-workbook.xlsx-1-0").label(),
            Some("EXCELNEEDLE")
        );
        assert_eq!(
            window.find("table-cell-workbook.xlsx-1-1").label(),
            Some("42")
        );
        assert!(window.find("table-column-header-workbook.xlsx-0").visible());
        assert!(window.find("table-row-header-workbook.xlsx-1").visible());
        assert!(
            window
                .find("table-cell-workbook.xlsx-0-2")
                .bounds()
                .size
                .width
                > window
                    .find("table-cell-workbook.xlsx-0-1")
                    .bounds()
                    .size
                    .width
        );
    })
    .expect("verify structured workbook viewer");
    capture(&mut cx, handle, "61-excel-table-view.png");

    if workspace_directory.path().join("database.accdb").is_file() {
        open_search_result(
            &mut cx,
            handle,
            "Table1",
            "result-match-database.accdb-office-1-1",
            "document-tab-database.accdb",
        );
        capture(&mut cx, handle, "62-access-table-view.png");
    }

    if workspace_directory.path().join("plan.mpp").is_file() {
        open_search_result(
            &mut cx,
            handle,
            "DurationUnitTest",
            "result-match-plan.mpp-office-1-2",
            "document-tab-plan.mpp",
        );
        capture(&mut cx, handle, "63-project-task-view.png");
    }
}

#[test]
fn viewer_selection_and_copy_controls_are_visible() {
    let workspace_directory = tempfile::tempdir().expect("selection workspace");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(
        fixtures.join("excel-source.xlsx"),
        workspace_directory.path().join("workbook.xlsx"),
    )
    .expect("copy workbook fixture");
    std::fs::write(
        workspace_directory.path().join("notes.txt"),
        "Selectable text sample\n\
         Every visible element can be selected and copied.\n\
         Text, tables, images, shapes, charts and composite objects share one workflow.\n",
    )
    .expect("write text fixture");
    let has_office_font = std::env::var_os("FIND_PLUS_OFFICE_FONT").is_some();
    if has_office_font {
        std::fs::copy(
            fixtures.join("slides.pptx"),
            workspace_directory.path().join("deck.pptx"),
        )
        .expect("copy presentation fixture");
    }

    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    open_explorer(&mut cx, handle);

    open_explorer_file(&mut cx, handle, "workbook.xlsx");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window
            .try_find("table-interaction-workbook.xlsx-1")
            .is_some_and(|layer| layer.visible())
    });
    cx.update_window(handle, |_, window, cx| {
        window.click_at(
            "table-interaction-workbook.xlsx-1",
            point(px(70.), px(40.)),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("table-selection-workbook.xlsx").visible());
        assert!(window.find("copy-table-selection").visible());
    })
    .expect("select a spreadsheet cell");
    capture(&mut cx, handle, "67-table-cell-selection.png");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let initial_width = window
            .find("table-cell-workbook.xlsx-0-2")
            .bounds()
            .size
            .width;
        let initial_height = window
            .find("table-cell-workbook.xlsx-1-0")
            .bounds()
            .size
            .height;

        let column_start = window
            .find("table-column-resize-workbook.xlsx-2")
            .bounds()
            .center();
        window.drag(column_start, column_start + point(px(56.), px(0.)), cx);
        let row_start = window
            .find("table-row-resize-workbook.xlsx-1")
            .bounds()
            .center();
        window.drag(row_start, row_start + point(px(0.), px(20.)), cx);
        window.render_frame(cx);

        assert!(
            window
                .find("table-cell-workbook.xlsx-0-2")
                .bounds()
                .size
                .width
                > initial_width + px(40.)
        );
        assert!(
            window
                .find("table-cell-workbook.xlsx-1-0")
                .bounds()
                .size
                .height
                > initial_height + px(14.)
        );
        assert!(window.find("table-selection-workbook.xlsx").visible());
    })
    .expect("resize spreadsheet column and row");
    capture(&mut cx, handle, "70-excel-resized-columns-and-rows.png");

    if has_office_font {
        open_explorer_file(&mut cx, handle, "deck.pptx");
        wait_until(&mut cx, handle, Duration::from_secs(30), |window| {
            window
                .try_find("page-object-layer-deck.pptx-1")
                .is_some_and(|layer| layer.visible())
        });
        cx.update_window(handle, |_, window, cx| {
            window.press("secondary-a", cx);
            window.render_frame(cx);
            assert!(window.find("page-selection-count").visible());
            assert!(window.find("copy-page-selection").visible());
        })
        .expect("select every slide element");
        capture(&mut cx, handle, "68-powerpoint-object-selection.png");
    }

    open_explorer_file(&mut cx, handle, "notes.txt");
    wait_until(&mut cx, handle, Duration::from_secs(10), |window| {
        window
            .try_find("text-viewer-content-notes.txt")
            .is_some_and(|viewer| viewer.visible())
    });
    cx.update_window(handle, |_, window, cx| {
        window.click("text-viewer-content-notes.txt", cx);
        window.press("secondary-a", cx);
        window.render_frame(cx);
        assert!(window.find("copy-text").visible());
    })
    .expect("select all text");
    capture(&mut cx, handle, "69-text-selection-and-copy.png");
}

#[test]
fn extension_include_and_exclude_filters_are_visible_in_results() {
    let workspace_directory = syntax_fixture();
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("query-input", cx);
        window.input("search", cx);
        window.click("include-input", cx);
        window.input("*.rs", cx);
        window.click("run-search", cx);
    })
    .expect("search with include filter");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.try_find("result-file-sample.rs").is_some()
    });
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("result-file-sample.coffee").is_none());
    })
    .expect("verify include filter result");
    capture(&mut cx, handle, "47-extension-include-rs.png");

    cx.update_window(handle, |_, window, cx| {
        window.click("include-input", cx);
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        window.click("exclude-input", cx);
        window.input("*.rs", cx);
        window.click("run-search", cx);
    })
    .expect("search with exclude filter");
    wait_until(&mut cx, handle, Duration::from_secs(5), |window| {
        window.try_find("result-file-sample.coffee").is_some()
    });
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("result-file-sample.rs").is_none());
    })
    .expect("verify exclude filter result");
    capture(&mut cx, handle, "48-extension-exclude-rs.png");
}

#[test]
fn overflowing_tabs_scroll_and_support_context_menu_commands() {
    let workspace_directory = syntax_fixture();
    let mut cx = screenshot_context();
    let (handle, workspace) = open_workspace(&mut cx);
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_workspace_path(workspace_directory.path().to_path_buf(), cx);
        });
    });
    open_explorer(&mut cx, handle);

    for name in [
        "sample.rs",
        "sample.md",
        "sample.coffee",
        "sample.asm",
        "sample.lisp",
        "sample.json",
        "sample.toml",
        "sample.sln",
        "sample.vbproj",
    ] {
        open_explorer_file(&mut cx, handle, name);
    }
    cx.update_window(handle, |_, window, cx| {
        let active_tab = "document-tab-sample.vbproj";
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(60.))), cx);
        window.render_frame(cx);
        let after_first = window.find(active_tab).bounds().left();
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(60.))), cx);
        window.render_frame(cx);
        let after_second = window.find(active_tab).bounds().left();
        assert!(after_second > after_first);
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(-60.))), cx);
        window.render_frame(cx);
        let after_third = window.find(active_tab).bounds().left();
        assert!(after_third < after_second);
        window.scroll("tab-bar", ScrollDelta::Pixels(point(px(0.), px(-60.))), cx);
        window.render_frame(cx);
        let after_fourth = window.find(active_tab).bounds().left();
        assert!(after_fourth < after_third);
        assert!(window.find(active_tab).visible());
    })
    .expect("scroll tabs");
    capture(&mut cx, handle, "15-tabs-overflow-horizontal-scrolled.png");

    open_tab_menu(&mut cx, handle, "document-tab-sample.lisp");
    cx.update_window(handle, |_, window, _| {
        assert!(window.find_by_label("关闭左侧").visible());
        assert!(window.find_by_label("关闭右侧").visible());
        assert!(window.find_by_label("关闭所有").visible());
    })
    .expect("open tab context menu");
    capture(&mut cx, handle, "16-tab-context-menu.png");

    click_label(&mut cx, handle, "关闭左侧");
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("document-tab-sample.rs").is_none());
        assert!(window.try_find("document-tab-sample.md").is_none());
        assert!(window.find("document-tab-sample.lisp").visible());
    })
    .expect("verify close left");
    capture(&mut cx, handle, "17-tabs-close-left.png");

    open_tab_menu(&mut cx, handle, "document-tab-sample.sln");
    click_label(&mut cx, handle, "关闭右侧");
    cx.update_window(handle, |_, window, _| {
        assert!(window.find("document-tab-sample.sln").visible());
        assert!(window.try_find("document-tab-sample.vbproj").is_none());
    })
    .expect("verify close right");
    capture(&mut cx, handle, "18-tabs-close-right.png");

    open_tab_menu(&mut cx, handle, "document-tab-sample.lisp");
    click_label(&mut cx, handle, "关闭所有");
    cx.update_window(handle, |_, window, _| {
        for name in [
            "sample.rs",
            "sample.md",
            "sample.coffee",
            "sample.asm",
            "sample.lisp",
            "sample.json",
            "sample.toml",
            "sample.sln",
            "sample.vbproj",
        ] {
            assert!(window.try_find(format!("document-tab-{name}")).is_none());
        }
    })
    .expect("verify close all");
    capture(&mut cx, handle, "19-tabs-close-all.png");
}

fn click_label(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, label: &str) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let center = window.find_by_label(label).bounds().center();
        window.pointer_down(center, MouseButton::Left, cx);
        window.pointer_up(center, MouseButton::Left, cx);
        window.render_frame(cx);
    })
    .expect("click menu label");
}

fn drag_media_progress(
    cx: &mut HeadlessAppContext,
    handle: gpui_kit::AnyWindowHandle,
    document_id: &str,
    ratio: f32,
) -> String {
    let progress_id = format!("media-progress-{document_id}");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find(progress_id).bounds();
        let target = point(bounds.left() + bounds.size.width * ratio, bounds.center().y);
        window.pointer_move(target, None, cx);
        window.pointer_down(target, MouseButton::Left, cx);
        window.pointer_move(target, Some(MouseButton::Left), cx);
        window.pointer_up(target, MouseButton::Left, cx);
        window.render_frame(cx);
    })
    .expect("drag media progress");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .find("media-position")
            .label()
            .unwrap_or_default()
            .to_owned()
    })
    .expect("read dragged media position")
}

fn open_tab_menu(cx: &mut HeadlessAppContext, handle: gpui_kit::AnyWindowHandle, tab_id: &str) {
    let tab_id = tab_id.to_owned();
    cx.update_window(handle, |_, window, cx| {
        window.right_click(tab_id, cx);
    })
    .expect("right-click tab");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("render tab context menu");
}
