//! Localized presentation of a signed tool request.
use serde_json::Value;
use types::ToolProposal;

pub(crate) fn operation(tool: &str) -> String {
    use crate::i18n::t;
    match tool {
        "search_conversation_history" => t("Buscar na conversa", "Search conversation"),
        "read_scene" => t("Ler desenho", "Read drawing"),
        "replace_scene" => t("Editar desenho", "Edit drawing"),
        "create_site" => t("Criar site", "Create Site"),
        "read_site" => t("Ler site", "Read Site"),
        "replace_site_source" => t("Atualizar site", "Update Site"),
        "generate_image" => t("Criar imagem", "Create image"),
        "read_page" => t("Ler página", "Read Page"),
        "create_gridcraft" => t("Criar planilha", "Create spreadsheet"),
        "create_photocraft" => t("Criar imagem", "Create image"),
        "create_pdfcraft" => t("Criar PDF", "Create PDF"),
        "read_pdfcraft" => t("Ler PDF", "Read PDF"),
        "pdfcraft_edit" => t("Editar PDF", "Edit PDF"),
        "read_photocraft" => t("Ler imagem", "Read image"),
        "photocraft_transform" => t("Transformar imagem", "Transform image"),
        "create_wordcraft" => t("Criar documento", "Create document"),
        "read_wordcraft" => t("Ler documento", "Read document"),
        "wordcraft_text_replace" => t("Substituir texto", "Replace text"),
        "wordcraft_edit_range" => t("Editar trecho", "Edit range"),
        "wordcraft_format_range" => t("Formatar trecho", "Format range"),
        "create_deckcraft" => t("Criar apresentação", "Create presentation"),
        "replace_page_block" => t("Substituir bloco da página", "Replace Page block"),
        "read_gridcraft" => t("Ler planilha", "Read spreadsheet"),
        "gridcraft_cell_set" => t("Alterar célula", "Set cell"),
        "read_deckcraft" => t("Ler apresentação", "Read presentation"),
        "deckcraft_text_set" => t("Substituir texto", "Replace shape text"),
        "deckcraft_slide_notes" => t("Atualizar notas do slide", "Update slide notes"),
        "deckcraft_shape_insert" => t("Inserir uma forma", "Insert a shape"),
        "deckcraft_slide_new" => t("Inserir um slide", "Insert a slide"),
        _ => t("Ação incompatível", "Unsupported action"),
    }
}
pub(crate) fn review_detail(p: &ToolProposal, title: &str) -> String {
    let args: Value = serde_json::from_str(&p.arguments_json).unwrap_or(Value::Null);
    let heading = format!("{} · v{}", title, p.version);
    match p.canonical_tool.as_str() {
        "read_scene" => heading,
        "replace_scene" => format!(
            "{}\n{}",
            heading,
            args["sceneJson"].as_str().unwrap_or_default()
        ),
        "read_page" => heading,
        "replace_page_block" => format!(
            "{}\n{}\n{}\n{}\n{}",
            heading,
            crate::i18n::t("Antes", "Before"),
            args["before"]["text"].as_str().unwrap_or_default(),
            crate::i18n::t("Depois", "After"),
            args["after"]["text"].as_str().unwrap_or_default()
        ),
        "read_deckcraft" | "read_gridcraft" | "read_wordcraft" | "read_photocraft"
        | "read_pdfcraft" => heading,
        "wordcraft_edit_range" | "wordcraft_format_range" => format!(
            "{}\n{}:{} → {}:{}\n{}",
            heading,
            args["range"]["start"]["paragraph"],
            args["range"]["start"]["offset"],
            args["range"]["end"]["paragraph"],
            args["range"]["end"]["offset"],
            if p.canonical_tool == "wordcraft_format_range" {
                args["format"].to_string()
            } else {
                args["text"].as_str().unwrap_or_default().to_owned()
            }
        ),
        "photocraft_transform" => format!(
            "{}\n{}",
            heading,
            args["action"].as_str().unwrap_or_default()
        ),
        "pdfcraft_edit" => format!("{}\n{}", heading, args["action"]),
        "gridcraft_cell_set" => format!(
            "{}\n{}!{}\n{}",
            heading,
            args["sheet"].as_str().unwrap_or_default(),
            args["cell"].as_str().unwrap_or_default(),
            args["input"].as_str().unwrap_or_default()
        ),
        "deckcraft_slide_new" => format!(
            "{}\n{}\n{}",
            heading,
            args["title"].as_str().unwrap_or_default(),
            args["body"].as_str().unwrap_or_default()
        ),
        _ => format!("{}\n{}", heading, args["text"].as_str().unwrap_or_default()),
    }
}
