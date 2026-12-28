//! View generator for scaffolds.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

/// Generate the default scaffold views for a resource.
pub fn generate_scaffold_views(root: &Path, module_name: &str) -> Result<()> {
    let views_dir = root.join("app/views").join(module_name);
    fs::create_dir_all(&views_dir)
        .with_context(|| format!("failed to create {}", views_dir.display()))?;

    fs::write(
        views_dir.join("index.html"),
        format!(
            r#"<h2>{{{{ title }}}}</h2>

<ul>
  <li :each="record in records">
    <a href="/{module_name}/{{{{ record.id }}}}">{{{{ record.title }}}}</a>
  </li>
</ul>

<p><a href="/{module_name}/new">New</a></p>
"#
        ),
    )
    .with_context(|| format!("failed to write {}", views_dir.join("index.html").display()))?;

    fs::write(
        views_dir.join("show.html"),
        format!(
            r#"<article>
  <h2>{{{{ record.title }}}}</h2>
  <p>{{{{ record.body }}}}</p>
</article>

<p>
  <a href="/{module_name}">Back</a>
  <a href="/{module_name}/{{{{ record.id }}}}/edit">Edit</a>
</p>
"#
        ),
    )
    .with_context(|| format!("failed to write {}", views_dir.join("show.html").display()))?;

    fs::write(
        views_dir.join("new.html"),
        format!(
            r#"<h2>{{{{ title }}}}</h2>

<form method="post" action="/{module_name}">
  <input type="hidden" name="csrf_token" value="{{{{ csrf_token() }}}}" :if="csrf_token()">

  <label>Title</label>
  <input type="text" name="title">

  <label>Body</label>
  <textarea name="body"></textarea>

  <button type="submit">Create</button>
</form>
"#
        ),
    )
    .with_context(|| format!("failed to write {}", views_dir.join("new.html").display()))?;

    fs::write(
        views_dir.join("edit.html"),
        format!(
            r#"<h2>Edit {{{{ record.title }}}}</h2>

<form method="post" action="/{module_name}/{{{{ record.id }}}}">
  <input type="hidden" name="_method" value="put">
  <input type="hidden" name="csrf_token" value="{{{{ csrf_token() }}}}" :if="csrf_token()">

  <label>Title</label>
  <input type="text" name="title" value="{{{{ record.title }}}}">

  <label>Body</label>
  <textarea name="body">{{{{ record.body }}}}</textarea>

  <button type="submit">Update</button>
</form>
"#
        ),
    )
    .with_context(|| format!("failed to write {}", views_dir.join("edit.html").display()))?;

    Ok(())
}
