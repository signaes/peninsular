//! Design-token stylesheet link injection for rendered pages.

/// Inject the design-token stylesheet link as the first child of `<head>`.
pub fn inject_tokens_link(mut nodes: Vec<mrk::Node>, tokens_url: Option<&str>) -> Vec<mrk::Node> {
    let Some(url) = tokens_url else {
        return nodes;
    };

    if references_url(&nodes, url) {
        return nodes;
    }

    let link = tokens_link(url);
    insert_into_head(&mut nodes, &link);

    nodes
}

fn references_url(nodes: &[mrk::Node], url: &str) -> bool {
    nodes.iter().any(|node| match node {
        mrk::Node::Element(el) => {
            let links = el.name == "link"
                && el.attributes.iter().any(|attribute| {
                    attribute.key == "href"
                        && matches!(
                            &attribute.attr,
                            mrk::AttributeType::KeyValue(value) if value.as_str() == url
                        )
                });

            links || references_url(&el.children, url)
        }
        _ => false,
    })
}

fn insert_into_head(nodes: &mut [mrk::Node], link: &mrk::Node) -> bool {
    for node in nodes {
        let mrk::Node::Element(el) = node else {
            continue;
        };

        if el.name == "head" {
            el.children.insert(0, link.clone());
            return true;
        }

        if insert_into_head(&mut el.children, link) {
            return true;
        }
    }

    false
}

fn tokens_link(url: &str) -> mrk::Node {
    mrk::Node::Element(mrk::Element {
        name: "link".into(),
        attributes: vec![
            mrk::attr("rel").value("stylesheet"),
            mrk::attr("href").value(url.to_string()),
        ],
        children: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
