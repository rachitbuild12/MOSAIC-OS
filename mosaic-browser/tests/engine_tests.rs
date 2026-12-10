use std::fs;
use std::path::PathBuf;

use mosaic_browser::browser::Browser;
use mosaic_browser::dom::NodeKind;
use mosaic_browser::html::parser::{parse_html, MAX_DOM_DEPTH};
use mosaic_browser::html::tokenizer::MAX_HTML_BYTES;
use mosaic_browser::image::bmp::decode_bmp;
use mosaic_browser::layout::{layout_document, DrawItem};
use mosaic_browser::persistence::StateStore;
use mosaic_browser::render::framebuffer::Framebuffer;
use mosaic_browser::vfs::Vfs;

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mosaic_test_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_render_local_html_document_to_framebuffer() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let state_dir = temp_test_dir("render");
    let vfs = Vfs::new(manifest.join("vfs")).unwrap();
    let store = StateStore::new(&state_dir).unwrap();

    let browser = Browser::new(vfs, store, 800, 600);
    let mut fb = Framebuffer::new(800, 600);
    browser.render(&mut fb);

    // Verify title, links, and non-uniform rendered pixels
    assert_eq!(browser.current_tab().title, "MOSAIC OS Browser - Home");
    assert!(!browser.current_tab().layout.links.is_empty());

    let unique_colors: std::collections::HashSet<u32> = fb.pixels.iter().copied().collect();
    assert!(unique_colors.len() > 5, "Framebuffer should contain rendered UI and text");

    let _ = fs::remove_dir_all(&state_dir);
}

#[test]
fn test_headings_paragraphs_lists_links_and_navigation() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let state_dir = temp_test_dir("nav");
    let vfs = Vfs::new(manifest.join("vfs")).unwrap();
    let store = StateStore::new(&state_dir).unwrap();

    let mut browser = Browser::new(vfs, store, 800, 600);
    assert_eq!(browser.current_tab().url, "mosaic://home");

    // Verify headings & list markers appear in layout items
    let texts: Vec<String> = browser
        .current_tab()
        .layout
        .items
        .iter()
        .filter_map(|item| match item {
            DrawItem::TextRun { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "Welcome"));
    assert!(texts.iter().any(|t| t == "*"));
    assert!(texts.iter().any(|t| t == "1."));

    // Navigate via link target to docs, then back, then forward
    let link_href = browser
        .current_tab()
        .layout
        .links
        .first()
        .expect("Expected link on home page")
        .href
        .clone();
    assert_eq!(link_href, "mosaic://docs");

    browser.navigate(&link_href);
    assert_eq!(browser.current_tab().url, "mosaic://docs");
    assert_eq!(browser.current_tab().title, "MOSAIC Engine - Architecture");

    browser.back();
    assert_eq!(browser.current_tab().url, "mosaic://home");

    browser.forward();
    assert_eq!(browser.current_tab().url, "mosaic://docs");

    let _ = fs::remove_dir_all(&state_dir);
}

#[test]
fn test_malformed_html_and_bounds() {
    let malformed = r#"
        <html><head><title>Broken</title></head><body>
        <h1>Heading without close
        <p>Unclosed <b>bold <i>italic
        <div>Mismatched </span></b>
        <ul><li>One<li>Two</ul>
        <script>alert('should never execute');</script>
        <!-- unclosed comment
    "#;
    let doc = parse_html(malformed);
    assert_eq!(doc.extract_title().as_deref(), Some("Broken"));

    // Script contents must never appear in the DOM
    let mut all_text = String::new();
    doc.collect_text(doc.root, &mut all_text);
    assert!(!all_text.contains("alert("));
    assert!(all_text.contains("Heading without close"));
    assert!(all_text.contains("Two"));

    // Depth bound test
    let mut deep = String::new();
    for _ in 0..(MAX_DOM_DEPTH + 20) {
        deep.push_str("<div>");
    }
    deep.push_str("deep");
    let deep_doc = parse_html(&deep);
    assert!(deep_doc.truncated);

    // Input size bound test
    let huge = "a".repeat(MAX_HTML_BYTES + 1024);
    let huge_doc = parse_html(&huge);
    assert!(huge_doc.truncated);

    // Ensure layout doesn't panic on malformed DOM
    let layout = layout_document(&doc, 600, |_| None);
    assert!(layout.content_height > 0);
    assert!(doc.nodes.iter().any(|n| matches!(n.kind, NodeKind::Element { .. })));
}

#[test]
fn test_vfs_security_rejects_external_schemes_and_traversal() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vfs = Vfs::new(manifest.join("vfs")).unwrap();

    assert!(vfs.resolve_uri("mosaic://home").is_ok());
    assert!(vfs.resolve_uri("vfs:/docs.html").is_ok());

    assert!(vfs.resolve_uri("https://example.com").is_err());
    assert!(vfs.resolve_uri("http://localhost:8080").is_err());
    assert!(vfs.resolve_uri("file:///C:/Windows/win.ini").is_err());
    assert!(vfs.resolve_uri("javascript:alert(1)").is_err());
    assert!(vfs.resolve_uri("mosaic://../Cargo.toml").is_err());
    assert!(vfs.resolve_uri("mosaic://C:\\Windows\\System32").is_err());
}

#[test]
fn test_bookmark_persistence_across_restart() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let state_dir = temp_test_dir("bookmarks");

    {
        let vfs = Vfs::new(manifest.join("vfs")).unwrap();
        let store = StateStore::new(&state_dir).unwrap();
        let mut browser = Browser::new(vfs, store, 800, 600);

        browser.navigate("mosaic://docs");
        assert!(!browser.is_bookmarked("mosaic://docs"));
        browser.toggle_bookmark();
        assert!(browser.is_bookmarked("mosaic://docs"));
    }

    // Simulate full restart with fresh Vfs, StateStore, and Browser
    {
        let vfs = Vfs::new(manifest.join("vfs")).unwrap();
        let store = StateStore::new(&state_dir).unwrap();
        let browser = Browser::new(vfs, store, 800, 600);

        assert!(browser.is_bookmarked("mosaic://docs"));
        assert!(!browser.history.is_empty());
    }

    let _ = fs::remove_dir_all(&state_dir);
}

#[test]
fn test_bmp_decoder() {
    // Minimal 2x2 24-bit BMP
    let mut data = vec![0u8; 54 + 16];
    data[0..2].copy_from_slice(b"BM");
    data[10..14].copy_from_slice(&54u32.to_le_bytes());
    data[14..18].copy_from_slice(&40u32.to_le_bytes());
    data[18..22].copy_from_slice(&2i32.to_le_bytes());
    data[22..26].copy_from_slice(&2i32.to_le_bytes());
    data[26..28].copy_from_slice(&1u16.to_le_bytes());
    data[28..30].copy_from_slice(&24u16.to_le_bytes());

    let img = decode_bmp(&data).expect("Valid 2x2 BMP should decode");
    assert_eq!(img.width, 2);
    assert_eq!(img.height, 2);
    assert_eq!(img.pixels.len(), 4);

    assert!(decode_bmp(b"NOT_A_BMP").is_err());
}
