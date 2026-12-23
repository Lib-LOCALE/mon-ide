use editor_core::{Position, TextBuffer};
use editor_view::EditorViewport;
use search::fuzzy_filter;
use syntax::{CatppuccinFlavor, SyntaxEngine};
use workspace::ProjectWorkspace;

#[test]
fn integration_pipeline_1mb_buffer_to_slint_tokens_under_budget() {
    let chunk = "pub fn traiter_donnees(entree: &str) -> usize { entree.chars().count() + 42 } // accents: éèàù\n";
    let large_text = chunk.repeat(12_000); // ~1.12 Mo
    let mut buffer = TextBuffer::from_text(&large_text);
    assert!(buffer.len_bytes() > 1_000_000);

    // 1. Insertion en tête de fichier de 1 Mo
    let t_insert = std::time::Instant::now();
    buffer.set_cursor(Position { line: 0, column: 0 }, false);
    buffer.insert_text("// Insertion en tête d'un fichier de plus de 1 Mo\n");
    let insert_elapsed = t_insert.elapsed();
    assert!(
        insert_elapsed.as_millis() < 20,
        "Insertion trop lente sur 1 Mo: {insert_elapsed:?}"
    );

    // 2. Défilement à la ligne 8 500 et rendu virtualisé avec coloration Syntect
    let syntax = SyntaxEngine::new();
    let mut viewport = EditorViewport::with_capacity(0, 34);
    buffer.set_cursor(
        Position {
            line: 8_500,
            column: 12,
        },
        false,
    );
    viewport.ensure_cursor_visible(buffer.cursor(), buffer.line_count());

    let t_render = std::time::Instant::now();
    let visible = viewport.build_visible_lines(&buffer, Some(&syntax), CatppuccinFlavor::Mocha);
    let render_elapsed = t_render.elapsed();

    assert_eq!(visible.len(), 34);
    assert!(
        render_elapsed.as_millis() < 40,
        "Rendu virtualisé + coloration trop lent: {render_elapsed:?}"
    );

    // 3. Indexation workspace + recherche floue Nucleo
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ws = ProjectWorkspace::open(&root);
    let candidates: Vec<(String, String, String)> = ws
        .files_only()
        .into_iter()
        .map(|f| (f.rel_path.clone(), f.rel_path.clone(), f.name.clone()))
        .collect();
    let matches = fuzzy_filter("editor", &candidates, 5);
    assert!(!matches.is_empty());
}
