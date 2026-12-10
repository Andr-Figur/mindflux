use crate::models::{MapFile, Node};
use std::collections::{HashMap, HashSet};

fn safe_line(s: &str) -> String {
    let cleaned = s.replace("\r\n", "\n").trim().to_string();
    if cleaned.is_empty() {
        "(vazio)".into()
    } else {
        cleaned
    }
}

fn first_line(s: &str) -> String {
    safe_line(s)
        .lines()
        .next()
        .unwrap_or("(vazio)")
        .chars()
        .take(90)
        .collect()
}

fn mermaid_label(s: &str) -> String {
    safe_line(s)
        .replace('\n', " ")
        .replace('"', "'")
        .replace(['[', ']', '{', '}', '|'], " ")
        .chars()
        .take(80)
        .collect()
}

fn yaml_scalar(s: &str) -> String {
    let clean = s.replace('\r', "").replace('\n', " ");
    if clean.contains(':') || clean.contains('#') || clean.starts_with(' ') || clean.ends_with(' ') {
        format!("\"{}\"", clean.replace('"', "\\\""))
    } else {
        clean
    }
}

fn yaml_inline_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|i| yaml_scalar(i)).collect();
    format!("[{}]", inner.join(", "))
}

/// Splits optional YAML frontmatter (`---\n...\n---\n`) from the Markdown body.
pub fn split_frontmatter(raw: &str) -> (Option<String>, String) {
    let normalized = raw.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") {
        return (None, normalized);
    }
    let rest = &normalized[4..];
    if let Some(pos) = rest.find("\n---\n") {
        let fm = rest[..pos].to_string();
        let body = rest[pos + 5..].trim_start_matches('\n').to_string();
        return (Some(fm), body);
    }
    if let Some(stripped) = rest.strip_suffix("\n---") {
        return (Some(stripped.to_string()), String::new());
    }
    (None, normalized)
}

/// Builds `paginas/<id>.md` with YAML frontmatter synced to `mapa.json` (which is source of truth).
pub fn render_node_page(node: &Node, body: &str) -> String {
    let mut lines = Vec::new();
    lines.push("---".to_string());
    lines.push(format!("id: {}", yaml_scalar(&node.id)));
    lines.push(format!("titulo: {}", yaml_scalar(&first_line(&node.text))));
    lines.push(format!("status: {}", yaml_scalar(&node.status)));
    lines.push(format!("kind: {}", yaml_scalar(&node.kind)));
    if let Some(area) = &node.area {
        if !area.trim().is_empty() {
            lines.push(format!("area: {}", yaml_scalar(area)));
        }
    }
    if let Some(due) = &node.due {
        if !due.trim().is_empty() {
            lines.push(format!("due: {}", yaml_scalar(due)));
        }
    }
    lines.push(format!("tags: {}", yaml_inline_list(&node.tags)));
    lines.push(format!("links: {}", yaml_inline_list(&node.links)));
    lines.push("---".to_string());
    lines.push(String::new());
    let clean_body = body.replace("\r\n", "\n");
    lines.push(clean_body.trim_end().to_string());
    lines.push(String::new());
    lines.join("\n")
}

/// Extracts first non-empty summary lines of a page body (excluding frontmatter).
pub fn page_summary(raw_page: &str, max_lines: usize) -> String {
    let (_, body) = split_frontmatter(raw_page);
    let picked: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_lines)
        .collect();
    picked.join(" / ")
}

/// Generates `mapa.md` on every save so Blue and humans can read the complete map directly.
pub fn build_mapa_md(map: &MapFile, pages: &HashMap<String, String>) -> String {
    let by_id: HashMap<&str, &Node> = map.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut incoming: HashMap<&str, usize> = HashMap::new();
    let mut outgoing_refs: HashMap<&str, Vec<&Node>> = HashMap::new();
    let mut incoming_refs: HashMap<&str, Vec<&Node>> = HashMap::new();

    for n in &map.nodes {
        children.insert(n.id.as_str(), Vec::new());
        incoming.insert(n.id.as_str(), 0);
        outgoing_refs.insert(n.id.as_str(), Vec::new());
        incoming_refs.insert(n.id.as_str(), Vec::new());
    }

    for e in &map.edges {
        if let (Some(&from_n), Some(&to_n)) = (by_id.get(e.from.as_str()), by_id.get(e.to.as_str())) {
            children.entry(e.from.as_str()).or_default().push(e.to.as_str());
            *incoming.entry(e.to.as_str()).or_insert(0) += 1;
            outgoing_refs.entry(e.from.as_str()).or_default().push(to_n);
            incoming_refs.entry(e.to.as_str()).or_default().push(from_n);
        }
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# {}", safe_line(&map.title)));
    lines.push(String::new());
    lines.push(format!("- **ID (slug):** `{}`", map.id));
    lines.push(format!("- **Criado em:** {}", map.created_at));
    lines.push(format!("- **Atualizado em:** {}", map.updated_at));
    lines.push(format!(
        "- **Estrutura:** {} caixa(s) · {} ligação(ões)",
        map.nodes.len(),
        map.edges.len()
    ));
    lines.push(String::new());

    // Tree section
    lines.push("## Fluxo".into());
    lines.push(String::new());

    fn format_node_bullet(n: &Node) -> String {
        let mut meta = Vec::new();
        meta.push(format!("[{}]", n.status));
        if n.kind != "ideia" {
            meta.push(format!("({})", n.kind));
        }
        if let Some(area) = &n.area {
            if !area.trim().is_empty() {
                meta.push(format!("@{area}"));
            }
        }
        if let Some(due) = &n.due {
            if !due.trim().is_empty() {
                meta.push(format!("prazo:{due}"));
            }
        }
        if n.next {
            meta.push("★próximo".into());
        }
        if !n.tags.is_empty() {
            let t = n
                .tags
                .iter()
                .map(|x| format!("#{x}"))
                .collect::<Vec<_>>()
                .join(" ");
            meta.push(t);
        }
        format!(
            "{} `{}`",
            safe_line(&n.text).replace('\n', " "),
            meta.join(" ")
        )
    }

    fn walk<'a>(
        id: &'a str,
        depth: usize,
        by_id: &HashMap<&'a str, &'a Node>,
        children: &HashMap<&'a str, Vec<&'a str>>,
        visited: &mut HashSet<&'a str>,
        lines: &mut Vec<String>,
    ) {
        let Some(node) = by_id.get(id) else { return };
        let indent = "  ".repeat(depth);
        if visited.contains(id) {
            lines.push(format!(
                "{indent}- *↻ {}* (já listado)",
                first_line(&node.text)
            ));
            return;
        }
        visited.insert(id);
        lines.push(format!("{indent}- {}", format_node_bullet(node)));
        if let Some(kids) = children.get(id) {
            for kid in kids {
                walk(kid, depth + 1, by_id, children, visited, lines);
            }
        }
    }

    let mut visited: HashSet<&str> = HashSet::new();
    let roots: Vec<&Node> = map
        .nodes
        .iter()
        .filter(|n| *incoming.get(n.id.as_str()).unwrap_or(&0) == 0)
        .collect();
    if roots.is_empty() {
        if let Some(first) = map.nodes.first() {
            walk(first.id.as_str(), 0, &by_id, &children, &mut visited, &mut lines);
        }
    } else {
        for r in roots {
            if !visited.contains(r.id.as_str()) {
                walk(r.id.as_str(), 0, &by_id, &children, &mut visited, &mut lines);
            }
        }
    }
    for n in &map.nodes {
        if !visited.contains(n.id.as_str()) {
            walk(n.id.as_str(), 0, &by_id, &children, &mut visited, &mut lines);
        }
    }
    if map.nodes.is_empty() {
        lines.push("_Mapa vazio._".into());
    }
    lines.push(String::new());

    // Relations & cross-map links
    lines.push("## Relações por caixa".into());
    lines.push(String::new());
    for n in &map.nodes {
        lines.push(format!("### {}", first_line(&n.text)));
        lines.push(String::new());
        lines.push(format!("- **id:** `{}`", n.id));
        lines.push(format!("- **status:** `{}` · **tipo:** `{}`", n.status, n.kind));
        if let Some(area) = &n.area {
            if !area.trim().is_empty() {
                lines.push(format!("- **área:** `{}`", area));
            }
        }
        if let Some(due) = &n.due {
            if !due.trim().is_empty() {
                lines.push(format!("- **prazo:** {}", due));
            }
        }
        if let Some(prog) = n.progress {
            lines.push(format!("- **progresso:** {}%", prog));
        }
        if !n.tags.is_empty() {
            lines.push(format!("- **tags:** {}", n.tags.join(", ")));
        }
        let from_list = incoming_refs.get(n.id.as_str()).cloned().unwrap_or_default();
        if from_list.is_empty() {
            lines.push("- **Vem de:** _(raiz / sem origem)_".into());
        } else {
            let joined = from_list
                .iter()
                .map(|r| first_line(&r.text))
                .collect::<Vec<_>>()
                .join("; ");
            lines.push(format!("- **Vem de:** {}", joined));
        }
        let to_list = outgoing_refs.get(n.id.as_str()).cloned().unwrap_or_default();
        if to_list.is_empty() {
            lines.push("- **Liga para:** _(sem destinos)_".into());
        } else {
            let joined = to_list
                .iter()
                .map(|r| first_line(&r.text))
                .collect::<Vec<_>>()
                .join("; ");
            lines.push(format!("- **Liga para:** {}", joined));
        }
        if !n.links.is_empty() {
            let joined = n
                .links
                .iter()
                .map(|l| format!("`{}`", l))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("- **Links entre mapas:** {}", joined));
        }
        if let Some(img) = &n.image {
            if !img.trim().is_empty() {
                lines.push(format!("- **Imagem:** `{}`", img));
            }
        }
        if let Some(page_path) = &n.page {
            if !page_path.trim().is_empty() {
                lines.push(format!("- **Página:** `{}`", page_path));
            }
        }
        if n.text.contains('\n') && !n.text.trim().is_empty() {
            lines.push(String::new());
            lines.push(n.text.trim().to_string());
        }
        lines.push(String::new());
    }

    // Mermaid diagram
    lines.push("## Grafo".into());
    lines.push(String::new());
    lines.push("```mermaid".into());
    lines.push("graph LR".into());
    let mut alias: HashMap<&str, String> = HashMap::new();
    for (idx, n) in map.nodes.iter().enumerate() {
        alias.insert(n.id.as_str(), format!("n{idx}"));
    }
    for n in &map.nodes {
        if let Some(a) = alias.get(n.id.as_str()) {
            lines.push(format!("  {}[\"{}\"]", a, mermaid_label(&n.text)));
        }
    }
    for e in &map.edges {
        if let (Some(a), Some(b)) = (alias.get(e.from.as_str()), alias.get(e.to.as_str())) {
            lines.push(format!("  {} --> {}", a, b));
        }
    }
    let mut ext_idx = 0usize;
    for n in &map.nodes {
        if let Some(a) = alias.get(n.id.as_str()) {
            for link in &n.links {
                let ext = format!("ext{ext_idx}");
                ext_idx += 1;
                lines.push(format!("  {ext}(\"↗ {}\")", mermaid_label(link)));
                lines.push(format!("  {a} -.-> {ext}"));
            }
        }
    }
    lines.push("```".into());
    lines.push(String::new());

    // Page summaries
    let mut has_pages = false;
    let mut page_lines = Vec::new();
    for n in &map.nodes {
        if let Some(raw) = pages.get(&n.id) {
            let summary = page_summary(raw, 3);
            if !summary.is_empty() {
                has_pages = true;
                page_lines.push(format!(
                    "- **{}** (`paginas/{}.md`): {}",
                    first_line(&n.text),
                    n.id,
                    summary
                ));
            }
        }
    }
    if has_pages {
        lines.push("## Resumo das páginas".into());
        lines.push(String::new());
        lines.extend(page_lines);
        lines.push(String::new());
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AiHints, Edge, MapView};

    #[test]
    fn frontmatter_roundtrip_sync() {
        let node = Node {
            id: "n1".into(),
            text: "Camada de sync".into(),
            html: "Camada de sync".into(),
            x: 0.0,
            y: 0.0,
            width: 240.0,
            color: "#7c6af7".into(),
            collapsed: false,
            font_family: "DM Sans".into(),
            font_size: 14.0,
            align: "left".into(),
            status: "decidido".into(),
            tags: vec!["arquitetura".into(), "sync".into()],
            page: Some("paginas/n1.md".into()),
            image: None,
            links: vec!["vida/o1".into()],
            kind: "projeto".into(),
            area: Some("trabalho".into()),
            due: Some("2026-12-31".into()),
            start: None,
            next: false,
            priority: 1,
            progress: Some(50),
            done_at: None,
        };
        let rendered = render_node_page(&node, "Notas importantes\nSegunda linha");
        assert!(rendered.contains("status: decidido"));
        assert!(rendered.contains("tags: [arquitetura, sync]"));
        assert!(rendered.contains("links: [vida/o1]"));
        let (fm, body) = split_frontmatter(&rendered);
        assert!(fm.is_some());
        assert_eq!(body.trim(), "Notas importantes\nSegunda linha");
    }

    #[test]
    fn mapa_md_contains_tree_mermaid_and_page_summary() {
        let map = MapFile {
            version: 4,
            id: "sistema-rust".into(),
            title: "Sistema em Rust".into(),
            created_at: "2026-12-10T17:00:00-03:00".into(),
            updated_at: "2026-12-10T17:10:00-03:00".into(),
            view: MapView::default(),
            nodes: vec![
                Node {
                    id: "n1".into(),
                    text: "Core".into(),
                    html: "Core".into(),
                    x: 0.0,
                    y: 0.0,
                    width: 240.0,
                    color: "#7c6af7".into(),
                    collapsed: false,
                    font_family: "DM Sans".into(),
                    font_size: 14.0,
                    align: "left".into(),
                    status: "decidido".into(),
                    tags: vec!["rust".into()],
                    page: Some("paginas/n1.md".into()),
                    image: None,
                    links: vec!["vida/o1".into()],
                    kind: "projeto".into(),
                    area: Some("trabalho".into()),
                    due: None,
                    start: None,
                    next: false,
                    priority: 1,
                    progress: Some(50),
                    done_at: None,
                },
                Node {
                    id: "n2".into(),
                    text: "Storage".into(),
                    html: "Storage".into(),
                    x: 300.0,
                    y: 0.0,
                    width: 240.0,
                    color: "#3ecf8e".into(),
                    collapsed: false,
                    font_family: "DM Sans".into(),
                    font_size: 14.0,
                    align: "left".into(),
                    status: "fazendo".into(),
                    tags: vec![],
                    page: None,
                    image: Some("imagens/n2.png".into()),
                    links: vec![],
                    kind: "tarefa".into(),
                    area: Some("trabalho".into()),
                    due: Some("2026-12-12".into()),
                    start: None,
                    next: true,
                    priority: 1,
                    progress: None,
                    done_at: None,
                },
            ],
            edges: vec![Edge {
                id: "e1".into(),
                from: "n1".into(),
                to: "n2".into(),
            }],
            connections: vec![],
            related_to: vec![],
            ai_hints: AiHints::default(),
        };
        let mut pages = HashMap::new();
        pages.insert("n1".into(), "---\nid: n1\n---\n\nResumo do core em Rust.".into());
        let md = build_mapa_md(&map, &pages);
        assert!(md.contains("# Sistema em Rust"));
        assert!(md.contains("```mermaid"));
        assert!(md.contains("n0 --> n1"));
        assert!(md.contains("vida/o1"));
        assert!(md.contains("Resumo do core em Rust."));
    }
}
